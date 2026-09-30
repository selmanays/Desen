// The web shell's page side (spec 09 §4–§6): it turns browser events into
// shell → core messages, ticks the engine on vsync and applies its outputs.
// The engine itself runs in the WebAssembly module (crates/desen-shell-web).

import { decodeOutput, encodeMessage } from './wire.js';
import { HttpTransport } from './http.js';
import { altGraphOf, keyName, keyText, modifiersOf, physicalName } from './keys.js';

// Spec 07 §16 RESPONSE_SIZE: larger files cross without their bytes.
const RESPONSE_SIZE = 16 * 1024 * 1024;
const ZOOM_LEVELS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5];
const STORAGE_PREFIX = 'desen:';
const LAST_GOOD_CACHE = 'desen-archives';
const MAX_PANEL_ROWS = 200;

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

/** The page's module: one engine instance and its C ABI. Exported for web/tests/fallback.test.mjs. */
export class Engine {
  constructor(instance) {
    this.x = instance.exports;
    this.handle = this.x.desen_create();
  }

  bytesAt(ptr, len) {
    return new Uint8Array(this.x.memory.buffer, ptr >>> 0, len >>> 0);
  }

  write(bytes) {
    const ptr = this.x.desen_alloc(bytes.length);
    this.bytesAt(ptr, bytes.length).set(bytes);
    return ptr;
  }

  output(len) {
    return decodeOutput(this.bytesAt(this.x.desen_output_ptr(this.handle), len));
  }

  send(message) {
    const bytes = encodeMessage(message);
    return this.output(this.x.desen_send(this.handle, this.write(bytes), bytes.length));
  }

  /**
   * `load` (spec 09 §4.2). Without bindings it goes through `desen_load`;
   * with the app's `bindings.json` bytes it is the wire's load message.
   */
  load(t, archive, bindings = null) {
    if (bindings !== null) return this.send({ t, type: 'load', archive, hash: null, bindings });
    return this.output(this.x.desen_load(this.handle, t, this.write(archive), archive.length));
  }

  tick(t) {
    return this.output(this.x.desen_tick(this.handle, t));
  }

  pixels(width, height) {
    const len = this.x.desen_pixels_len(this.handle) >>> 0;
    if (len !== width * height * 4) return null;
    const ptr = this.x.desen_pixels_ptr(this.handle) >>> 0;
    return new Uint8ClampedArray(this.x.memory.buffer, ptr, len);
  }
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
  constructor({ engine, canvas, panel, network = {} }) {
    this.engine = engine;
    this.canvas = canvas;
    this.context = canvas.getContext('2d');
    this.panel = panel;
    this.os = detectOs();
    this.zoom = 1;
    this.deviceSize = {
      width: Math.round(window.innerWidth * devicePixelRatio),
      height: Math.round(window.innerHeight * devicePixelRatio),
    };
    this.launched = false;
    this.lastT = 0;
    this.nextInputId = 1;
    this.dirty = false;
    this.tickPending = false;
    this.dueTimer = 0;
    this.schedule = { due: null, vsync: false };
    this.zoomCandidates = new Map();
    this.keysDown = new Map();
    // A mod+v keydown waiting for the browser's paste event.
    this.pendingPaste = null;
    this.keyboardSeen = false;
    this.layoutMap = null;
    this.permissions = { camera: 'unsupported', microphone: 'unsupported', notifications: 'unsupported' };
    this.files = new Map();
    this.nextFileRef = 1n;
    this.fetches = new Map();
    this.fileSaves = new Map();
    this.fileOpens = new Map();
    this.http = new HttpTransport({
      ...network,
      files: this.files,
      respond: (request, part) => this.post({ type: 'response', request, part }),
    });
    this.pendingAsync = 0;
    this.outbox = Promise.resolve();
    this.gestureScale = 1;
    this.text = null;
    this.environment = null;
  }

  // Messages.

  time() {
    this.lastT = Math.max(this.lastT, now());
    return this.lastT;
  }

  post(message) {
    if (!this.launched) return;
    if (this.pendingAsync > 0) {
      this.outbox = this.outbox.then(() => this.deliver(message));
    } else {
      this.deliver(message);
    }
  }

  // Keeps stream order when a message needs asynchronous work first
  // (reading pasted or opened files): later messages wait for it.
  postAsync(produce) {
    if (!this.launched) return;
    this.pendingAsync++;
    this.outbox = this.outbox
      .then(produce)
      .then((message) => message && this.deliver(message))
      .catch((error) => this.panel.note(String(error)))
      .finally(() => this.pendingAsync--);
  }

  deliver(message) {
    if (!this.launched) return;
    const out = this.call(() => this.engine.send({ ...message, t: this.time() }));
    if (!out) return;
    this.handleOutput(out);
    this.dirty = true;
    this.requestTick();
  }

  // A trap in the module leaves the instance unusable: report it and stop.
  call(body) {
    try {
      return body();
    } catch (error) {
      this.launched = false;
      clearTimeout(this.dueTimer);
      this.panel.note(`the engine stopped: ${error}`);
      return null;
    }
  }

  input(input) {
    const id = this.nextInputId++;
    this.post({ type: 'input', id: BigInt(id), input });
    return id;
  }

  // Ticks (spec 09 §4.8, §5.11).

  requestTick() {
    if (this.tickPending) return;
    this.tickPending = true;
    if (document.visibilityState === 'hidden') {
      setTimeout(() => this.runTick(), 0);
    } else {
      requestAnimationFrame(() => this.runTick());
    }
  }

  runTick() {
    this.tickPending = false;
    const t = now();
    const due = this.schedule.due;
    if (!this.dirty && !this.schedule.vsync && !(due !== null && t >= due)) {
      this.planTick();
      return;
    }
    this.dirty = false;
    this.lastT = Math.max(this.lastT, t);
    const out = this.launched ? this.call(() => this.engine.tick(this.lastT)) : null;
    if (out) this.handleOutput(out);
  }

  planTick() {
    clearTimeout(this.dueTimer);
    const hidden = document.visibilityState === 'hidden';
    if (this.dirty || (this.schedule.vsync && !hidden)) {
      this.requestTick();
    } else if (this.schedule.due !== null && !hidden) {
      this.dueTimer = setTimeout(() => this.requestTick(), Math.max(0, this.schedule.due - now()));
    }
  }

  // Outputs (spec 09 §5).

  handleOutput(out) {
    switch (out.type) {
      case 'tick':
        if (out.frame) this.present(out.frame);
        for (const request of out.requests) this.request(request);
        for (const { id, consumed } of out.inputs) this.settleInput(Number(id), consumed);
        this.panel.add('runtime', out.diagnostics);
        this.schedule = out.schedule;
        this.planTick();
        break;
      case 'rejected':
        this.panel.note(`message rejected: ${out.reason}`);
        break;
      case 'load':
      case 'none':
        break;
    }
  }

  present(frame) {
    const { width, height } = frame;
    if (width === 0 || height === 0) return;
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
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
      case 'window':
        this.windowRequest(q);
        break;
      case 'file-open':
        this.openFiles(q);
        break;
      case 'file-save':
        this.saveFile(q);
        break;
      case 'image-fetch':
        this.fetchImage(q);
        break;
      case 'http':
        this.http.send(q);
        break;
      case 'http-cancel':
        this.fetches.get(q.id)?.abort();
        this.fetches.delete(q.id);
        this.http.cancel(q.id);
        break;
      // The browser cannot open its edit menu on request (spec 09 §5.10).
      case 'edit-menu':
      case 'edit-menu-close':
        break;
      case 'request-cancel': {
        this.fileOpens?.delete(q.id);
        const pending = this.fileSaves?.get(q.id);
        this.fileSaves?.delete(q.id);
        pending?.controller?.abort();
        pending?.writer?.abort?.().catch(() => {});
        break;
      }
    }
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
    return { reference, name: file.name, mimeType: file.type, size: BigInt(file.size), bytes };
  }

  openFiles(q) {
    const picker = document.createElement('input');
    picker.type = 'file';
    picker.multiple = q.multiple;
    picker.accept = q.accept.join(',');
    this.fileOpens ??= new Map();
    this.fileOpens.set(q.id, picker);
    const current = () => this.fileOpens.get(q.id) === picker;
    const finish = (part) => {
      if (!current()) return;
      this.fileOpens.delete(q.id);
      this.data(q.id, part);
    };
    picker.addEventListener('change', () => {
      if (!current()) return;
      const files = Array.from(picker.files ?? []);
      this.postAsync(async () => {
        try {
          const records = await Promise.all(files.map((f) => this.fileRecord(f)));
          if (!current()) return null;
          this.fileOpens.delete(q.id);
          return { type: 'data', request: q.id, part: { type: 'end', value: records.map((file) => ({ file })) } };
        } catch (error) {
          if (!current()) return null;
          this.fileOpens.delete(q.id);
          return { type: 'data', request: q.id, part: { type: 'error', kind: 'network', message: String(error) } };
        }
      });
    });
    picker.addEventListener('cancel', () => finish({ type: 'cancelled' }));
    try {
      picker.click();
    } catch (error) {
      finish({ type: 'error', kind: 'denied', message: String(error) });
    }
  }

  async saveFile(q) {
    this.fileSaves ??= new Map();
    const pending = { controller: null, writer: null };
    this.fileSaves.set(q.id, pending);
    const current = () => this.fileSaves.get(q.id) === pending;
    const reply = (part) => { if (current()) this.data(q.id, part); };
    try {
      if (typeof window.showSaveFilePicker !== 'function') {
        reply({ type: 'error', kind: 'unsupported', message: 'This browser has no observable file save picker.' });
        return;
      }
      const handle = await window.showSaveFilePicker({ suggestedName: q.name });
      if (!current()) return;
      const writer = await handle.createWritable();
      pending.writer = writer;
      if (!current()) { await writer.abort(); return; }
      if (q.url !== null) {
        pending.controller = new AbortController();
        const response = await fetch(q.url, {
          signal: pending.controller.signal, credentials: 'omit', referrerPolicy: 'no-referrer', redirect: 'error',
        });
        if (!current()) return;
        if (!response.ok) throw new Error(`file download HTTP ${response.status}`);
        const length = Number(response.headers.get('content-length'));
        const coding = response.headers.get('content-encoding')?.trim().toLowerCase();
        // Fetch supplies decoded bytes. CORS may hide Content-Encoding;
        // only a full header view or explicit identity measures the same bytes.
        const sameBytes = coding === 'identity' || (!coding && ['basic', 'default'].includes(response.type));
        const total = sameBytes && Number.isFinite(length) && length > 0 ? length : null;
        let received = 0;
        const reader = response.body?.getReader();
        if (!reader) throw new Error('file download has no body');
        for (;;) {
          const { done, value } = await reader.read();
          if (!current()) return;
          if (done) break;
          received += value.byteLength;
          await writer.write(value);
          if (!current()) return;
          if (total !== null) reply({ type: 'update', value: { record: [['progress', Math.min(1, received / total)]] } });
        }
      } else {
        if (q.content === null) throw new Error('nothing to save');
        await writer.write(q.content);
        if (!current()) return;
      }
      if (!current()) return;
      await writer.close();
      reply({ type: 'end', value: null });
    } catch (error) {
      try { await pending.writer?.abort(); } catch { /* The writer may already be closed. */ }
      if (error.name === 'AbortError') reply({ type: 'cancelled' });
      else reply({ type: 'error', kind: error.name === 'NotAllowedError' || error.name === 'SecurityError' ? 'denied' : 'network', message: String(error) });
    } finally {
      if (current()) this.fileSaves.delete(q.id);
    }
  }

  async fetchImage(q) {
    const controller = new AbortController();
    this.fetches.set(q.id, controller);
    const respond = (part) => this.fetches.has(q.id) && this.post({ type: 'response', request: q.id, part });
    try {
      const response = await fetch(q.url, { signal: controller.signal, credentials: 'omit' });
      const headers = [];
      response.headers.forEach((value, name) => headers.push({ name, value }));
      respond({ type: 'head', status: response.status, headers });
      const reader = response.body?.getReader();
      while (reader) {
        const { done, value } = await reader.read();
        if (done) break;
        respond({ type: 'chunk', bytes: value });
      }
      respond({ type: 'end' });
    } catch {
      respond({ type: 'error', reason: 'network' });
    } finally {
      this.fetches.delete(q.id);
    }
  }

  setCursor(q) {
    let css = CSS_CURSORS[q.kind] ?? 'auto';
    if (q.image) {
      const { width, height, hotspot, pixels } = q.image;
      const bitmap = document.createElement('canvas');
      bitmap.width = width;
      bitmap.height = height;
      bitmap.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height), 0, 0);
      const url = bitmap.toDataURL('image/png');
      const scale = devicePixelRatio || 1;
      const x = Math.round(hotspot.x / scale);
      const y = Math.round(hotspot.y / scale);
      const fallback = q.kind === 'custom' ? 'auto' : css;
      this.canvas.style.cursor = `image-set(url("${url}") ${scale}x) ${x} ${y}, ${fallback}`;
      if (this.canvas.style.cursor) return;
      css = `url("${url}") ${Math.round(hotspot.x)} ${Math.round(hotspot.y)}, ${fallback}`;
    }
    this.canvas.style.cursor = css;
  }

  // Consumed inputs (spec 09 §5.10): the only default the web shell applies
  // to an unconsumed input is page zoom, which it performs itself.
  settleInput(id, consumed) {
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
        return permissionState(status.state);
      } catch {
        return null;
      }
    };
    const media = Boolean(navigator.mediaDevices?.getUserMedia);
    this.permissions.camera = (await query('camera')) ?? (media ? 'prompt' : 'unsupported');
    this.permissions.microphone = (await query('microphone')) ?? (media ? 'prompt' : 'unsupported');
    this.permissions.notifications = 'Notification' in window
      ? (await query('notifications')) ?? permissionState(Notification.permission)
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
      deepLink: null,
      cursors: Object.keys(CSS_CURSORS),
    });
  }

  // Input (spec 09 §4.4).

  position(event) {
    return { x: event.clientX / this.zoom, y: event.clientY / this.zoom };
  }

  pointer(event, phase, button) {
    const buttons = BUTTON_BITS.filter(([, bit]) => event.buttons & bit).map(([name]) => name);
    this.input({
      type: 'pointer',
      phase,
      pointer: BigInt(Math.max(0, event.pointerId)),
      pointerType: event.pointerType === 'pen' ? 'pen' : event.pointerType === 'touch' ? 'touch' : 'mouse',
      button,
      buttons,
      position: this.position(event),
      pressure: event.pressure,
      modifiers: modifiersOf(event),
    });
  }

  onPointer(event) {
    event.preventDefault();
    const button = event.button >= 0 ? BUTTONS[event.button] ?? null : null;
    switch (event.type) {
      case 'pointerdown':
        this.canvas.setPointerCapture?.(event.pointerId);
        this.focusSink();
        this.pointer(event, 'down', button);
        break;
      case 'pointermove':
        // A second button pressed or released during a press arrives as a
        // move with `button` set (chorded buttons).
        if (button) {
          const bit = BUTTON_BITS.find(([name]) => name === button)?.[1] ?? 0;
          this.pointer(event, event.buttons & bit ? 'down' : 'up', button);
        } else {
          this.pointer(event, 'move', null);
        }
        break;
      case 'pointerup':
        this.pointer(event, 'up', button);
        break;
      case 'pointercancel':
        this.pointer(event, 'cancel', null);
        break;
      case 'pointerleave':
        if (!this.canvas.hasPointerCapture?.(event.pointerId)) this.pointer(event, 'leave', null);
        break;
    }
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
  onGesture(event) {
    event.preventDefault();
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
    if (s.phase === 'close') {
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
    if (!this.text || this.text.composing) return;
    const range = this.selectionOf(this.text.element);
    const s = this.text.session.selection;
    const lo = Math.min(s.start, s.end);
    const hi = Math.max(s.start, s.end);
    if (range.start !== lo || range.end !== hi) this.input({ type: 'select', range });
  }

  // Wiring.

  observeSize() {
    const measure = (entry) => {
      const box = entry.devicePixelContentBoxSize?.[0];
      const width = box ? box.inlineSize : Math.round(entry.contentRect.width * devicePixelRatio);
      const height = box ? box.blockSize : Math.round(entry.contentRect.height * devicePixelRatio);
      this.deviceSize = { width, height };
      this.refreshEnvironment();
    };
    const observer = new ResizeObserver((entries) => entries.forEach(measure));
    try {
      observer.observe(this.canvas, { box: 'device-pixel-content-box' });
    } catch {
      observer.observe(this.canvas);
    }
    // devicePixelRatio changes (moving between screens, browser zoom).
    const watchRatio = () => {
      const query = window.matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
      query.addEventListener('change', () => {
        this.refreshEnvironment();
        watchRatio();
      }, { once: true });
    };
    watchRatio();
  }

  listen() {
    const canvas = this.canvas;
    for (const type of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel', 'pointerleave']) {
      canvas.addEventListener(type, (e) => this.onPointer(e));
    }
    canvas.addEventListener('wheel', (e) => this.onWheel(e), { passive: false });
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
    for (const type of ['gesturestart', 'gesturechange', 'gestureend']) {
      document.addEventListener(type, (e) => this.onGesture(e), { passive: false });
    }
    window.addEventListener('keydown', (e) => this.onKey(e), true);
    window.addEventListener('keyup', (e) => this.onKey(e), true);
    for (const type of ['copy', 'cut', 'paste']) document.addEventListener(type, (e) => this.onClipboard(e));

    const refresh = () => this.refreshEnvironment();
    window.addEventListener('focus', refresh);
    window.addEventListener('blur', () => {
      this.keysDown.clear();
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

async function instantiate(url) {
  const response = fetch(url);
  try {
    return (await WebAssembly.instantiateStreaming(response, {})).instance;
  } catch {
    // Servers that do not send application/wasm.
    const bytes = await (await fetch(url)).arrayBuffer();
    return (await WebAssembly.instantiate(bytes, {})).instance;
  }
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
  return options.bindings ?? queryAddress(params, 'bindings', page);
}

// Spec 09 §7.3: when the archive cannot be fetched or does not load, the
// shell tries the archive that last loaded on this device, unless the
// fallback is off. The app's bindings go with either archive.
export async function loadPackage(shell, archive, { fallback = true, bindings = null } = {}) {
  const cache = 'caches' in window ? await caches.open(LAST_GOOD_CACHE).catch(() => null) : null;
  if (archive) {
    const loaded = shell.engine.load(now(), archive, bindings);
    shell.panel.add('load', loaded.diagnostics);
    if (loaded.ok) {
      await cache?.put('last-good', new Response(archive)).catch(() => {});
      return true;
    }
    shell.panel.note(`package failed to load (${loaded.reason})`);
  }
  if (!fallback) {
    shell.panel.note('not running the last archive that loaded on this device: the fallback is off');
    return false;
  }
  const previous = await cache?.match('last-good').catch(() => null);
  if (!previous) return false;
  const retry = shell.engine.load(now(), new Uint8Array(await previous.arrayBuffer()), bindings);
  shell.panel.add('load', retry.diagnostics);
  if (retry.ok) shell.panel.note('running the last archive that loaded on this device');
  return retry.ok;
}

/**
 * Starts the shell. Options default to the page's query string:
 * `?wasm=<url>` (default desen_shell_web.wasm), `?package=<url>`
 * (default app.dsnpkg, a DSNPKG1 archive), `?bindings=<url>` (the app's
 * bindings.json; none by default, see `bindingsAddress`) and `?fallback=0`
 * (no fallback to the last-good archive; see `fallbackEnabled`). Bindings
 * the page names but the shell cannot read stop the start: the app would
 * run without the backend the page asked for. The query string may only
 * name the page's own origin (see `queryAddress`).
 */
export async function start(options = {}) {
  const page = location.href;
  const params = new URLSearchParams(location.search);
  const canvas = options.canvas ?? document.getElementById('desen-canvas');
  const panel = new Panel(options.panel ?? document.getElementById('desen-diagnostics'));
  try {
    const bindingsUrl = bindingsAddress(options, params, page);
    const wasmUrl = options.wasm ?? queryAddress(params, 'wasm', page) ?? 'desen_shell_web.wasm';
    const packageUrl = options.package ?? queryAddress(params, 'package', page) ?? 'app.dsnpkg';
    const [instance, archive, bindings] = await Promise.all([
      instantiate(wasmUrl),
      fetchBytes(packageUrl).catch((error) => {
        panel.note(String(error));
        return null;
      }),
      bindingsUrl === null ? null : fetchBytes(bindingsUrl),
    ]);
    const shell = new WebShell({ engine: new Engine(instance), canvas, panel });
    shell.safeAreaProbe = document.getElementById('desen-safe-area');
    shell.createTextElements();
    await Promise.all([shell.readLayout(), shell.readPermissions()]);
    const fallback = fallbackEnabled(options, params);
    if (!(await loadPackage(shell, archive, { fallback, bindings }))) return null;
    shell.listen();
    shell.launch();
    canvas.focus({ preventScroll: true });
    return shell;
  } catch (error) {
    panel.note(`the shell could not start: ${error}`);
    return null;
  }
}

