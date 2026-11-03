// The web shell's page side (spec 09 §4–§6): it turns browser events into
// shell → core messages, ticks the engine on vsync and applies its outputs.
// The core and renderer run in a worker’s WebAssembly module.

import { WorkerEngine } from './worker-engine.js';
import { compileModule } from './engine.js';
export { Engine } from './engine.js';
import { HttpTransport } from './http.js';
import { FileSaver } from './file-save.js';
import { StoreAdapter, archiveOwner } from './store.js';
import { BrowserNavigation } from './navigation.js';
import { SemanticsDOM } from './semantics.js';
import { OutgoingDrag } from './outgoing-drag.js';
import { MediaLifecycle } from './media.js';
import { MediaFrames } from './media-frames.js';
import { admitMediaBlob } from './media-admission.js';
import { altGraphOf, keyName, keyText, modifiersOf, physicalName } from './keys.js';
import { checkRelease, loadArchives } from './release.js';

// Spec 07 §16 RESPONSE_SIZE: larger files cross without their bytes.
const RESPONSE_SIZE = 16 * 1024 * 1024;
// SLOP for touch, in device px (spec 07 §17).
const TOUCH_SLOP = 10;
const ZOOM_LEVELS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5];
const STORAGE_PREFIX = 'desen:';
const MAX_PANEL_ROWS = 200;
const MAX_TIMEOUT_MS = 0x7fffffff;

// desen::Cursor → CSS. `rotate` and `custom` have no CSS keyword, so the
// engine sends their image (spec 09 §5.8).
const CSS_CURSORS = {
  auto: 'auto', default: 'default', pointer: 'pointer', 'i-beam': 'text', 'vertical-i-beam': 'vertical-text',
  crosshair: 'crosshair', move: 'move', grab: 'grab', grabbing: 'grabbing', 'not-allowed': 'not-allowed',
  wait: 'wait', progress: 'progress', help: 'help', 'context-menu': 'context-menu', copy: 'copy',
  alias: 'alias', 'zoom-in': 'zoom-in', 'zoom-out': 'zoom-out', 'resize-horizontal': 'ew-resize',
  'resize-vertical': 'ns-resize', 'resize-diagonal-down': 'nwse-resize', 'resize-diagonal-up': 'nesw-resize',
  'resize-column': 'col-resize', 'resize-row': 'row-resize', hidden: 'none',
};

const INPUT_MODES = {
  default: 'text', numeric: 'numeric', decimal: 'decimal', phone: 'tel', email: 'email', url: 'url',
  search: 'search',
};
const PLAIN_KEYBOARDS = new Set(['numeric', 'decimal', 'phone', 'email', 'url']);
// input.autocomplete → HTML autofill tokens.
const AUTOFILL = { birthday: 'bday', city: 'address-level2', country: 'country-name' };

const BUTTONS = ['primary', 'middle', 'secondary', 'back', 'forward']; // by PointerEvent.button
const BUTTON_BITS = [['primary', 1], ['secondary', 2], ['middle', 4], ['back', 8], ['forward', 16]];

const RTL_LANGUAGES = new Set(['ar', 'arc', 'ckb', 'dv', 'fa', 'he', 'iw', 'ks', 'ku', 'nqo', 'ps', 'sd', 'syr', 'ug', 'ur', 'yi']);
const RTL_SCRIPTS = new Set(['Arab', 'Hebr', 'Thaa', 'Syrc', 'Nkoo', 'Adlm', 'Rohg', 'Mand', 'Samr']);

const now = () => performance.timeOrigin + performance.now();
const mq = (query) => window.matchMedia(query).matches;
const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
const unhex = (s) => Uint8Array.from(s.match(/../g) ?? [], (h) => parseInt(h, 16));

// Paths are ordered by code points, including supplementary characters.
function comparePath(a, b) {
  const left = Array.from(a, (character) => character.codePointAt(0));
  const right = Array.from(b, (character) => character.codePointAt(0));
  for (let i = 0; i < Math.min(left.length, right.length); i++) {
    if (left[i] !== right[i]) return left[i] - right[i];
  }
  return left.length - right.length;
}

function toBase64(bytes) {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  }
  return btoa(binary);
}

function fromBase64(text) {
  const binary = atob(text);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

// Text-input offsets are code points (spec 09 §6.1 item 3); the DOM counts
// UTF-16 units.
function isHighSurrogate(s, i) {
  const c = s.charCodeAt(i);
  return c >= 0xd800 && c <= 0xdbff && i + 1 < s.length && (s.charCodeAt(i + 1) & 0xfc00) === 0xdc00;
}

function cpToUtf16(s, cp) {
  let i = 0;
  for (let n = 0; n < cp && i < s.length; n++) i += isHighSurrogate(s, i) ? 2 : 1;
  return i;
}

function utf16ToCp(s, unit) {
  let n = 0;
  for (let i = 0; i < unit && i < s.length; n++) i += isHighSurrogate(s, i) ? 2 : 1;
  return n;
}

function detectOs() {
  const platform = (navigator.userAgentData?.platform || navigator.platform || '').toLowerCase();
  const agent = navigator.userAgent.toLowerCase();
  if (/iphone|ipad|ipod/.test(platform) || /iphone|ipad|ipod/.test(agent)) return 'ios';
  // iPadOS reports a Mac platform but has touch points.
  if (platform.includes('mac')) return navigator.maxTouchPoints > 1 ? 'ios' : 'macos';
  if (platform.includes('win')) return 'windows';
  if (/android/.test(agent)) return 'android';
  if (/cros/.test(agent)) return 'other';
  if (platform.includes('linux') || /linux/.test(agent)) return 'linux';
  return 'other';
}

// The writing direction of a locale; ltr unless it is known to be rtl.
function directionOf(locale) {
  try {
    const info = new Intl.Locale(locale);
    const direction = info.textInfo?.direction ?? info.getTextInfo?.().direction;
    if (direction === 'rtl' || direction === 'ltr') return direction;
    const maximized = info.maximize();
    if (maximized.script) return RTL_SCRIPTS.has(maximized.script) ? 'rtl' : 'ltr';
    return RTL_LANGUAGES.has(info.language) ? 'rtl' : 'ltr';
  } catch {
    return 'ltr';
  }
}

function permissionState(state) {
  return state === 'granted' ? 'granted' : state === 'denied' ? 'denied' : 'prompt';
}

/** The development diagnostics panel; hidden until something arrives. */
class Panel {
  constructor(root) {
    this.root = root;
    this.list = root.querySelector('ol');
    root.querySelector('button')?.addEventListener('click', () => {
      this.list.replaceChildren();
      this.root.hidden = true;
    });
  }

  contains(node) {
    return node instanceof Node && this.root.contains(node);
  }

  // Text selected in the panel keeps the browser's own copy working.
  hasSelection() {
    const selection = window.getSelection();
    return Boolean(selection && !selection.isCollapsed && this.contains(selection.anchorNode));
  }

  add(source, diagnostics) {
    for (const d of diagnostics) {
      const row = document.createElement('li');
      row.className = d.severity;
      const code = document.createElement('code');
      code.textContent = d.code;
      row.append(code, ` ${d.severity} · ${source}: ${d.message}`);
      if (d.subject) {
        const subject = document.createElement('span');
        subject.className = 'subject';
        subject.textContent = d.subject;
        row.append(' ', subject);
      }
      this.list.append(row);
    }
    while (this.list.children.length > MAX_PANEL_ROWS) this.list.firstElementChild.remove();
    if (diagnostics.length > 0) {
      this.root.hidden = false;
      this.list.lastElementChild?.scrollIntoView({ block: 'nearest' });
    }
  }

  note(message) {
    this.add('shell', [{ code: 'web', severity: 'warning', message, subject: null }]);
  }
}

/**
 * The shell: browser events in, engine outputs applied. Exported for the
 * tests in web/tests/, which pass fakes for the page's network and timers
 * in `network` (see HttpTransport).
 */
export class WebShell {
  constructor({ engine, canvas, panel, network = {}, basePath = '/' }) {
    this.engine = engine;
    this.canvas = canvas;
    this.context = engine.ownsCanvas ? null : canvas.getContext('2d');
    this.panel = panel;
    this.os = detectOs();
    this.zoom = 1;
    this.pixelRatio = window.devicePixelRatio || 1;
    this.deviceSize = {
      width: Math.round(window.innerWidth * devicePixelRatio),
      height: Math.round(window.innerHeight * devicePixelRatio),
    };
    this.launched = false;
    this.lastT = 0;
    this.nextInputId = 1;
    this.nativeDragDown = null;
    this.nativeDragPress = null;
    this.canvas.draggable = engine instanceof WorkerEngine;
    this.dirty = false;
    this.dirtyRevision = 0;
    this.tickReady = null;
    this.tickPending = false;
    this.tickInFlight = false;
    this.pendingCalls = 0;
    this.nativeBoundary = 0;
    this.nativeMessages = 0;
    this.nativeMutations = 0;
    this.dueTimer = 0;
    this.schedule = { due: null, vsync: false };
    this.zoomCandidates = new Map();
    this.keysDown = new Map();
    // A mod+v keydown waiting for the browser's paste event.
    this.pendingPaste = null;
    this.keyboardSeen = false;
    this.layoutMap = null;
    this.permissions = { camera: 'unsupported', microphone: 'unsupported', notifications: 'unsupported' };
    this.semantics = new SemanticsDOM({ document: network.semanticsDocument ?? document,
      send: (node, action) => this.input({ type: 'assist', node, action }),
      assistiveFocus: network.assistiveFocus ?? null });
    this.engine.closed?.then(() => this.semantics.reset(), () => this.semantics.reset());
    window.addEventListener?.('pagehide', () => this.semantics.reset());
    this.files = new Map();
    this.outgoingDrag = new OutgoingDrag({ files: this.files, respond: (id, part) => this.data(id, part) });
    const resetDrag = () => { this.outgoingDrag.reset(false); this.resetNativeDrag(); };
    this.engine.closed?.then(resetDrag, resetDrag);
    window.addEventListener?.('pagehide', resetDrag);
    this.nextFileRef = 1n;
    this.picking = false;
    this.stores = new StoreAdapter();
    this.fetches = new Map();
    this.http = new HttpTransport({
      ...network,
      files: this.files,
      respond: (request, part) => this.post({ type: 'response', request, part }),
    });
    this.fileSaver = new FileSaver({ ...network, respond: (request, part) => this.data(request, part) });
    this.mediaFrames = new MediaFrames({ engine,
      deliver: (output) => this.handleOutput(output),
      ordered: (work) => this.pendingAsync > 0 ? this.outbox.then(work) : work() });
    this.media = new MediaLifecycle({ ...network, files: this.files,
      mediaFrame: (id, source, capture) => this.mediaFrames.present(id, source, capture),
      admitSource: (blob, guard) => admitMediaBlob(this.engine, blob, guard),
      respond: (request, part, current) => this.mediaData(request, part, current) });
    const resetMedia = () => { this.media.reset(); this.mediaFrames.reset(); };
    this.engine.closed?.then(resetMedia, resetMedia);
    window.addEventListener?.('pagehide', resetMedia);
    this.pendingAsync = 0;
    this.outbox = Promise.resolve();
    this.gestureScale = 1;
    // The touch contacts down, by pointer id, at their last positions, and
    // the pinch of the first two.
    this.touches = new Map();
    this.capturedPointers = new Map();
    this.touchPinch = null;
    this.touchRelease = null;
    this.textActivation = null;
    this.text = null;
    this.environment = null;
    this.basePath = basePath;
    this.navigation = null;
    this.presented = false;
  }

  // Messages.

  time() {
    this.lastT = Math.max(this.lastT, now());
    return this.lastT;
  }

  post(message) {
    if (!this.launched) return;
    const prepared = this.outgoingDrag?.prepared;
    const pointer = message.type === 'input' && message.input.type === 'pointer' ? message.input : null;
    const ordinaryMotion = pointer && ['move', 'leave'].includes(pointer.phase)
      && (pointer.phase === 'leave' || pointer.buttons.length === 1 && pointer.buttons[0] === 'primary');
    const ownReply = message.type === 'data' && prepared
      && String(message.request) === prepared.id.toString();
    if (!ordinaryMotion && !ownReply) {
      this.nativeMutations++;
      if (prepared?.reservation) {
        this.outgoingDrag.refusePrepared('a known source mutation retired the native press lease');
      }
    }
    const density = message.type === 'launch' ? message.environment.density
      : message.type === 'environment' ? message.update.density : null;
    const pixelRatio = density == null ? null : density / this.zoom;
    if (this.pendingAsync > 0) {
      this.outbox = this.outbox.then(() => this.deliver(message, pixelRatio));
    } else {
      this.deliver(message, pixelRatio);
    }
  }

  // Keeps stream order when a message needs asynchronous work first
  // (reading pasted or opened files): later messages wait for it.
  postAsync(produce) {
    if (!this.launched) return;
    this.nativeMutations++;
    if (this.outgoingDrag.prepared?.reservation) {
      this.outgoingDrag.refusePrepared('asynchronous source input retired the native press lease');
    }
    this.pendingAsync++;
    this.outbox = this.outbox
      .then(produce)
      .then((message) => message && this.deliver(message))
      .catch((error) => this.panel.note(String(error)))
      .finally(() => this.pendingAsync--);
  }

  deliver(message, pixelRatio = null) {
    if (!this.launched) return;
    this.call(() => {
      const out = this.engine.send({ ...message, t: this.time() });
      if (pixelRatio !== null) this.pixelRatio = pixelRatio;
      if (!this.dirty) this.dirtyRevision++;
      this.dirty = true;
      this.nativeMessages++;
      const pointer = message.type === 'input' && message.input.type === 'pointer' ? message.input : null;
      if (this.engine instanceof WorkerEngine && pointer?.phase === 'down' && pointer.button === 'primary') {
        this.queueNativePressFrame(message.id, this.nativeMessages, this.nativeMutations, this.pixelRatio);
      }
      this.requestTick();
      return out;
    }, (out) => {
      if (out) this.handleOutput(out);
    });
  }

  // One ordinary frame boundary is queued immediately behind the genuine
  // Down in the same Worker stream. Older in-flight frames remain ordered;
  // later DOM moves cannot be batched ahead of the press snapshot picture.
  queueNativePressFrame(input, revision, mutation, pixelRatio) {
    this.nativeBoundary++;
    const t = this.time();
    this.call(() => this.engine.tick(t), (out) => {
      this.nativeBoundary--;
      if (this.nativeMessages === revision) this.dirty = false;
      if (out?.type === 'tick' && this.nativeMutations !== mutation) {
        out.requests = out.requests.filter((request) => {
          if (request.type !== 'drag-prepare' || BigInt(request.input) !== BigInt(input)) return true;
          this.data(request.id, { type: 'error', kind: 'unsupported',
            message: 'known source input superseded the completed press preparation' });
          return false;
        });
      }
      if (out) this.handleOutput(out, pixelRatio);
      else this.planTick();
    });
  }

  // A trap in the module leaves the instance unusable: report it and stop.
  call(body, apply) {
    const stopped = (error) => {
      if (!this.launched) return;
      this.launched = false;
      this.resetNativeDrag();
      this.tickReady = null;
      clearTimeout(this.dueTimer);
      this.engine.close?.();
      this.panel.note(`the engine stopped: ${error}`);
    };
    try {
      const out = body();
      if (out?.then) {
        this.pendingCalls = (this.pendingCalls ?? 0) + 1;
        Promise.resolve(out).then((reply) => {
          this.pendingCalls--;
          if (this.launched) apply(reply);
        }, (error) => {
          this.pendingCalls--;
          stopped(error);
        }).catch(stopped);
      } else apply(out);
    } catch (error) {
      stopped(error);
    }
  }

  input(input) {
    const id = this.nextInputId++;
    this.post({ type: 'input', id: BigInt(id), input });
    return id;
  }

  // Ticks (spec 09 §4.8, §5.11).

  requestTick() {
    if (this.tickPending || !this.launched) return;
    if (this.tickReady && (!this.dirty || this.tickReady.revision === this.dirtyRevision)) return;
    this.tickPending = true;
    if (document.visibilityState === 'hidden') {
      setTimeout(() => this.runTick(), 0);
    } else {
      requestAnimationFrame(() => this.runTick());
    }
  }

  runTick(observed = true) {
    if (observed) this.tickPending = false;
    if (!this.launched) return;
    const t = now();
    const due = this.schedule.due;
    if (!this.dirty && !this.schedule.vsync && !(due !== null && t >= due)) {
      this.planTick();
      return;
    }
    if (this.tickInFlight || this.nativeBoundary > 0) {
      this.tickReady = {
        revision: this.dirty ? this.dirtyRevision : null,
        vsync: this.schedule.vsync,
        due: due !== null && t >= due ? due : null,
        t,
      };
      return;
    }
    this.dirty = false;
    this.lastT = Math.max(this.lastT, t);
    this.tickInFlight = true;
    const pixelRatio = this.pixelRatio;
    this.call(() => this.engine.tick(this.lastT), (out) => {
      this.tickInFlight = false;
      if (out) this.handleOutput(out, pixelRatio);
      else this.planTick();
    });
    // Observe the next requested boundary while the worker is busy.
    if (this.tickInFlight) this.planTick();
  }

  planTick() {
    clearTimeout(this.dueTimer);
    const hidden = document.visibilityState === 'hidden';
    if (this.tickReady && !this.tickInFlight) {
      const ready = this.tickReady;
      this.tickReady = null;
      const wanted = this.dirty && ready.revision === this.dirtyRevision
        || !hidden && ready.vsync && this.schedule.vsync
        || !hidden && ready.due !== null && this.schedule.due !== null
          && this.schedule.due <= ready.t;
      if (wanted) {
        this.runTick(false);
        return;
      }
    }
    if (this.dirty || (this.schedule.vsync && !hidden)) {
      this.requestTick();
    } else if (this.schedule.due !== null && !hidden) {
      const delay = Math.min(MAX_TIMEOUT_MS, Math.max(0, this.schedule.due - now()));
      this.dueTimer = setTimeout(() => this.requestTick(), delay);
    }
  }

  // Outputs (spec 09 §5).

  handleOutput(out, pixelRatio) {
    switch (out.type) {
      case 'tick':
        if (out.frame) this.present(out.frame, pixelRatio);
        for (const request of out.requests) this.request(request);
        if (out.frame) this.media.refresh();
        this.semantics.apply(out.semantics ?? null,
          { density: pixelRatio ?? this.pixelRatio ?? window.devicePixelRatio });
        for (const { id, consumed, textInput, nativeDragReady } of out.inputs) this.settleInput(Number(id), consumed, textInput, nativeDragReady);
        this.panel.add('runtime', out.diagnostics);
        this.schedule = out.schedule;
        this.planTick();
        break;
      case 'media':
        // Renderer-only output must not replace Core's scheduling state.
        if (out.frame) this.present(out.frame, this.presentedPixelRatio);
        break;
      case 'rejected':
        this.panel.note(`message rejected: ${out.reason}`);
        break;
      case 'load':
      case 'none':
        break;
    }
  }

  present(frame, pixelRatio = window.devicePixelRatio || 1) {
    const { width, height } = frame;
    if (width === 0 || height === 0) return;
    this.presentedPixelRatio = pixelRatio;
    if (!this.presented) {
      this.presented = true;
      performance.mark?.('desen:first-frame');
      if (performance.getEntriesByName?.('desen:startup-start').length) {
        performance.measure?.('desen:startup', 'desen:startup-start', 'desen:first-frame');
      }
    }
    if (this.engine?.ownsCanvas) {
      // The worker updates the placeholder's bitmap and natural size together.
      // A fixed raster scale avoids stretching it between the two threads.
      this.canvas.style.width = 'auto';
      this.canvas.style.height = 'auto';
      this.canvas.style.transformOrigin = '0 0';
      this.canvas.style.transform = `scale(${1 / pixelRatio})`;
      return;
    }
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
    }
    // A pending worker frame retains its own raster scale during resize.
    // Only its viewport changes; stretching the previous bitmap would also
    // stretch text until the matching frame arrives.
    this.canvas.style.width = `${width / pixelRatio}px`;
    this.canvas.style.height = `${height / pixelRatio}px`;
    this.canvas.style.transform = 'none';
    if (frame.tiles) {
      for (const r of frame.tiles) {
        if (r.width && r.height) this.context.putImageData(new ImageData(r.pixels, r.width, r.height), r.x, r.y);
      }
      return;
    }
    const pixels = this.engine.pixels(width, height);
    if (!pixels) return;
    const image = new ImageData(pixels, width, height);
    for (const r of frame.damage) this.context.putImageData(image, 0, 0, r.x, r.y, r.width, r.height);
  }

  request(q) {
    switch (q.type) {
      case 'storage-write':
        try {
          localStorage.setItem(STORAGE_PREFIX + hex(q.key), toBase64(q.value));
        } catch (error) {
          this.panel.note(`storage-write failed: ${error}`);
        }
        break;
      case 'storage-delete':
        try {
          localStorage.removeItem(STORAGE_PREFIX + hex(q.key));
        } catch (error) {
          this.panel.note(`storage-delete failed: ${error}`);
        }
        break;
      case 'clipboard-write':
        navigator.clipboard?.writeText(q.text).catch((error) => this.panel.note(`clipboard-write failed: ${error}`));
        break;
      case 'clipboard-read':
        this.readClipboard(q.id);
        break;
      case 'cursor':
        this.setCursor(q);
        break;
      case 'text-input':
        this.session(q);
        break;
      case 'open-url':
        window.open(q.url, '_blank', 'noopener,noreferrer');
        break;
      case 'navigation':
        this.navigation?.apply(q);
        break;
      case 'window':
        this.windowRequest(q);
        break;
      case 'file-open':
        this.openFiles(q);
        break;
      case 'directory-open':
        this.openDirectory(q);
        break;
      case 'store':
        this.storeRequest(q);
        break;
      case 'file-save':
        this.saveFile(q);
        break;
      case 'media-open':
        this.media.open(q);
        break;
      case 'media-update':
        this.media.update(q);
        break;
      case 'media-close':
        this.media.close(q.id);
        break;
      case 'image-fetch':
        this.fetchImage(q);
        break;
      case 'credential-store':
        this.http.storeCredential(q.slot, q.value, q.persist);
        break;
      case 'credential-clear':
        this.http.clearCredentials(q.slots);
        break;
      case 'http':
        this.http.send(q);
        break;
      case 'http-cancel':
        this.fetches.get(q.id)?.abort();
        this.fetches.delete(q.id);
        this.http.cancel(q.id);
        break;
      case 'drag-prepare':
      case 'drag-offer':
        if (q.mode === 'data' || q.mode === 'query') {
          this.data(q.id, { type: 'error', kind: 'unsupported',
            message: 'native provider preparation belongs to its actual native shell' });
        } else this.prepareOutgoingDrag(q);
        break;
      case 'drag-admission': break;
      case 'request-cancel':
        this.outgoingDrag.cancel(q.id);
        this.fileSaver.cancel(q.id);
        this.media.cancel(q.id);
        break;
      // The browser cannot open its edit menu on request (spec 09 §5.10).
      case 'edit-menu':
      case 'edit-menu-close':
        break;
    }
  }

  mediaData(request, part, current) {
    if (!current()) return;
    if (this.pendingAsync > 0) {
      this.postAsync(() => current() ? { type: 'data', request, part } : null);
    } else this.data(request, part);
  }

  data(request, part) {
    this.post({ type: 'data', request, part });
  }

  readClipboard(id) {
    if (!navigator.clipboard?.readText) {
      this.data(id, { type: 'error', kind: 'unsupported', message: 'clipboard reading is unavailable' });
      return;
    }
    navigator.clipboard.readText().then(
      (text) => this.data(id, { type: 'end', value: { record: [['text', text], ['files', []]] } }),
      (error) => this.data(id, { type: 'error', kind: 'denied', message: String(error) }),
    );
  }

  windowRequest(q) {
    if (q.title !== null) document.title = q.title;
    const done = () => this.data(q.id, { type: 'end', value: null });
    if (q.fullscreen === null) {
      done();
    } else if (q.fullscreen && document.documentElement.requestFullscreen) {
      document.documentElement.requestFullscreen().then(done, done);
    } else if (!q.fullscreen && document.fullscreenElement) {
      document.exitFullscreen().then(done, done);
    } else {
      done();
    }
  }

  async fileRecord(file) {
    const reference = this.nextFileRef++;
    this.files.set(reference, file);
    const bytes = file.size <= RESPONSE_SIZE ? new Uint8Array(await file.arrayBuffer()) : null;
    return { reference, name: file.name, mimeType: file.type || 'application/octet-stream', size: BigInt(file.size), bytes };
  }

  openFiles(q) {
    this.openPicker(q, false);
  }

  openDirectory(q) {
    this.openPicker(q, true);
  }

  openPicker(q, directory) {
    if (this.picking) {
      this.data(q.id, { type: 'error', kind: 'denied', message: 'a file picker is already open' });
      return;
    }
    const picker = document.createElement('input');
    picker.type = 'file';
    picker.multiple = directory || q.multiple;
    if (directory) {
      if (!('webkitdirectory' in picker)) {
        this.data(q.id, { type: 'error', kind: 'unsupported', message: 'directory selection is unavailable' });
        return;
      }
      picker.webkitdirectory = true;
    } else {
      picker.accept = q.accept.join(',');
    }
    this.picking = true;
    let settled = false;
    const finish = () => {
      if (settled) return false;
      settled = true;
      this.picking = false;
      return true;
    };
    picker.addEventListener('change', () => {
      if (!finish()) return;
      const files = Array.from(picker.files ?? []);
      this.postAsync(async () => {
        try {
          if (!directory && !files.length) return { type: 'data', request: q.id, part: { type: 'cancelled' } };
          const paths = directory ? files.map((file) => {
            const segments = file.webkitRelativePath.split('/');
            if (segments.length < 2 || segments.some((part) => !part || part === '.' || part === '..')) {
              throw new Error('the browser did not provide a relative file path');
            }
            return segments.slice(1).join('/').normalize('NFC');
          }) : null;
          if (directory && new Set(paths).size !== paths.length) throw new Error('a relative file path repeats');
          if (directory && files.reduce((sum, file, index) => sum + file.size + new TextEncoder().encode(paths[index]).length, 0) > RESPONSE_SIZE) {
            throw new Error(`the selected directory is larger than ${RESPONSE_SIZE} bytes`);
          }
          const entries = await Promise.all(files.map(async (file, index) => {
            const record = await this.fileRecord(file);
            if (directory && record.bytes === null) throw new Error(`cannot read ${paths[index]}`);
            return directory ? [paths[index], { file: record }] : { file: record };
          }));
          if (directory) entries.sort((a, b) => comparePath(a[0], b[0]));
          return { type: 'data', request: q.id, part: { type: 'end', value: directory ? { record: entries } : entries } };
        } catch (error) {
          return { type: 'data', request: q.id, part: { type: 'error', kind: 'network', message: String(error) } };
        }
      });
    });
    picker.addEventListener('cancel', () => {
      if (finish()) this.data(q.id, { type: 'cancelled' });
    });
    try {
      picker.click();
    } catch (error) {
      if (finish()) this.data(q.id, { type: 'error', kind: 'denied', message: String(error) });
    }
  }

  storeRequest(q) {
    // Disk work is independent of the input stream. Waiting in postAsync
    // would hold pointer/key messages behind each background autosave.
    const generation = this.stores.generation;
    this.stores.request(q).then((value) => {
      if (generation !== this.stores.generation) return;
      if (value === null) { this.data(q.id, { type: 'cancelled' }); return; }
      const encode = (item) => {
        if (item instanceof Map) return { record: Array.from(item, ([path, bytes]) => {
          const reference = this.nextFileRef++;
          const file = new File([bytes], path.split('/').at(-1));
          this.files.set(reference, file);
          return [path, { file: { reference, name: file.name, mimeType: 'application/octet-stream', size: BigInt(bytes.length), bytes } }];
        }) };
        if (Array.isArray(item)) return item.map(encode);
        if (item && typeof item === 'object') return { record: Object.entries(item).map(([key, field]) => [key, encode(field)]) };
        return item;
      };
      this.data(q.id, { type: 'end', value: encode(value) });
    }, (error) => {
      if (generation !== this.stores.generation) return;
      const part = error.name === 'AbortError' ? { type: 'cancelled' }
        : { type: 'error', kind: error.kind ?? (error.name === 'NotAllowedError' ? 'denied' : 'network'), message: String(error) };
      this.data(q.id, part);
    });
  }

  saveFile(q) {
    this.fileSaver.send(q);
  }

  async fetchImage(q) {
    this.fetches.get(q.id)?.abort();
    const controller = new AbortController();
    this.fetches.set(q.id, controller);
    const live = () => this.fetches.get(q.id) === controller;
    const respond = (part) => live() && this.post({ type: 'response', request: q.id, part });
    let reader;
    let complete = false;
    try {
      const url = new URL(q.url);
      if (url.protocol !== 'https:' || url.username || url.password) throw new Error('image URL');
      const response = await fetch(url, {
        signal: controller.signal, credentials: 'omit', referrerPolicy: 'no-referrer',
        cache: 'no-store', redirect: 'error',
      });
      if (!live()) return;
      const headers = [];
      response.headers.forEach((value, name) => headers.push({ name, value }));
      respond({ type: 'head', status: response.status, headers });
      reader = response.body?.getReader();
      let bytes = 0;
      while (reader && live()) {
        const { done, value } = await reader.read();
        if (!live()) return;
        if (done) break;
        bytes += value.length;
        // Deliver the real offending chunk so core owns the R7303 decision.
        respond({ type: 'chunk', bytes: value });
        if (bytes > 16_777_216) throw new Error('image response size');
      }
      if (!live()) return;
      respond({ type: 'end' });
      complete = true;
    } catch {
      respond({ type: 'error', reason: 'network' });
    } finally {
      if (!complete) controller.abort();
      reader?.releaseLock();
      if (live()) this.fetches.delete(q.id);
    }
  }

  setCursor(q) {
    let css = CSS_CURSORS[q.kind] ?? 'default';
    if (q.image) {
      const { width, height, hotspot, pixels } = q.image;
      const bitmap = document.createElement('canvas');
      bitmap.width = width;
      bitmap.height = height;
      bitmap.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height), 0, 0);
      let url = bitmap.toDataURL('image/png');
      const scale = devicePixelRatio || 1;
      const x = Math.round(hotspot.x / scale);
      const y = Math.round(hotspot.y / scale);
      const fallback = css;
      // A rejected assignment keeps the previous cursor. Clear it so that
      // unsupported image-set syntax really reaches the URL fallback.
      this.canvas.style.cursor = '';
      this.canvas.style.cursor = `image-set(url("${url}") ${scale}x) ${x} ${y}, ${fallback}`;
      if (this.canvas.style.cursor) return;
      if (scale !== 1) {
        const logical = document.createElement('canvas');
        logical.width = Math.max(1, Math.round(width / scale));
        logical.height = Math.max(1, Math.round(height / scale));
        logical.getContext('2d').drawImage(bitmap, 0, 0, logical.width, logical.height);
        url = logical.toDataURL('image/png');
      }
      css = `url("${url}") ${x} ${y}, ${fallback}`;
    }
    this.canvas.style.cursor = css;
  }

  // Consumed inputs (spec 09 §5.10): the only default the web shell applies
  // to an unconsumed input is page zoom, which it performs itself.
  settleInput(id, consumed, textInput = false, nativeDragReady = false) {
    const down = this.nativeDragDown;
    if (down && down.id === id && down.press === this.outgoingDrag.press
        && down.press.epoch === this.outgoingDrag.epoch) {
      down.ready = nativeDragReady === true;
      down.seen = true;
    }
    if (textInput && this.touchRelease?.id === id && this.text && !this.text.element.readOnly) {
      this.textActivation = { release: this.touchRelease, element: this.text.element };
    }
    this.navigation?.settle(id, consumed);
    const zoom = this.zoomCandidates.get(id);
    this.zoomCandidates.delete(id);
    if (!zoom || consumed) return;
    let level = this.zoom;
    if (zoom.step === 0) {
      level = 1;
    } else if (zoom.step) {
      const index = ZOOM_LEVELS.findIndex((z) => z >= this.zoom - 1e-9);
      const current = index < 0 ? ZOOM_LEVELS.length - 1 : index;
      const exact = Math.abs(ZOOM_LEVELS[current] - this.zoom) < 1e-9;
      const next = zoom.step > 0 ? (exact ? current + 1 : current) : current - 1;
      level = ZOOM_LEVELS[Math.min(ZOOM_LEVELS.length - 1, Math.max(0, next))];
    } else if (zoom.factor) {
      level = Math.min(ZOOM_LEVELS.at(-1), Math.max(ZOOM_LEVELS[0], this.zoom * zoom.factor));
    }
    if (level !== this.zoom) {
      this.zoom = level;
      this.refreshEnvironment();
    }
  }

  // Environment (spec 09 §4.5).

  safeArea() {
    const style = getComputedStyle(this.safeAreaProbe);
    const px = (v) => (parseFloat(v) || 0) / this.zoom;
    return { top: px(style.paddingTop), right: px(style.paddingRight), bottom: px(style.paddingBottom), left: px(style.paddingLeft) };
  }

  readEnvironment() {
    const density = (window.devicePixelRatio || 1) * this.zoom;
    const coarse = mq('(pointer: coarse)');
    const pointer = coarse ? 'coarse' : mq('(pointer: fine)') ? 'fine' : mq('(pointer: none)') ? 'no-pointer' : 'fine';
    const locale = navigator.language || 'en';
    const rootFont = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
    return {
      viewport: { width: this.deviceSize.width / density, height: this.deviceSize.height / density, safeArea: this.safeArea() },
      density,
      pointer,
      touch: navigator.maxTouchPoints > 0,
      hover: mq('(hover: hover)'),
      // Browsers do not report a hardware keyboard; assume one unless the
      // only pointer is coarse, and learn it from the first key press.
      keyboard: this.keyboardSeen || !(coarse && !mq('(any-pointer: fine)')),
      modality: coarse ? 'touch' : 'pointer',
      os: this.os,
      shell: 'web',
      colorScheme: mq('(prefers-color-scheme: dark)') ? 'dark' : 'light',
      locale,
      direction: directionOf(locale),
      timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC',
      reducedMotion: mq('(prefers-reduced-motion: reduce)'),
      reducedTransparency: mq('(prefers-reduced-transparency: reduce)'),
      contrast: mq('(prefers-contrast: more)') ? 'more' : 'standard',
      textScale: rootFont / 16,
      windowFocused: document.hasFocus(),
      fullscreen: document.fullscreenElement != null,
      // Browsers expose none of the platform settings (spec 07 §17 item 4).
      multiClick: null,
      keyRepeat: null,
      caretBlink: null,
      scrollLine: null,
      suspended: document.visibilityState === 'hidden',
      clipboardFormats: null,
      permissions: { ...this.permissions },
    };
  }

  // Sends only the fields that changed; the core tracks modality itself.
  refreshEnvironment() {
    if (!this.environment) return;
    const next = this.readEnvironment();
    if (!next.windowFocused || next.suspended) this.cancelPointers();
    const update = {};
    for (const key of Object.keys(next)) {
      if (key === 'modality') continue;
      if (JSON.stringify(next[key]) !== JSON.stringify(this.environment[key])) update[key] = next[key];
    }
    this.environment = { ...next, modality: this.environment.modality };
    if (Object.keys(update).length > 0) this.post({ type: 'environment', update });
  }

  async readPermissions() {
    const query = async (name) => {
      try {
        const status = await navigator.permissions.query({ name });
        status.addEventListener('change', () => {
          this.permissions[name] = permissionState(status.state);
          this.refreshEnvironment();
        });
        return status;
      } catch {
        return null;
      }
    };
    const media = Boolean(navigator.mediaDevices?.getUserMedia);
    const [camera, microphone, notifications] = await Promise.all([
      query('camera'), query('microphone'), 'Notification' in window ? query('notifications') : null,
    ]);
    this.permissions.camera = camera ? permissionState(camera.state) : media ? 'prompt' : 'unsupported';
    this.permissions.microphone = microphone ? permissionState(microphone.state) : media ? 'prompt' : 'unsupported';
    this.permissions.notifications = 'Notification' in window
      ? permissionState(notifications?.state ?? Notification.permission)
      : 'unsupported';
  }

  storageSnapshot() {
    const entries = [];
    try {
      for (let i = 0; i < localStorage.length; i++) {
        const key = localStorage.key(i);
        if (!key?.startsWith(STORAGE_PREFIX)) continue;
        const address = key.slice(STORAGE_PREFIX.length);
        if (!/^[0-9a-f]{64}$/.test(address)) continue;
        try {
          entries.push([address, fromBase64(localStorage.getItem(key) ?? '')]);
        } catch {
          this.panel.note(`unreadable stored value ${address}`);
        }
      }
    } catch (error) {
      this.panel.note(`storage unavailable: ${error}`);
    }
    entries.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    return entries.map(([address, value]) => [unhex(address), value]);
  }

  launch() {
    const seed = new BigUint64Array(1);
    crypto.getRandomValues(seed);
    this.environment = this.readEnvironment();
    this.launched = true;
    this.post({
      type: 'launch',
      seed: seed[0],
      environment: this.environment,
      storage: this.storageSnapshot(),
      deepLink: this.navigation?.route() ?? null,
      cursors: Object.keys(CSS_CURSORS),
    });
  }

  // Input (spec 09 §4.4).

  position(event) {
    return { x: event.clientX / this.zoom, y: event.clientY / this.zoom };
  }

  pointer(event, phase, button) {
    const buttons = BUTTON_BITS.filter(([, bit]) => event.buttons & bit).map(([name]) => name);
    const input = {
      type: 'pointer',
      phase,
      pointer: BigInt(event.pointerId >>> 0),
      pointerType: event.pointerType === 'pen' ? 'pen' : event.pointerType === 'touch' ? 'touch' : 'mouse',
      button,
      buttons,
      position: this.position(event),
      pressure: event.pressure,
      modifiers: modifiersOf(event),
    };
    if (phase === 'cancel' || (phase === 'up' && buttons.length === 0)) {
      this.capturedPointers.delete(event.pointerId);
    } else if (phase === 'down' || this.capturedPointers.has(event.pointerId)) {
      this.capturedPointers.set(event.pointerId, input);
    }
    const id = this.input(input);
    this.outgoingDrag.pointer(event, input, id);
    return id;
  }

  // Completed-press preparation and legacy ClaimStart offers share one
  // transport owner. Neither synthesizes a trusted browser event.
  prepareOutgoingDrag(offer) {
    return this.outgoingDrag.prepare(offer, this.pixelRatio);
  }

  onOutgoingDrag(event) {
    if (event.target !== this.canvas) {
      if (event.type === 'dragstart') event.preventDefault();
      return false;
    }
    if (event.type === 'dragend') {
      this.resetNativeDrag();
      return this.outgoingDrag.end(event);
    }
    if (event.type !== 'dragstart') return false;
    const press = this.outgoingDrag.press;
    if (this.outgoingDrag.prepared?.reservation) {
      if (!this.launched || event.isTrusted !== true || !event.dataTransfer || !press) {
        event.preventDefault(); return false;
      }
      return this.outgoingDrag.startReserved(event, this.nativeDevicePoint(event));
    }
    const busy = () => !this.launched || this.pendingAsync > 0
      || this.pendingCalls > 0 || this.tickInFlight;
    if (event.isTrusted !== true || !event.dataTransfer || !press
        || this.outgoingDrag.active || busy()) {
      event.preventDefault();
      return false;
    }
    // Flush only input already delivered to this same engine. A Worker tick
    // cannot finish inside this callback; its late result must not write here.
    if (this.dirty) this.runTick(false);
    if (busy() || this.dirty || this.outgoingDrag.press !== press
        || press.epoch !== this.outgoingDrag.epoch) {
      event.preventDefault();
      return false;
    }
    return this.outgoingDrag.start(event, () => {
      // Refresh is a request reply, never a synthetic pointer/ClaimStart input.
      if (busy()) return false;
      if (this.dirty) this.runTick(false);
      return !busy() && !this.dirty && this.outgoingDrag.press === press
        && press.epoch === this.outgoingDrag.epoch;
    });
  }

  // Capture and window loss end a press without a release (06 §5.5).
  cancelPointer(pointerId) {
    const pointer = this.capturedPointers.get(pointerId);
    if (!pointer) return;
    this.capturedPointers.delete(pointerId);
    this.touchUp({ pointerId });
    this.touchRelease = null;
    this.textActivation = null;
    this.input({ ...pointer, phase: 'cancel', button: null, buttons: [], pressure: 0 });
  }

  resetNativeDrag() {
    this.nativeDragDown = null;
    this.nativeDragPress = null;
    // Native browser initiation listens from the actual first contact;
    // completed Core preparation, never this attribute, authorizes a start.
    this.canvas.draggable = this.launched && this.engine instanceof WorkerEngine;
  }

  nativeDevicePoint(event) {
    const density = this.environment?.density;
    if (!Number.isFinite(density) || !(density > 0)) return null;
    const point = this.position(event);
    const device = { x: point.x * density, y: point.y * density };
    return Number.isFinite(device.x) && Number.isFinite(device.y) ? device : null;
  }

  nativePointerDefault(event) {
    const press = this.nativeDragPress;
    return event.isTrusted === true && press && press === this.outgoingDrag.press
      && press.epoch === this.outgoingDrag.epoch && press.pointer === BigInt(event.pointerId)
      && event.buttons === 1 && (event.button < 0 || event.button === 0)
      && (event.pointerType === 'mouse' || event.pointerType === 'pen');
  }

  nativeMouseDefault(event) {
    const press = this.nativeDragPress;
    return event.isTrusted === true && event.target === this.canvas && event.button === 0 && event.buttons === 1
      && event.sourceCapabilities?.firesTouchEvents !== true && press
      && press === this.outgoingDrag.press && press.epoch === this.outgoingDrag.epoch;
  }

  nativeDown(event, id) {
    const press = this.outgoingDrag.press;
    if (event.isTrusted !== true || event.isPrimary === false || event.button !== 0
        || !['mouse', 'pen'].includes(event.pointerType) || !press || press.input !== BigInt(id)
        || press.pointer !== BigInt(event.pointerId) || !this.launched || this.pendingAsync > 0) return;
    if (this.engine instanceof WorkerEngine) {
      this.nativeDragPress = press;
      this.canvas.draggable = true;
      return;
    }
    if (this.pendingCalls > 0 || this.tickInFlight) return;
    const down = { id, press, seen: false, ready: false };
    this.nativeDragDown = down;
    try {
      if (this.dirty) this.runTick(false);
    } finally {
      // No Promise/Worker completion may enable a finished DOM callback.
      this.nativeDragDown = null;
    }
    if (down.seen && down.ready && this.launched && !this.dirty && !this.tickInFlight
        && !(this.pendingCalls > 0) && !(this.pendingAsync > 0)
        && press === this.outgoingDrag.press && press.epoch === this.outgoingDrag.epoch) {
      this.nativeDragPress = press;
      this.canvas.draggable = true;
    }
  }

  cancelPointers() {
    this.resetNativeDrag();
    for (const pointerId of this.capturedPointers.keys()) this.cancelPointer(pointerId);
    this.touches.clear();
    this.touchPinch = null;
    this.touchRelease = null;
    this.textActivation = null;
  }

  onPointer(event) {
    let nativeDefault = false;
    // The normal implicit loss follows pointerup; it must preserve that
    // release's one-shot permission to open the software keyboard.
    if (event.type === 'lostpointercapture') {
      this.resetNativeDrag();
      event.preventDefault();
      this.cancelPointer(event.pointerId);
      return;
    }
    if (event.type !== 'pointerleave') {
      this.touchRelease = null;
      this.textActivation = null;
    }
    const touch = event.pointerType === 'touch';
    if (touch && event.type === 'pointerdown') this.touchDown(event);
    const button = event.button >= 0 ? BUTTONS[event.button] ?? null : null;
    switch (event.type) {
      case 'pointerdown': {
        this.resetNativeDrag();
        this.canvas.setPointerCapture?.(event.pointerId);
        this.focusSink();
        const id = this.pointer(event, 'down', button);
        this.nativeDown(event, id);
        nativeDefault = this.nativePointerDefault(event);
        break;
      }
      case 'pointermove':
        nativeDefault = this.nativePointerDefault(event);
        this.outgoingDrag.observeDevicePoint(this.nativeDevicePoint(event));
        // A second button pressed or released during a press arrives as a
        // move with `button` set (chorded buttons).
        if (button) {
          const bit = BUTTON_BITS.find(([name]) => name === button)?.[1] ?? 0;
          this.pointer(event, event.buttons & bit ? 'down' : 'up', button);
        } else {
          const id = this.pointer(event, 'move', null);
          if (touch) this.touchMoved(event, id);
        }
        break;
      case 'pointerup': {
        this.resetNativeDrag();
        const id = this.pointer(event, 'up', button);
        if (touch) {
          this.touchRelease = { id };
          this.touchUp(event);
        }
        break;
      }
      case 'pointercancel':
        this.resetNativeDrag();
        this.pointer(event, 'cancel', null);
        if (touch) this.touchUp(event);
        break;
      case 'pointerleave':
        if (!this.canvas.hasPointerCapture?.(event.pointerId)) this.pointer(event, 'leave', null);
        break;
    }
    if (!nativeDefault) event.preventDefault();
  }

  // Touch contacts (spec 06 §5.8 item 4). The core pinches with the first
  // two once their distance changes by more than the touch SLOP; a move it
  // leaves unconsumed zooms the page here, as an unconsumed ctrl+wheel does.
  touchDown(event) {
    this.touches.set(event.pointerId, this.position(event));
    if (this.touches.size === 2) {
      const distance = this.touchDistance();
      this.touchPinch = { start: distance, last: distance, pinching: false };
    }
  }

  touchMoved(event, id) {
    if (!this.touches.has(event.pointerId)) return;
    this.touches.set(event.pointerId, this.position(event));
    const pinch = this.touchPinch;
    if (!pinch || ![...this.touches.keys()].slice(0, 2).includes(event.pointerId)) return;
    const distance = this.touchDistance();
    if (!pinch.pinching && Math.abs(distance - pinch.start) * this.zoom * this.pixelRatio <= TOUCH_SLOP) return;
    pinch.pinching = true;
    if (distance > 0 && pinch.last > 0) this.zoomCandidates.set(id, { factor: distance / pinch.last });
    pinch.last = distance;
  }

  touchUp(event) {
    if ([...this.touches.keys()].slice(0, 2).includes(event.pointerId)) this.touchPinch = null;
    this.touches.delete(event.pointerId);
  }

  touchDistance() {
    const [a, b] = [...this.touches.values()];
    return Math.hypot(a.x - b.x, a.y - b.y);
  }

  // Browsers expose neither the device nor inertia, so every wheel input is
  // `source: mouse`, `phase: none`, `momentum: false` (spec 09 §4.4 item 3).
  onWheel(event) {
    event.preventDefault();
    const unit = event.deltaMode === 1 ? 'line' : event.deltaMode === 2 ? 'page' : 'px';
    const scale = unit === 'px' ? this.zoom : 1;
    const delta = { x: event.deltaX / scale, y: event.deltaY / scale };
    // A whole notch (line or page units, or an integral |delta| of at least
    // 50 px) steps the shell's page zoom one level; anything finer, such as
    // a pinch, zooms continuously.
    const notch = unit !== 'px' || (Number.isInteger(event.deltaY) && Math.abs(event.deltaY) >= 50);
    this.sendWheel(event, delta, unit, modifiersOf(event), notch);
  }

  sendWheel(event, delta, unit, modifiers, notch) {
    const id = this.input({
      type: 'wheel', position: this.position(event), delta, unit, modifiers, source: 'mouse', phase: null, momentum: false,
    });
    if ((modifiers.ctrl || modifiers.cmd) && delta.y !== 0) {
      this.zoomCandidates.set(id, notch ? { step: delta.y < 0 ? 1 : -1 } : { factor: 2 ** (-delta.y / 100) });
    }
  }

  // Safari reports trackpad pinch as gesture events, not ctrl+wheel; they
  // are sent as the ctrl+wheel other browsers produce (spec 09 §4.4 item 4),
  // with the delta that zooms by the same ratio (spec 07 §17 WHEEL_ZOOM).
  // On a touch screen Safari reports a two-finger pinch the same way; those
  // contacts already reach the core as touch pointers (spec 06 §5.8 item 4).
  onGesture(event) {
    event.preventDefault();
    if (this.touches.size) return;
    if (event.type === 'gesturestart') {
      this.gestureScale = 1;
      return;
    }
    if (event.type !== 'gesturechange' || !(event.scale > 0)) return;
    const ratio = event.scale / this.gestureScale;
    this.gestureScale = event.scale;
    const modifiers = { ...modifiersOf(event), ctrl: true };
    this.sendWheel(event, { x: 0, y: -100 * Math.log2(ratio) }, 'px', modifiers, false);
  }

  isMod(modifiers) {
    return this.os === 'macos' || this.os === 'ios' ? modifiers.cmd : modifiers.ctrl;
  }

  onKey(event) {
    if (this.semantics?.handleKey(event)) return;
    if (this.panel.contains(event.target) || this.panel.hasSelection()) return;
    // Keys the IME composition consumes are never sent (spec 09 §6.3 item 2).
    if (event.isComposing || event.keyCode === 229) return;
    const down = event.type === 'keydown';
    if (!down) {
      const sent = this.keysDown.get(event.code || event.key);
      if (!sent) return;
      this.keysDown.delete(event.code || event.key);
      event.preventDefault();
      const release = (key) => this.input({ ...key, phase: 'up', text: null, repeat: false, modifiers: modifiersOf(event) });
      release(sent);
      // macOS browsers swallow the releases of keys pressed with cmd held.
      if (sent.key === 'Cmd' && this.os === 'macos') {
        for (const [code, other] of this.keysDown) {
          this.keysDown.delete(code);
          release(other);
        }
      }
      return;
    }
    const altGraph = altGraphOf(event);
    const name = keyName(
      { key: event.key, code: event.code, shift: event.shiftKey, alt: event.altKey, altGraph },
      this.layoutMap,
    );
    if (!name) return;
    const physical = physicalName(event.code) ?? name;
    const modifiers = modifiersOf(event);
    // mod+v: the browser's paste event that follows carries the content
    // (spec 09 §4.4 item 6), so the keydown is neither sent nor prevented;
    // the paste event sends it as a key input with the pasted content.
    if (this.isMod(modifiers) && !modifiers.alt && (name === 'v' || physical === 'v')) {
      this.pendingPaste = { key: name, physical, repeat: event.repeat, modifiers, code: event.code || event.key };
      return;
    }
    event.preventDefault();
    if (!this.keyboardSeen) {
      this.keyboardSeen = true;
      this.refreshEnvironment();
    }
    const key = { type: 'key', key: name, physical, text: keyText({ key: event.key, name, modifiers, os: this.os }) };
    this.keysDown.set(event.code || event.key, key);
    const id = this.input({ ...key, phase: 'down', repeat: event.repeat, modifiers });
    if ((modifiers.ctrl || modifiers.cmd) && !modifiers.alt) {
      const step = { '=': 1, plus: 1, '-': -1, 0: 0 }[name];
      if (step !== undefined) this.zoomCandidates.set(id, { step });
    }
  }

  // Clipboard (spec 09 §4.4 item 6).

  onClipboard(event) {
    if (this.panel.contains(event.target) || this.panel.hasSelection()) return;
    event.preventDefault();
    if (event.type !== 'paste') {
      this.input({ type: 'clipboard', command: event.type, text: null, files: [] });
      return;
    }
    const data = event.clipboardData;
    const text = data && Array.from(data.types).includes('text/plain') ? data.getData('text/plain') : null;
    const files = Array.from(data?.files ?? []);
    // A paste started by mod+v is that key's down input; any other paste
    // (the browser's Edit menu) is a clipboard command.
    const pending = this.pendingPaste;
    this.pendingPaste = null;
    const paste = (records) => {
      if (!pending) return { type: 'clipboard', command: 'paste', text, files: records };
      const key = { type: 'key', key: pending.key, physical: pending.physical, text: null };
      this.keysDown.set(pending.code, key);
      return {
        ...key,
        phase: 'down',
        repeat: pending.repeat,
        modifiers: pending.modifiers,
        clipboard: { text, files: records },
      };
    };
    if (files.length === 0) {
      this.input(paste([]));
      return;
    }
    this.postAsync(async () => {
      const records = await Promise.all(files.map((f) => this.fileRecord(f)));
      return { type: 'input', id: BigInt(this.nextInputId++), input: paste(records) };
    });
  }

  // External drag input. Snapshot the event before any asynchronous file read.
  onDrop(event) {
    if (this.panel.contains(event.target)) return;
    const phase = { dragenter: 'enter', dragover: 'over', dragleave: 'leave', drop: 'drop' }[event.type];
    if (!phase) return;
    if (phase === 'leave' && event.relatedTarget && this.canvas.contains?.(event.relatedTarget)) return;
    event.preventDefault();
    const data = event.dataTransfer;
    const types = Array.from(data?.types ?? []);
    const offered = [];
    if (types.includes('Files')) offered.push('files');
    if (types.includes('text/plain')) offered.push('plain-text');
    const snapshot = { type: 'drop', phase, position: this.position(event), offered,
      modifiers: modifiersOf(event), text: phase === 'drop' && types.includes('text/plain') ? data.getData('text/plain') : null };
    const files = phase === 'drop' ? Array.from(data?.files ?? []) : [];
    if (files.length === 0) {
      this.input({ ...snapshot, files: [] });
    } else {
      this.postAsync(async () => ({ type: 'input', id: BigInt(this.nextInputId++),
        input: { ...snapshot, files: await Promise.all(files.map((file) => this.fileRecord(file))) } }));
    }
  }

  // Text input (spec 09 §6).

  createTextElements() {
    const make = (tag, type) => {
      const el = document.createElement(tag);
      if (type) el.type = type;
      el.className = 'desen-text-input';
      el.setAttribute('aria-hidden', 'true');
      el.tabIndex = -1;
      el.addEventListener('beforeinput', (e) => this.onBeforeInput(e));
      el.addEventListener('input', (e) => this.onTextInput(e));
      el.addEventListener('compositionstart', () => this.onCompositionStart());
      el.addEventListener('compositionend', (e) => this.onCompositionEnd(e));
      el.addEventListener('select', () => this.onSelect());
      document.body.append(el);
      return el;
    };
    this.textElements = {
      line: make('input', 'text'),
      multiline: make('textarea'),
      secure: make('input', 'password'),
    };
  }

  focusSink() {
    const target = this.text?.element ?? this.canvas;
    if (document.activeElement !== target) target.focus({ preventScroll: true });
  }

  session(s) {
    this.textActivation = null;
    if (s.phase === 'close') {
      this.semantics?.setInput(null, null);
      if (this.text) {
        const { element } = this.text;
        this.text = null;
        element.blur();
        element.value = '';
        this.canvas.focus({ preventScroll: true });
      }
      return;
    }
    const element = s.secure ? this.textElements.secure : this.textElements[s.inputType];
    if (this.text && this.text.element !== element) {
      this.text.element.blur();
      this.text.element.value = '';
    }
    const composing = this.text?.element === element && this.text.composing;
    this.text = { element, session: s, composing, compositionStart: this.text?.compositionStart ?? 0 };
    this.semantics?.setInput(s.target ?? null, element);
    this.configure(element, s);
    if (s.reset && composing) {
      // Ends the platform's composition: an IME drops its state on blur.
      this.text.composing = false;
      element.blur();
    }
    if (!this.text.composing) this.mirror(element, s);
    this.placeCaret(element, s.caret);
    if (document.activeElement !== element) element.focus({ preventScroll: true });
  }

  configure(element, s) {
    element.readOnly = s.readonly || !s.editable;
    element.inputMode = INPUT_MODES[s.keyboardType] ?? 'text';
    element.enterKeyHint = s.inputType === 'line' ? 'done' : 'enter';
    const plain = s.secure || PLAIN_KEYBOARDS.has(s.keyboardType);
    element.spellcheck = !plain;
    element.setAttribute('autocorrect', plain ? 'off' : 'on');
    element.setAttribute('autocapitalize', plain ? 'off' : 'sentences');
    element.autocomplete = s.autocomplete ? AUTOFILL[s.autocomplete] ?? s.autocomplete : 'off';
  }

  mirror(element, s) {
    if (element.value !== s.value) element.value = s.value;
    const a = cpToUtf16(s.value, s.selection.start);
    const b = cpToUtf16(s.value, s.selection.end);
    element.setSelectionRange(Math.min(a, b), Math.max(a, b), a > b ? 'backward' : 'forward');
  }

  // The element sits on the caret so the IME window and the on-screen
  // keyboard follow it (spec 09 §6.1 item 2).
  placeCaret(element, caret) {
    const style = element.style;
    const height = Math.max(1, caret.height * this.zoom);
    style.left = `${caret.x * this.zoom}px`;
    style.top = `${caret.y * this.zoom}px`;
    style.height = `${height}px`;
    style.fontSize = `${height}px`;
    style.lineHeight = `${height}px`;
  }

  // The element's selection in code points.
  selectionOf(element) {
    const a = utf16ToCp(element.value, element.selectionStart ?? 0);
    const b = utf16ToCp(element.value, element.selectionEnd ?? 0);
    return { start: a, end: b };
  }

  onBeforeInput(event) {
    if (!this.text || event.isComposing || event.inputType.includes('Composition')) return;
    event.preventDefault();
    const session = this.text.session;
    const text = event.data ?? event.dataTransfer?.getData('text/plain') ?? '';
    const range = this.selectionOf(this.text.element);
    const lo = Math.min(session.selection.start, session.selection.end);
    const hi = Math.max(session.selection.start, session.selection.end);
    const sameSelection = range.start === lo && range.end === hi;
    const del = (direction, unit) => this.input({ type: 'delete', direction, unit });
    switch (event.inputType) {
      case 'insertText':
      case 'insertReplacementText':
      case 'insertFromYank':
        this.input(sameSelection ? { type: 'insert', text } : { type: 'replace', range, text });
        break;
      // An on-screen keyboard's Return is a key press (spec 09 §6.3 item 3).
      case 'insertLineBreak':
      case 'insertParagraph': {
        const key = { type: 'key', key: 'Enter', physical: 'Enter', text: null, repeat: false, modifiers: modifiersOf(event) };
        this.input({ ...key, phase: 'down' });
        this.input({ ...key, phase: 'up' });
        break;
      }
      case 'deleteContentBackward':
        del('backward', 'grapheme');
        break;
      case 'deleteContentForward':
        del('forward', 'grapheme');
        break;
      case 'deleteWordBackward':
        del('backward', 'word');
        break;
      case 'deleteWordForward':
        del('forward', 'word');
        break;
      case 'deleteSoftLineBackward':
      case 'deleteHardLineBackward':
        del('backward', 'line');
        break;
      case 'deleteSoftLineForward':
      case 'deleteHardLineForward':
        del('forward', 'line');
        break;
      // Paste, cut, drag and history arrive through their own events or
      // key chords; formatting does not apply.
      default:
        break;
    }
  }

  onCompositionStart() {
    if (!this.text) return;
    this.text.composing = true;
    const element = this.text.element;
    this.text.compositionStart = Math.min(element.selectionStart ?? 0, element.selectionEnd ?? 0);
  }

  onTextInput(event) {
    if (!this.text?.composing || event.inputType !== 'insertCompositionText') return;
    const text = event.data ?? '';
    const element = this.text.element;
    const caret = Math.max(0, (element.selectionEnd ?? 0) - this.text.compositionStart);
    const cursor = Math.min(utf16ToCp(text, caret), utf16ToCp(text, text.length));
    this.input({ type: 'compose', text, cursor });
  }

  onCompositionEnd(event) {
    if (!this.text?.composing) return;
    this.text.composing = false;
    const text = event.data ?? '';
    this.input(text === '' ? { type: 'compose-cancel' } : { type: 'compose-end', text });
  }

  // Selection gestures of the platform (spec 09 §6.2 `select`).
  onSelect() {
    if (!this.text || this.text.composing || document.activeElement !== this.text.element) return;
    const range = this.selectionOf(this.text.element);
    const s = this.text.session.selection;
    const lo = Math.min(s.start, s.end);
    const hi = Math.max(s.start, s.end);
    if (range.start !== lo || range.end !== hi) this.input({ type: 'select', range });
  }

  // Wiring.

  observeSize() {
    const measure = (entry) => {
      // Layout and presentation share the browser's CSS-to-raster ratio.
      // A physical display box can differ during viewport emulation.
      const width = Math.round(entry.contentRect.width * devicePixelRatio);
      const height = Math.round(entry.contentRect.height * devicePixelRatio);
      this.deviceSize = { width, height };
      this.refreshEnvironment();
    };
    const observer = new ResizeObserver((entries) => entries.forEach(measure));
    try {
      observer.observe(document.documentElement, { box: 'device-pixel-content-box' });
    } catch {
      observer.observe(document.documentElement);
    }
    // devicePixelRatio changes (moving between screens, browser zoom).
    const watchRatio = () => {
      const query = window.matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
      query.addEventListener('change', () => {
        const viewport = document.documentElement.getBoundingClientRect();
        this.deviceSize = {
          width: Math.round(viewport.width * devicePixelRatio),
          height: Math.round(viewport.height * devicePixelRatio),
        };
        this.refreshEnvironment();
        watchRatio();
      }, { once: true });
    };
    watchRatio();
  }

  listen() {
    this.navigation = new BrowserNavigation({ basePath: this.basePath, input: (kind) => this.input(kind) });
    this.navigation.listen();
    const canvas = this.canvas;
    for (const type of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel', 'pointerleave', 'lostpointercapture']) {
      canvas.addEventListener(type, (e) => this.onPointer(e));
    }
    for (const type of ['dragstart', 'dragend']) {
      canvas.addEventListener(type, (event) => this.onOutgoingDrag(event));
    }
    // Safari can synthesize a mouse down after the text session opens.
    // The core owns focus. A confirmed touch can request the native keyboard
    // here without predicting a target or letting the DOM steal the sink.
    canvas.addEventListener('mousedown', (e) => {
      if (!this.nativeMouseDefault(e)) e.preventDefault();
      const release = this.touchRelease;
      this.touchRelease = null;
      const activation = this.textActivation;
      this.textActivation = null;
      if (activation && activation.release === release && this.text?.element === activation.element
          && document.activeElement === activation.element) {
        activation.element.focus({ preventScroll: true });
      }
    });
    canvas.addEventListener('wheel', (e) => this.onWheel(e), { passive: false });
    for (const type of ['dragenter', 'dragover', 'dragleave', 'drop']) {
      canvas.addEventListener(type, (event) => this.onDrop(event));
    }
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
    for (const type of ['gesturestart', 'gesturechange', 'gestureend']) {
      document.addEventListener(type, (e) => this.onGesture(e), { passive: false });
    }
    window.addEventListener('keydown', (e) => this.onKey(e), true);
    window.addEventListener('keyup', (e) => this.onKey(e), true);
    for (const type of ['copy', 'cut', 'paste']) document.addEventListener(type, (e) => this.onClipboard(e));
    // Software keyboards can move a collapsed caret without a select event.
    document.addEventListener('selectionchange', () => this.onSelect());

    const refresh = () => this.refreshEnvironment();
    window.addEventListener('focus', refresh);
    window.addEventListener('blur', () => {
      this.keysDown.clear();
      this.touchRelease = null;
      this.textActivation = null;
      refresh();
    });
    document.addEventListener('visibilitychange', refresh);
    document.addEventListener('fullscreenchange', refresh);
    window.addEventListener('languagechange', refresh);
    for (const query of [
      '(pointer: coarse)', '(pointer: fine)', '(pointer: none)', '(any-pointer: fine)', '(hover: hover)',
      '(prefers-color-scheme: dark)', '(prefers-reduced-motion: reduce)',
      '(prefers-reduced-transparency: reduce)', '(prefers-contrast: more)',
    ]) {
      window.matchMedia(query).addEventListener('change', refresh);
    }
    navigator.keyboard?.addEventListener?.('layoutchange', () => this.readLayout());
    this.observeSize();
  }

  async readLayout() {
    try {
      this.layoutMap = (await navigator.keyboard?.getLayoutMap?.()) ?? null;
    } catch {
      this.layoutMap = null;
    }
  }
}

async function fetchBytes(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: ${response.status} ${response.statusText}`);
  return new Uint8Array(await response.arrayBuffer());
}

/**
 * Whether a failed load may run the last-good archive. A development page
 * turns it off with `?fallback=0` (or `start({ fallback: false })`), so a
 * failed load shows its own diagnostics instead of an older archive running.
 */
export function fallbackEnabled(options, params) {
  return options.fallback ?? params.get('fallback') !== '0';
}

/**
 * The address the query string gives for `name`; null when it gives none, and an
 * empty value is none. Anyone can write a page's query string by sending a link,
 * so it may only name the page's own origin: an address on another origin, or one
 * without an origin (`data:`), throws, and the start stops. Addresses the page's
 * own code passes to `start()` are the page's choice and are not checked.
 */
export function queryAddress(params, name, page) {
  const value = params.get(name);
  if (!value) return null;
  const origin = new URL(page).origin;
  const target = new URL(value, page).origin;
  if (target !== origin) {
    throw new Error(`?${name}= may only name this page's origin (${origin}), not ${target === 'null' ? value : target}`);
  }
  return value;
}

/**
 * The address of the app's `bindings.json` (spec 09 §4.2 item 3): `?bindings=<url>`
 * or `start({ bindings })`, like the package's; null when the page names none.
 */
export function bindingsAddress(options, params, page) {
  return Object.hasOwn(options, 'bindings') ? options.bindings : queryAddress(params, 'bindings', page);
}

/**
 * The registry the page's release check asks (spec 09 §7.4): `?registry=<url>`
 * or `start({ registry })`, resolved against the page; null when the page
 * names none, and then there is no check.
 */
export function registryAddress(options, params, page) {
  const value = Object.hasOwn(options, 'registry') ? options.registry : queryAddress(params, 'registry', page);
  return value ? new URL(value, page).href : null;
}

/** Where the shell writes what the release check finds, for the developer. */
export const report = (line) => console.info(`desen: ${line}`);

// Spec 09 §7.3, §7.4: the current archive — the release fetched for this
// build, else the page's — then the archive that last loaded on this
// device, unless the fallback is off (`release.js`). The app is the one
// whose archive is at `source` (default `app.dsnpkg` beside the page). The
// app's bindings go with every archive. What runs is `shell.running`.
export async function loadPackage(shell, archive, { source, fallback = true, bindings = null, registry = null } = {}) {
  const running = await loadArchives(shell, archive, { source, fallback, bindings, registry, report: shell.report ?? report });
  if (!running) return false;
  shell.resetNativeDrag?.();
  shell.outgoingDrag?.reset();
  shell.stores?.reset(archiveOwner(running.bytes));
  shell.running = running;
  return true;
}

/**
 * Starts the shell. Options default to the page's query string:
 * `?wasm=<url>` (default desen_shell_web.wasm), `?package=<url>`
 * (default app.dsnpkg, a DSNPKG1 archive), `?bindings=<url>` (the app's
 * bindings.json; none by default, see `bindingsAddress`) and `?fallback=0`
 * (no fallback to the last-good archive; see `fallbackEnabled`) and
 * `?registry=<url>` (the release check's registry; none by default, see
 * `registryAddress`). Bindings the page names but the shell cannot read
 * stop the start: the app would run without the backend the page asked
 * for. The query string may only name the page's own origin (see
 * `queryAddress`).
 */
export async function start(options = {}) {
  performance.mark?.('desen:startup-start');
  const page = location.href;
  const params = new URLSearchParams(location.search);
  const canvas = options.canvas ?? document.getElementById('desen-canvas');
  const panel = new Panel(options.panel ?? document.getElementById('desen-diagnostics'));
  let enginePromise = null;
  try {
    const bindingsUrl = bindingsAddress(options, params, page);
    const registry = registryAddress(options, params, page);
    const wasmUrl = options.wasm ?? queryAddress(params, 'wasm', page) ?? 'desen_shell_web.wasm';
    const packageUrl = options.package ?? queryAddress(params, 'package', page) ?? 'app.dsnpkg';
    const module = compileModule(new URL(wasmUrl, page).href);
    enginePromise = WorkerEngine.create(module, canvas).then((engine) => {
      performance.mark?.('desen:module-ready');
      return engine;
    });
    const [engine, archive, bindings] = await Promise.all([
      enginePromise,
      fetchBytes(packageUrl).catch((error) => {
        panel.note(String(error));
        return null;
      }),
      bindingsUrl === null ? null : fetchBytes(bindingsUrl),
    ]);
    const shell = new WebShell({ engine, canvas, panel, basePath: options.basePath ?? '/' });
    performance.mark?.('desen:network-ready');
    shell.safeAreaProbe = document.getElementById('desen-safe-area');
    shell.createTextElements();
    await Promise.all([shell.readLayout(), shell.readPermissions()]);
    performance.mark?.('desen:environment-ready');
    const fallback = fallbackEnabled(options, params);
    const source = new URL(packageUrl, page).href;
    if (!(await loadPackage(shell, archive, { source, fallback, bindings, registry }))) {
      engine.close();
      return null;
    }
    performance.mark?.('desen:package-ready');
    shell.listen();
    shell.launch();
    // The check never changes what runs; what it keeps runs from the next open.
    if (shell.running.checks) {
      shell.releaseCheck = checkRelease(engine, shell.running.kept, { registry, bindings, running: shell.running }, report)
        .catch((error) => report(`release check: ${error}`));
    }
    canvas.focus({ preventScroll: true });
    return shell;
  } catch (error) {
    enginePromise?.then((engine) => engine.close(), () => {});
    panel.note(`the shell could not start: ${error}`);
    return null;
  }
}
