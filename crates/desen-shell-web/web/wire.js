// The wire format between the page and the WebAssembly module, mirroring
// crates/desen-shell-web/src/wire byte for byte (see web/README.md).
//
// Values: u64 fields are BigInt (the encoder also accepts integral Numbers),
// u32 fields are Numbers, byte strings are Uint8Array, enums are the spec's
// kebab-case names, optional values are null.

export const WIRE_VERSION = 7;
export const MAX_NESTING = 256;

export const POINTER_PHASE = ['down', 'move', 'up', 'cancel', 'leave'];
export const POINTER_TYPE = ['mouse', 'pen', 'touch'];
export const POINTER_BUTTON = ['primary', 'secondary', 'middle', 'back', 'forward'];
export const WHEEL_UNIT = ['px', 'line', 'page'];
export const WHEEL_SOURCE = ['mouse', 'trackpad'];
export const GESTURE_PHASE = ['begin', 'change', 'end', 'cancel'];
export const GESTURE_KIND = ['pinch', 'rotate'];
export const SWIPE_DIRECTION = ['up', 'down', 'left', 'right'];
export const KEY_PHASE = ['down', 'up'];
export const CLIPBOARD_COMMAND = ['copy', 'cut', 'paste'];
export const DROP_PHASE = ['enter', 'over', 'leave', 'drop'];
export const CURSOR = [
  'auto', 'default', 'pointer', 'i-beam', 'vertical-i-beam', 'crosshair', 'move', 'grab', 'grabbing',
  'not-allowed', 'wait', 'progress', 'help', 'context-menu', 'copy', 'alias', 'zoom-in', 'zoom-out',
  'resize-horizontal', 'resize-vertical', 'resize-diagonal-down', 'resize-diagonal-up', 'resize-column',
  'resize-row', 'rotate', 'hidden', 'custom',
];
export const POINTER_KIND = ['coarse', 'fine', 'no-pointer'];
export const MODALITY = ['pointer', 'touch', 'keyboard'];
export const OS = ['macos', 'windows', 'linux', 'ios', 'android', 'other'];
export const SHELL = ['web', 'native'];
export const COLOR_SCHEME = ['light', 'dark'];
export const DIRECTION = ['ltr', 'rtl'];
export const CONTRAST = ['standard', 'more'];
export const PERMISSION = ['granted', 'denied', 'prompt', 'unsupported'];
export const CLIPBOARD_FORMAT = ['plain-text', 'files', 'payload'];
export const NETWORK_FAILURE = ['network', 'timeout'];
export const DATA_ERROR_KIND = ['denied', 'unsupported', 'network', 'conflict'];
export const DELETE_DIRECTION = ['backward', 'forward'];
export const DELETE_UNIT = ['grapheme', 'word', 'line'];
export const ASSIST_ACTION = [
  'activate', 'focus', 'increment', 'decrement', 'dismiss', 'scroll-forward', 'scroll-backward',
  'scroll-into-view',
];
export const SEVERITY = ['error', 'warning', 'info'];
export const LOAD_FAILURE = ['hash', 'archive', 'header', 'engine', 'check'];
export const EDIT_MENU_KIND = ['menu', 'callout'];
export const EDIT_COMMAND = ['cut', 'copy', 'paste', 'select-all'];
export const TEXT_INPUT_PHASE = ['open', 'update', 'close'];
export const TEXT_INPUT_TYPE = ['line', 'multiline'];
export const HTTP_METHOD = ['get', 'post', 'put', 'patch', 'delete'];
export const HTTP_STREAM = ['sse', 'ndjson', 'websocket'];

const MESSAGE = ['load', 'launch', 'input', 'environment', 'response', 'data', 'tick'];
const INPUT = [
  'pointer', 'wheel', 'gesture', 'key', 'text', 'clipboard', 'select-all', null, 'assist', 'back',
  'deep-link', 'history-back', 'swipe', 'drop', 'assist-cursor',
];
const TEXT_EVENT = ['insert', 'delete', 'compose', 'compose-end', 'compose-cancel', 'replace', 'select'];
const RESPONSE_PART = ['head', 'chunk', 'progress', 'end', 'error'];
const DATA_PART = ['update', 'end', 'error', 'cancelled'];
const OUTPUT = ['none', 'load', 'tick', 'rejected', 'media'];
const REQUEST = [
  'storage-write', 'storage-delete', 'clipboard-write', 'clipboard-read', 'open-url', 'cursor',
  'edit-menu', 'edit-menu-close', 'text-input', 'window', 'request-cancel', 'file-open', 'file-save',
  'http-cancel', 'image-fetch', 'http', 'directory-open', 'store', 'navigation',
  'credential-store', 'credential-clear', 'media-open', 'media-update', 'media-close', 'drag-offer', 'drag-prepare', 'drag-admission',
];
const DRAG_EFFECT = ['move', 'copy', 'link'];
const MEDIA_KIND = ['video', 'audio'];
const NAVIGATION_OPERATION = ['push', 'replace', 'back'];
const STORE_OPERATION = ['create', 'open', 'read', 'write', 'history', 'export'];
const HTTP_BODY = ['bytes', 'multipart'];
const PART_CONTENT = ['bytes', 'file'];

// The environment fields in wire order: [name, write, read].
const ENVIRONMENT_FIELDS = [
  ['viewport', (w, v) => writeViewport(w, v), (r) => readViewport(r)],
  ['density', (w, v) => w.f64(v), (r) => r.f64()],
  ['pointer', (w, v) => w.code(POINTER_KIND, v), (r) => r.code(POINTER_KIND)],
  ['touch', (w, v) => w.bool(v), (r) => r.bool()],
  ['hover', (w, v) => w.bool(v), (r) => r.bool()],
  ['keyboard', (w, v) => w.bool(v), (r) => r.bool()],
  ['modality', (w, v) => w.code(MODALITY, v), (r) => r.code(MODALITY)],
  ['os', (w, v) => w.code(OS, v), (r) => r.code(OS)],
  ['shell', (w, v) => w.code(SHELL, v), (r) => r.code(SHELL)],
  ['colorScheme', (w, v) => w.code(COLOR_SCHEME, v), (r) => r.code(COLOR_SCHEME)],
  ['locale', (w, v) => w.str(v), (r) => r.str()],
  ['direction', (w, v) => w.code(DIRECTION, v), (r) => r.code(DIRECTION)],
  ['timeZone', (w, v) => w.str(v), (r) => r.str()],
  ['reducedMotion', (w, v) => w.bool(v), (r) => r.bool()],
  ['reducedTransparency', (w, v) => w.bool(v), (r) => r.bool()],
  ['contrast', (w, v) => w.code(CONTRAST, v), (r) => r.code(CONTRAST)],
  ['textScale', (w, v) => w.f64(v), (r) => r.f64()],
  ['windowFocused', (w, v) => w.bool(v), (r) => r.bool()],
  ['fullscreen', (w, v) => w.bool(v), (r) => r.bool()],
  ['multiClick', (w, v) => w.option(v, w.f64), (r) => r.option(r.f64)],
  ['keyRepeat', (w, v) => w.option(v, (k) => { w.f64(k.delay); w.f64(k.interval); }),
    (r) => r.option(() => ({ delay: r.f64(), interval: r.f64() }))],
  ['caretBlink', (w, v) => w.option(v, w.f64), (r) => r.option(r.f64)],
  ['scrollLine', (w, v) => w.option(v, w.f64), (r) => r.option(r.f64)],
  ['suspended', (w, v) => w.bool(v), (r) => r.bool()],
  ['clipboardFormats', (w, v) => w.option(v, (f) => w.list(f, (x) => w.code(CLIPBOARD_FORMAT, x))),
    (r) => r.option(() => r.list(() => r.code(CLIPBOARD_FORMAT)))],
  ['permissions', (w, v) => writePermissions(w, v), (r) => readPermissions(r)],
];

export class WireError extends Error {}

const utf8Encoder = new TextEncoder();
const utf8Decoder = new TextDecoder('utf-8', { fatal: true });

export class Writer {
  constructor() {
    this.buf = new Uint8Array(256);
    this.view = new DataView(this.buf.buffer);
    this.len = 0;
    this.f64 = this.f64.bind(this);
    this.u8(WIRE_VERSION);
  }

  reserve(n) {
    if (this.len + n <= this.buf.length) return;
    let size = this.buf.length * 2;
    while (size < this.len + n) size *= 2;
    const next = new Uint8Array(size);
    next.set(this.buf.subarray(0, this.len));
    this.buf = next;
    this.view = new DataView(next.buffer);
  }

  finish() {
    return this.buf.slice(0, this.len);
  }

  u8(v) {
    this.reserve(1);
    this.buf[this.len++] = v;
  }

  bool(v) {
    this.u8(v ? 1 : 0);
  }

  u16(v) {
    this.reserve(2);
    this.view.setUint16(this.len, v, true);
    this.len += 2;
  }

  // An unsigned LEB128 varint; `v` is a Number or a BigInt below 2^64.
  varint(v) {
    let n = BigInt(v);
    if (n < 0n || n >= 1n << 64n) throw new WireError(`varint out of range: ${v}`);
    do {
      let byte = Number(n & 0x7fn);
      n >>= 7n;
      if (n !== 0n) byte |= 0x80;
      this.u8(byte);
    } while (n !== 0n);
  }

  f32(v) {
    this.reserve(4);
    this.view.setFloat32(this.len, v, true);
    this.len += 4;
  }

  f64(v) {
    this.reserve(8);
    this.view.setFloat64(this.len, v, true);
    this.len += 8;
  }

  raw(bytes) {
    this.reserve(bytes.length);
    this.buf.set(bytes, this.len);
    this.len += bytes.length;
  }

  raw32(bytes) {
    if (bytes.length !== 32) throw new WireError('expected 32 bytes');
    this.raw(bytes);
  }

  bytes(bytes) {
    this.varint(bytes.length);
    this.raw(bytes);
  }

  str(s) {
    this.bytes(utf8Encoder.encode(s));
  }

  code(table, name) {
    const index = table.indexOf(name);
    if (index < 0 || table[index] == null) throw new WireError(`unknown name ${JSON.stringify(name)}`);
    this.u8(index);
  }

  option(v, write) {
    if (v === null || v === undefined) {
      this.u8(0);
    } else {
      this.u8(1);
      write(v);
    }
  }

  list(items, write) {
    this.varint(items.length);
    for (const item of items) write(item);
  }
}

export class Reader {
  constructor(bytes) {
    this.bytes = bytes;
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    this.pos = 0;
    this.f64 = this.f64.bind(this);
    this.str = this.str.bind(this);
    this.bytesField = this.bytesField.bind(this);
    const version = this.u8();
    if (version !== WIRE_VERSION) throw new WireError(`unsupported wire version ${version}`);
  }

  remaining() {
    return this.bytes.length - this.pos;
  }

  need(n) {
    if (n > this.remaining()) throw new WireError('unexpected end of buffer');
  }

  finish() {
    if (this.remaining() !== 0) throw new WireError('trailing bytes after the value');
  }

  u8() {
    this.need(1);
    return this.bytes[this.pos++];
  }

  bool() {
    const v = this.u8();
    if (v > 1) throw new WireError(`invalid boolean byte ${v}`);
    return v === 1;
  }

  u16() {
    this.need(2);
    const v = this.view.getUint16(this.pos, true);
    this.pos += 2;
    return v;
  }

  varint() {
    let value = 0n;
    for (let index = 0n; index < 10n; index++) {
      const byte = this.u8();
      const payload = BigInt(byte & 0x7f);
      if (index === 9n && payload > 1n) throw new WireError('malformed varint');
      value |= payload << (7n * index);
      if ((byte & 0x80) === 0) {
        if (index > 0n && byte === 0) throw new WireError('non-minimal varint');
        return value;
      }
    }
    throw new WireError('malformed varint');
  }

  u32() {
    const v = this.varint();
    if (v > 0xffffffffn) throw new WireError('u32 out of range');
    return Number(v);
  }

  len() {
    const v = this.varint();
    if (v > BigInt(this.remaining())) throw new WireError('length exceeds the remaining bytes');
    return Number(v);
  }

  f32() {
    this.need(4);
    const v = this.view.getFloat32(this.pos, true);
    this.pos += 4;
    return v;
  }

  f64() {
    this.need(8);
    const v = this.view.getFloat64(this.pos, true);
    this.pos += 8;
    return v;
  }

  raw(n) {
    this.need(n);
    const out = this.bytes.slice(this.pos, this.pos + n);
    this.pos += n;
    return out;
  }

  raw32() {
    return this.raw(32);
  }

  bytesField() {
    return this.raw(this.len());
  }

  str() {
    try {
      return utf8Decoder.decode(this.bytesField());
    } catch (error) {
      if (error instanceof WireError) throw error;
      throw new WireError('invalid UTF-8 in a string');
    }
  }

  code(table) {
    const tag = this.u8();
    if (tag >= table.length || table[tag] == null) throw new WireError(`unknown tag ${tag}`);
    return table[tag];
  }

  option(read) {
    return this.bool() ? read() : null;
  }

  list(read) {
    const n = this.len();
    const items = [];
    for (let i = 0; i < n; i++) items.push(read());
    return items;
  }
}

// Shared pieces.

function writePoint(w, p) {
  w.f32(p.x);
  w.f32(p.y);
}

function readPoint(r) {
  return { x: r.f32(), y: r.f32() };
}

function writeRect(w, rect) {
  w.f32(rect.x);
  w.f32(rect.y);
  w.f32(rect.width);
  w.f32(rect.height);
}

function readRect(r) {
  return { x: r.f32(), y: r.f32(), width: r.f32(), height: r.f32() };
}

function writeRange(w, range) {
  w.varint(range.start);
  w.varint(range.end);
}

function readRange(r) {
  return { start: r.u32(), end: r.u32() };
}

const MODIFIER_BITS = [['shift', 1], ['alt', 2], ['ctrl', 4], ['cmd', 8]];

function writeModifiers(w, m) {
  let bits = 0;
  for (const [name, bit] of MODIFIER_BITS) if (m[name]) bits |= bit;
  w.u8(bits);
}

function readModifiers(r) {
  const bits = r.u8();
  if (bits & ~0x0f) throw new WireError(`unknown modifier bits ${bits}`);
  const m = {};
  for (const [name, bit] of MODIFIER_BITS) m[name] = (bits & bit) !== 0;
  return m;
}

function writeButtons(w, buttons) {
  let bits = 0;
  for (const b of buttons) {
    const index = POINTER_BUTTON.indexOf(b);
    if (index < 0) throw new WireError(`unknown button ${b}`);
    bits |= 1 << index;
  }
  w.u8(bits);
}

function readButtons(r) {
  const bits = r.u8();
  if (bits >> POINTER_BUTTON.length) throw new WireError(`unknown button bits ${bits}`);
  return POINTER_BUTTON.filter((_, i) => bits & (1 << i));
}

function writeFile(w, f) {
  w.varint(f.reference);
  w.str(f.name);
  w.str(f.mimeType);
  w.varint(f.size);
  w.option(f.bytes, (b) => w.bytes(b));
}

function readFile(r) {
  return {
    reference: r.varint(),
    name: r.str(),
    mimeType: r.str(),
    size: r.varint(),
    bytes: r.option(r.bytesField),
  };
}

function writeViewport(w, v) {
  w.f64(v.width);
  w.f64(v.height);
  w.f64(v.safeArea.top);
  w.f64(v.safeArea.right);
  w.f64(v.safeArea.bottom);
  w.f64(v.safeArea.left);
}

function readViewport(r) {
  return {
    width: r.f64(),
    height: r.f64(),
    safeArea: { top: r.f64(), right: r.f64(), bottom: r.f64(), left: r.f64() },
  };
}

function writePermissions(w, p) {
  w.code(PERMISSION, p.camera);
  w.code(PERMISSION, p.microphone);
  w.code(PERMISSION, p.notifications);
}

function writeHeader(w, h) {
  w.str(h.name);
  w.str(h.value);
}

function readHeader(r) {
  return { name: r.str(), value: r.str() };
}

function readPermissions(r) {
  return { camera: r.code(PERMISSION), microphone: r.code(PERMISSION), notifications: r.code(PERMISSION) };
}

// Messages: page → module.

/** Encodes `{ t, type, ... }`; see web/README.md for the shapes. */
export function encodeMessage(m) {
  const w = new Writer();
  w.f64(m.t);
  w.code(MESSAGE, m.type);
  switch (m.type) {
    case 'load':
      w.bytes(m.archive);
      w.option(m.hash, (h) => w.raw32(h));
      w.option(m.bindings, (b) => w.bytes(b));
      break;
    case 'launch':
      w.varint(m.seed);
      for (const [name, write] of ENVIRONMENT_FIELDS) write(w, m.environment[name]);
      w.list(m.storage, ([key, value]) => {
        w.raw32(key);
        w.bytes(value);
      });
      w.option(m.deepLink, (s) => w.str(s));
      w.list(m.cursors, (c) => w.code(CURSOR, c));
      break;
    case 'input':
      w.varint(m.id);
      writeInput(w, m.input);
      break;
    case 'environment': {
      let mask = 0;
      ENVIRONMENT_FIELDS.forEach(([name], bit) => {
        if (name in m.update) mask |= 1 << bit;
      });
      w.varint(mask >>> 0);
      for (const [name, write] of ENVIRONMENT_FIELDS) if (name in m.update) write(w, m.update[name]);
      break;
    }
    case 'response':
      w.varint(m.request);
      writeResponsePart(w, m.part);
      break;
    case 'data':
      w.varint(m.request);
      writeDataPart(w, m.part);
      break;
    case 'tick':
      break;
  }
  return w.finish();
}

export function decodeMessage(bytes) {
  const r = new Reader(bytes);
  const t = r.f64();
  const type = r.code(MESSAGE);
  let m;
  switch (type) {
    case 'load':
      m = { t, type, archive: r.bytesField(), hash: r.option(() => r.raw32()), bindings: r.option(r.bytesField) };
      break;
    case 'launch': {
      const seed = r.varint();
      const environment = {};
      for (const [name, , read] of ENVIRONMENT_FIELDS) environment[name] = read(r);
      m = {
        t,
        type,
        seed,
        environment,
        storage: r.list(() => [r.raw32(), r.bytesField()]),
        deepLink: r.option(r.str),
        cursors: r.list(() => r.code(CURSOR)),
      };
      break;
    }
    case 'input': {
      const id = r.varint();
      m = { t, type, id, input: readInput(r) };
      break;
    }
    case 'environment': {
      const mask = r.u32();
      if (mask >>> ENVIRONMENT_FIELDS.length) throw new WireError(`unknown environment bits ${mask}`);
      const update = {};
      ENVIRONMENT_FIELDS.forEach(([name, , read], bit) => {
        if (mask & (1 << bit)) update[name] = read(r);
      });
      m = { t, type, update };
      break;
    }
    case 'response': {
      const request = r.varint();
      m = { t, type, request, part: readResponsePart(r) };
      break;
    }
    case 'data': {
      const request = r.varint();
      m = { t, type, request, part: readDataPart(r) };
      break;
    }
    case 'tick':
      m = { t, type };
      break;
  }
  r.finish();
  return m;
}

function writeInput(w, input) {
  if (TEXT_EVENT.includes(input.type)) {
    w.code(INPUT, 'text');
    writeTextEvent(w, input);
    return;
  }
  w.code(INPUT, input.type);
  switch (input.type) {
    case 'pointer':
      w.code(POINTER_PHASE, input.phase);
      w.varint(input.pointer);
      w.code(POINTER_TYPE, input.pointerType);
      w.option(input.button, (b) => w.code(POINTER_BUTTON, b));
      writeButtons(w, input.buttons);
      writePoint(w, input.position);
      w.f32(input.pressure);
      writeModifiers(w, input.modifiers);
      break;
    case 'wheel':
      writePoint(w, input.position);
      writePoint(w, input.delta);
      w.code(WHEEL_UNIT, input.unit);
      writeModifiers(w, input.modifiers);
      w.code(WHEEL_SOURCE, input.source);
      w.option(input.phase, (p) => w.code(GESTURE_PHASE, p));
      w.bool(input.momentum);
      break;
    case 'swipe':
      writePoint(w, input.position);
      w.code(SWIPE_DIRECTION, input.direction);
      break;
    case 'gesture':
      w.code(GESTURE_KIND, input.kind);
      w.code(GESTURE_PHASE, input.phase);
      w.f32(input.scale);
      w.f32(input.angle);
      writePoint(w, input.position);
      break;
    case 'key':
      w.code(KEY_PHASE, input.phase);
      w.str(input.key);
      w.str(input.physical);
      w.option(input.text, (s) => w.str(s));
      w.bool(input.repeat);
      writeModifiers(w, input.modifiers);
      w.option(input.clipboard ?? null, (c) => {
        w.option(c.text, (s) => w.str(s));
        w.list(c.files, (f) => writeFile(w, f));
      });
      break;
    case 'clipboard':
      w.code(CLIPBOARD_COMMAND, input.command);
      w.option(input.text, (s) => w.str(s));
      w.list(input.files, (f) => writeFile(w, f));
      break;
    case 'drop':
      w.code(DROP_PHASE, input.phase);
      writePoint(w, input.position);
      w.list(input.offered, (format) => w.code(CLIPBOARD_FORMAT, format));
      writeModifiers(w, input.modifiers);
      w.list(input.files, (f) => writeFile(w, f));
      w.option(input.text, (s) => w.str(s));
      break;
    case 'assist-cursor':
      w.option(input.node ?? null, (id) => w.str(id));
      break;
    case 'assist':
      w.str(input.node);
      if (typeof input.action === 'string') {
        w.code(ASSIST_ACTION, input.action);
      } else {
        w.u8(ASSIST_ACTION.length);
        w.str(input.action.invoke);
      }
      break;
    case 'deep-link':
    case 'history-back':
      w.str(input.url);
      break;
    case 'select-all':
      w.option(input.token ?? null, (token) => w.varint(token));
      break;
    case 'back':
      break;
  }
}

function readInput(r) {
  const type = r.code(INPUT);
  switch (type) {
    case 'pointer':
      return {
        type,
        phase: r.code(POINTER_PHASE),
        pointer: r.varint(),
        pointerType: r.code(POINTER_TYPE),
        button: r.option(() => r.code(POINTER_BUTTON)),
        buttons: readButtons(r),
        position: readPoint(r),
        pressure: r.f32(),
        modifiers: readModifiers(r),
      };
    case 'wheel':
      return {
        type,
        position: readPoint(r),
        delta: readPoint(r),
        unit: r.code(WHEEL_UNIT),
        modifiers: readModifiers(r),
        source: r.code(WHEEL_SOURCE),
        phase: r.option(() => r.code(GESTURE_PHASE)),
        momentum: r.bool(),
      };
    case 'swipe':
      return { type, position: readPoint(r), direction: r.code(SWIPE_DIRECTION) };
    case 'gesture':
      return {
        type,
        kind: r.code(GESTURE_KIND),
        phase: r.code(GESTURE_PHASE),
        scale: r.f32(),
        angle: r.f32(),
        position: readPoint(r),
      };
    case 'key':
      return {
        type,
        phase: r.code(KEY_PHASE),
        key: r.str(),
        physical: r.str(),
        text: r.option(r.str),
        repeat: r.bool(),
        modifiers: readModifiers(r),
        clipboard: r.option(() => ({ text: r.option(r.str), files: r.list(() => readFile(r)) })),
      };
    case 'text':
      return readTextEvent(r);
    case 'clipboard':
      return {
        type,
        command: r.code(CLIPBOARD_COMMAND),
        text: r.option(r.str),
        files: r.list(() => readFile(r)),
      };
    case 'drop':
      return {
        type,
        phase: r.code(DROP_PHASE),
        position: readPoint(r),
        offered: r.list(() => r.code(CLIPBOARD_FORMAT)),
        modifiers: readModifiers(r),
        files: r.list(() => readFile(r)),
        text: r.option(r.str),
      };
    case 'assist-cursor': return { type, node: r.option(r.str) };
    case 'assist': {
      const node = r.str();
      const tag = r.u8();
      if (tag < ASSIST_ACTION.length) return { type, node, action: ASSIST_ACTION[tag] };
      if (tag === ASSIST_ACTION.length) return { type, node, action: { invoke: r.str() } };
      throw new WireError(`unknown assist action ${tag}`);
    }
    case 'deep-link':
    case 'history-back':
      return { type, url: r.str() };
    case 'select-all':
      return { type, token: r.option(() => r.varint()) };
    default:
      return { type };
  }
}

function writeTextEvent(w, e) {
  w.code(TEXT_EVENT, e.type);
  switch (e.type) {
    case 'insert':
    case 'compose-end':
      w.str(e.text);
      break;
    case 'delete':
      w.code(DELETE_DIRECTION, e.direction);
      w.code(DELETE_UNIT, e.unit);
      break;
    case 'compose':
      w.str(e.text);
      w.varint(e.cursor);
      break;
    case 'replace':
      writeRange(w, e.range);
      w.str(e.text);
      break;
    case 'select':
      writeRange(w, e.range);
      break;
    case 'compose-cancel':
      break;
  }
}

function readTextEvent(r) {
  const type = r.code(TEXT_EVENT);
  switch (type) {
    case 'insert':
    case 'compose-end':
      return { type, text: r.str() };
    case 'delete':
      return { type, direction: r.code(DELETE_DIRECTION), unit: r.code(DELETE_UNIT) };
    case 'compose':
      return { type, text: r.str(), cursor: r.u32() };
    case 'replace':
      return { type, range: readRange(r), text: r.str() };
    case 'select':
      return { type, range: readRange(r) };
    default:
      return { type };
  }
}

function writeResponsePart(w, part) {
  w.code(RESPONSE_PART, part.type);
  switch (part.type) {
    case 'head':
      w.u16(part.status);
      w.list(part.headers, (h) => writeHeader(w, h));
      break;
    case 'chunk':
      w.bytes(part.bytes);
      break;
    case 'progress':
      w.f64(part.value);
      break;
    case 'error':
      w.code(NETWORK_FAILURE, part.reason);
      break;
    case 'end':
      break;
  }
}

function readResponsePart(r) {
  const type = r.code(RESPONSE_PART);
  switch (type) {
    case 'head':
      return { type, status: r.u16(), headers: r.list(() => readHeader(r)) };
    case 'chunk':
      return { type, bytes: r.bytesField() };
    case 'progress':
      return { type, value: r.f64() };
    case 'error':
      return { type, reason: r.code(NETWORK_FAILURE) };
    default:
      return { type };
  }
}

function writeDataPart(w, part) {
  w.code(DATA_PART, part.type);
  switch (part.type) {
    case 'update':
    case 'end':
      writeValue(w, part.value);
      break;
    case 'error':
      w.code(DATA_ERROR_KIND, part.kind);
      w.str(part.message);
      break;
    case 'cancelled':
      break;
  }
}

function readDataPart(r) {
  const type = r.code(DATA_PART);
  switch (type) {
    case 'update':
    case 'end':
      return { type, value: readValue(r, 0) };
    case 'error':
      return { type, kind: r.code(DATA_ERROR_KIND), message: r.str() };
    default:
      return { type };
  }
}

// Reply values: null, boolean, number, string, Array (list),
// { record: [[name, value], ...] } and { file: File }.
function writeValue(w, v) {
  if (v === null || v === undefined) {
    w.u8(0);
  } else if (typeof v === 'boolean') {
    w.u8(1);
    w.bool(v);
  } else if (typeof v === 'number') {
    w.u8(2);
    w.f64(v);
  } else if (typeof v === 'string') {
    w.u8(3);
    w.str(v);
  } else if (Array.isArray(v)) {
    w.u8(4);
    w.list(v, (item) => writeValue(w, item));
  } else if (v.record) {
    w.u8(5);
    w.list(v.record, ([name, value]) => {
      w.str(name);
      writeValue(w, value);
    });
  } else if (v.file) {
    w.u8(6);
    writeFile(w, v.file);
  } else {
    throw new WireError('unsupported reply value');
  }
}

function readValue(r, depth) {
  if (depth >= MAX_NESTING) throw new WireError('value nesting too deep');
  const tag = r.u8();
  switch (tag) {
    case 0:
      return null;
    case 1:
      return r.bool();
    case 2:
      return r.f64();
    case 3:
      return r.str();
    case 4:
      return r.list(() => readValue(r, depth + 1));
    case 5:
      return { record: r.list(() => [r.str(), readValue(r, depth + 1)]) };
    case 6:
      return { file: readFile(r) };
    default:
      throw new WireError(`unknown reply value tag ${tag}`);
  }
}

// Outputs: module → page.

const SESSION_FLAGS = [['secure', 1], ['readonly', 2], ['editable', 4], ['reset', 8]];

export function decodeOutput(bytes) {
  const r = new Reader(bytes);
  const type = r.code(OUTPUT);
  let out;
  switch (type) {
    case 'none':
      out = { type };
      break;
    case 'load':
      out = {
        type,
        hash: r.raw32(),
        ok: r.bool(),
        reason: r.option(() => r.code(LOAD_FAILURE)),
        diagnostics: r.list(() => readDiagnostic(r)),
      };
      break;
    case 'tick':
      out = {
        type,
        frame: r.option(() => ({
          width: r.u32(),
          height: r.u32(),
          damage: r.list(() => ({ x: r.u32(), y: r.u32(), width: r.u32(), height: r.u32() })),
        })),
        requests: r.list(() => readRequest(r)),
        inputs: r.list(() => ({ id: r.varint(), consumed: r.bool(), textInput: r.bool(), nativeDragReady: r.bool() })),
        schedule: { due: r.option(r.f64), vsync: r.bool() },
        diagnostics: r.list(() => readDiagnostic(r)),
      };
      const semantics = r.option(() => readSemantics(r));
      if (semantics !== null) out.semantics = semantics;
      break;
    case 'media':
      out = { type, frame: r.option(() => ({ width: r.u32(), height: r.u32(),
        damage: r.list(() => ({ x: r.u32(), y: r.u32(), width: r.u32(), height: r.u32() })) })) };
      break;
    case 'media':
      out = { type, frame: r.option(() => ({ width: r.u32(), height: r.u32(),
        damage: r.list(() => ({ x: r.u32(), y: r.u32(), width: r.u32(), height: r.u32() })) })) };
      break;
    case 'rejected':
      out = { type, reason: r.str() };
      break;
  }
  r.finish();
  return out;
}

/** The inverse of decodeOutput; the page never needs it, the tests do. */
export function encodeOutput(out) {
  const w = new Writer();
  w.code(OUTPUT, out.type);
  switch (out.type) {
    case 'load':
      w.raw32(out.hash);
      w.bool(out.ok);
      w.option(out.reason, (x) => w.code(LOAD_FAILURE, x));
      w.list(out.diagnostics, (d) => writeDiagnostic(w, d));
      break;
    case 'tick':
      w.option(out.frame, (f) => {
        w.varint(f.width);
        w.varint(f.height);
        w.list(f.damage, (d) => {
          w.varint(d.x);
          w.varint(d.y);
          w.varint(d.width);
          w.varint(d.height);
        });
      });
      w.list(out.requests, (q) => writeRequest(w, q));
      w.list(out.inputs, (i) => {
        w.varint(i.id);
        w.bool(i.consumed);
        w.bool(i.textInput);
        w.bool(i.nativeDragReady ?? false);
      });
      w.option(out.schedule.due, w.f64);
      w.bool(out.schedule.vsync);
      w.list(out.diagnostics, (d) => writeDiagnostic(w, d));
      w.option(out.semantics, (diff) => writeSemantics(w, diff));
      break;
    case 'media':
      w.option(out.frame, (f) => {
        w.varint(f.width); w.varint(f.height);
        w.list(f.damage, (r) => { w.varint(r.x); w.varint(r.y); w.varint(r.width); w.varint(r.height); });
      });
      break;
    case 'media':
      w.option(out.frame, (f) => {
        w.varint(f.width); w.varint(f.height);
        w.list(f.damage, (r) => { w.varint(r.x); w.varint(r.y); w.varint(r.width); w.varint(r.height); });
      });
      break;
    case 'rejected':
      w.str(out.reason);
      break;
    case 'none':
      break;
  }
  return w.finish();
}

function readDiagnostic(r) {
  return { code: r.str(), severity: r.code(SEVERITY), message: r.str(), subject: r.option(r.str) };
}

function writeDiagnostic(w, d) {
  w.str(d.code);
  w.code(SEVERITY, d.severity);
  w.str(d.message);
  w.option(d.subject, (s) => w.str(s));
}

function readSession(r) {
  const s = {
    phase: r.code(TEXT_INPUT_PHASE),
    caret: readRect(r),
    value: r.str(),
    selection: readRange(r),
    preedit: r.option(() => readRange(r)),
    inputType: r.code(TEXT_INPUT_TYPE),
    keyboardType: r.str(),
    autocomplete: r.option(r.str),
  };
  const flags = r.u8();
  if (flags & ~0x0f) throw new WireError(`unknown text input flags ${flags}`);
  for (const [name, bit] of SESSION_FLAGS) s[name] = (flags & bit) !== 0;
  const target = r.option(r.str);
  if (target !== null) s.target = target;
  return s;
}

function writeSession(w, s) {
  w.code(TEXT_INPUT_PHASE, s.phase);
  writeRect(w, s.caret);
  w.str(s.value);
  writeRange(w, s.selection);
  w.option(s.preedit, (p) => writeRange(w, p));
  w.code(TEXT_INPUT_TYPE, s.inputType);
  w.str(s.keyboardType);
  w.option(s.autocomplete, (a) => w.str(a));
  let flags = 0;
  for (const [name, bit] of SESSION_FLAGS) if (s[name]) flags |= bit;
  w.u8(flags);
  w.option(s.target ?? null, (id) => w.str(id));
}

function readRequest(r) {
  const type = r.code(REQUEST);
  switch (type) {
    case 'drag-admission': return { type, id: r.varint(), started: r.bool() };
    case 'drag-offer':
    case 'drag-prepare': {
      const q={type,id:r.varint(),input:r.varint(),pointer:r.varint(),effect:r.code(DRAG_EFFECT),
        text:r.option(r.str),files:r.list(()=>({name:r.str(),mimeType:r.str(),size:r.varint(),source:readDragSource(r)})),
        imageRequired:r.bool(),image:r.option(()=>{const width=r.u32(),height=r.u32(),hotspot=readPoint(r),pixels=r.bytesField();
          if(pixels.length!==width*height*4)throw new WireError('drag image pixels do not match size');
          return {width,height,hotspot,pixels};})};
      if (type === 'drag-prepare') {
        q.sourceEpoch = r.varint(); q.press = readPoint(r); q.slop = r.f32();
        q.toLocal = Array.from({ length: 9 }, () => r.f32());
        const mode = r.u8();
        if (mode > 2) throw new WireError('invalid drag preparation mode');
        if (mode !== 0) q.mode = ['press', 'data', 'query'][mode];
      }
      return q;
    }
    case 'media-open':
      return { type, id: r.varint(), kind: r.code(MEDIA_KIND), source: readMediaSource(r), settings: readMediaSettings(r) };
    case 'media-update':
      return { type, id: r.varint(), settings: readMediaSettings(r) };
    case 'media-close':
      return { type, id: r.varint() };
    case 'credential-store':
      return { type, slot: r.str(), value: r.str(), persist: r.bool() };
    case 'credential-clear':
      return { type, slots: r.list(r.str) };
    case 'storage-write':
      return { type, key: r.raw32(), value: r.bytesField() };
    case 'storage-delete':
      return { type, key: r.raw32() };
    case 'clipboard-write':
      return { type, text: r.str() };
    case 'clipboard-read':
    case 'request-cancel':
    case 'http-cancel':
    case 'directory-open':
      return { type, id: r.varint() };
    case 'store':
      return {
        type,
        id: r.varint(),
        operation: r.code(STORE_OPERATION),
        store: r.option(r.str),
        prefix: r.option(r.str),
        revision: r.option(r.str),
        label: r.option(r.str),
        files: r.list(() => ({ path: r.str(), bytes: r.bytesField() })),
      };
    case 'open-url':
      return { type, url: r.str() };
    case 'navigation':
      return {
        type, operation: r.code(NAVIGATION_OPERATION), url: r.option(r.str),
        input: r.option(() => r.varint()),
      };
    case 'cursor': {
      const kind = r.code(CURSOR);
      const image = r.option(() => {
        const width = r.u32();
        const height = r.u32();
        const hotspot = readPoint(r);
        const pixels = r.bytesField();
        if (pixels.length !== width * height * 4) throw new WireError('cursor pixels do not match the size');
        return { width, height, hotspot, pixels };
      });
      return { type, kind, image };
    }
    case 'edit-menu':
      return {
        type,
        kind: r.code(EDIT_MENU_KIND),
        position: readPoint(r),
        anchor: readRect(r),
        commands: r.list(() => r.code(EDIT_COMMAND)),
        token: r.varint(),
      };
    case 'text-input':
      return { type, ...readSession(r) };
    case 'window':
      return { type, id: r.varint(), title: r.option(r.str), fullscreen: r.option(() => r.bool()) };
    case 'file-open':
      return { type, id: r.varint(), multiple: r.bool(), accept: r.list(r.str) };
    case 'file-save':
      return { type, id: r.varint(), name: r.str(), content: r.option(r.bytesField), url: r.option(r.str) };
    case 'image-fetch':
      return { type, id: r.varint(), url: r.str() };
    case 'http':
      return { type, ...readHttp(r) };
    default:
      return { type };
  }
}

// An http request (spec 09 §5.4): `body` is null, { type: 'bytes', bytes }
// or { type: 'multipart', parts }; a part's `content` is { type: 'bytes',
// bytes } or { type: 'file', file }; `stream` is null or an HTTP_STREAM name.
function readHttp(r) {
  return {
    id: r.varint(),
    method: r.code(HTTP_METHOD),
    url: r.str(),
    headers: r.list(() => readHeader(r)),
    body: r.option(() => {
      const type = r.code(HTTP_BODY);
      return type === 'bytes' ? { type, bytes: r.bytesField() } : { type, parts: r.list(() => readPart(r)) };
    }),
    credentials: r.list(() => ({ slot: r.str(), header: r.str(), format: r.str() })),
    cookies: r.bool(),
    stream: r.option(() => r.code(HTTP_STREAM)),
    timeout: r.u32(),
  };
}

function writeHttp(w, q) {
  w.varint(q.id);
  w.code(HTTP_METHOD, q.method);
  w.str(q.url);
  w.list(q.headers, (h) => writeHeader(w, h));
  w.option(q.body, (body) => {
    w.code(HTTP_BODY, body.type);
    if (body.type === 'bytes') {
      w.bytes(body.bytes);
    } else {
      w.list(body.parts, (part) => writePart(w, part));
    }
  });
  w.list(q.credentials, (c) => {
    w.str(c.slot);
    w.str(c.header);
    w.str(c.format);
  });
  w.bool(q.cookies);
  w.option(q.stream, (s) => w.code(HTTP_STREAM, s));
  w.varint(q.timeout);
}

function readPart(r) {
  const name = r.str();
  const filename = r.option(r.str);
  const mimeType = r.str();
  const type = r.code(PART_CONTENT);
  const content = type === 'bytes' ? { type, bytes: r.bytesField() } : { type, file: readFile(r) };
  return { name, filename, mimeType, content };
}

function writePart(w, part) {
  w.str(part.name);
  w.option(part.filename, (s) => w.str(s));
  w.str(part.mimeType);
  w.code(PART_CONTENT, part.content.type);
  if (part.content.type === 'bytes') {
    w.bytes(part.content.bytes);
  } else {
    writeFile(w, part.content.file);
  }
}

function readDragSource(r) {
  const type=r.code(PART_CONTENT);
  return type==='bytes'?{type,bytes:r.bytesField()}:{type,file:readFile(r)};
}

function writeRequest(w, q) {
  w.code(REQUEST, q.type);
  switch (q.type) {
    case 'drag-admission': w.varint(q.id); w.bool(q.started); break;
    case 'drag-offer':
    case 'drag-prepare':
      w.varint(q.id);w.varint(q.input);w.varint(q.pointer);w.code(DRAG_EFFECT,q.effect);
      w.option(q.text,t=>w.str(t));
      w.list(q.files,f=>{w.str(f.name);w.str(f.mimeType);w.varint(f.size);w.code(PART_CONTENT,f.source.type);
        if(f.source.type==='bytes')w.bytes(f.source.bytes);else writeFile(w,f.source.file);});
      w.bool(q.imageRequired);w.option(q.image,i=>{w.varint(i.width);w.varint(i.height);writePoint(w,i.hotspot);w.bytes(i.pixels);});
      if (q.type === 'drag-prepare') {
        w.varint(q.sourceEpoch); writePoint(w,q.press); w.f32(q.slop);
        if (!Array.isArray(q.toLocal) || q.toLocal.length !== 9) throw new WireError('drag preparation basis must have nine entries');
        for (const value of q.toLocal) w.f32(value);
        const mode = q.mode === undefined ? 0 : ['press', 'data', 'query'].indexOf(q.mode);
        if (mode < 0) throw new WireError('invalid drag preparation mode');
        w.u8(mode);
      }
      break;
    case 'media-open':
      w.varint(q.id); w.code(MEDIA_KIND, q.kind); writeMediaSource(w, q.source); writeMediaSettings(w, q.settings); break;
    case 'media-update':
      w.varint(q.id); writeMediaSettings(w, q.settings); break;
    case 'media-close':
      w.varint(q.id); break;
    case 'credential-store':
      w.str(q.slot); w.str(q.value); w.bool(q.persist); break;
    case 'credential-clear':
      w.list(q.slots, (slot) => w.str(slot)); break;
    case 'storage-write':
      w.raw32(q.key);
      w.bytes(q.value);
      break;
    case 'storage-delete':
      w.raw32(q.key);
      break;
    case 'clipboard-write':
      w.str(q.text);
      break;
    case 'clipboard-read':
    case 'request-cancel':
    case 'http-cancel':
    case 'directory-open':
      w.varint(q.id);
      break;
    case 'store':
      w.varint(q.id);
      w.code(STORE_OPERATION, q.operation);
      for (const value of [q.store, q.prefix, q.revision, q.label]) w.option(value, (s) => w.str(s));
      w.list(q.files, (file) => { w.str(file.path); w.bytes(file.bytes); });
      break;
    case 'open-url':
      w.str(q.url);
      break;
    case 'navigation':
      w.code(NAVIGATION_OPERATION, q.operation);
      w.option(q.url, (url) => w.str(url));
      w.option(q.input, (input) => w.varint(input));
      break;
    case 'cursor':
      w.code(CURSOR, q.kind);
      w.option(q.image, (i) => {
        w.varint(i.width);
        w.varint(i.height);
        writePoint(w, i.hotspot);
        w.bytes(i.pixels);
      });
      break;
    case 'edit-menu':
      w.code(EDIT_MENU_KIND, q.kind);
      writePoint(w, q.position);
      writeRect(w, q.anchor);
      w.list(q.commands, (c) => w.code(EDIT_COMMAND, c));
      w.varint(q.token);
      break;
    case 'text-input':
      writeSession(w, q);
      break;
    case 'window':
      w.varint(q.id);
      w.option(q.title, (s) => w.str(s));
      w.option(q.fullscreen, (b) => w.bool(b));
      break;
    case 'file-open':
      w.varint(q.id);
      w.bool(q.multiple);
      w.list(q.accept, (a) => w.str(a));
      break;
    case 'file-save':
      w.varint(q.id);
      w.str(q.name);
      w.option(q.content, (c) => w.bytes(c));
      w.option(q.url, (u) => w.str(u));
      break;
    case 'image-fetch':
      w.varint(q.id);
      w.str(q.url);
      break;
    case 'http':
      writeHttp(w, q);
      break;
    case 'edit-menu-close':
      break;
  }
}

function readMediaSettings(r) {
  return { playing: r.bool(), time: r.option(r.f64), loop: r.bool(), muted: r.bool(), volume: r.f64(), rate: r.f64() };
}
function writeMediaSettings(w, settings) {
  w.bool(settings.playing); w.option(settings.time, (time) => w.f64(time)); w.bool(settings.loop); w.bool(settings.muted); w.f64(settings.volume); w.f64(settings.rate);
}
function readMediaSource(r) {
  const tag = r.u8();
  if (tag === 0) return { kind: 'file', file: readFile(r) };
  if (tag === 1) return { kind: 'url', url: r.str() };
  if (tag === 2) return { kind: 'content', name: r.str(), mimeType: r.str(), bytes: r.bytesField() };
  throw new Error(`unknown media source tag ${tag}`);
}
function writeMediaSource(w, source) {
  if (source.kind === 'file') { w.u8(0); writeFile(w, source.file); }
  else if (source.kind === 'url') { w.u8(1); w.str(source.url); }
  else if (source.kind === 'content') { w.u8(2); w.str(source.name); w.str(source.mimeType); w.bytes(source.bytes); }
  else throw new Error(`unknown media source ${source.kind}`);
}


const SEMANTICS_POLITENESS = ['off', 'polite', 'assertive'];
function readSemantics(r) {
  return { add: r.list(() => readSemanticsNode(r)), update: r.list(() => readSemanticsNode(r)),
    remove: r.list(r.str), focus: r.option(r.str),
    announcements: r.list(() => ({ text: r.str(), politeness: r.code(SEMANTICS_POLITENESS) })) };
}
function writeSemantics(w, diff) {
  w.list(diff.add, (node) => writeSemanticsNode(w, node));
  w.list(diff.update, (node) => writeSemanticsNode(w, node));
  w.list(diff.remove, (id) => w.str(id)); w.option(diff.focus, (id) => w.str(id));
  w.list(diff.announcements, (notice) => { w.str(notice.text); w.code(SEMANTICS_POLITENESS, notice.politeness); });
}
function readSemanticsNode(r) {
  const node = { id: r.str(), parent: r.option(r.str), index: r.u32(), role: r.str(), name: r.str(),
    description: r.str(), value: r.option(r.str), states: r.list(() => [r.str(), r.str()]),
    relations: r.list(() => [r.str(), r.list(r.str)]), actions: r.list(r.str), bounds: readRect(r),
    live: r.option(() => ({ politeness: r.code(SEMANTICS_POLITENESS), atomic: r.bool(), busy: r.bool() })),
    protected: r.bool(), customActions: r.list(() => ({ name: r.str(), label: r.str() })),
    nameFromRelation: r.bool(), descriptionFromRelation: r.bool() };
  if (node.protected) node.value = null;
  return node;
}
function writeSemanticsNode(w, node) {
  w.str(node.id); w.option(node.parent, (id) => w.str(id)); w.varint(node.index);
  w.str(node.role); w.str(node.name); w.str(node.description);
  w.option(node.protected ? null : node.value, (value) => w.str(value));
  w.list(node.states, ([key, value]) => { w.str(key); w.str(value); });
  w.list(node.relations, ([key, ids]) => { w.str(key); w.list(ids, (id) => w.str(id)); });
  w.list(node.actions, (action) => w.str(action)); writeRect(w, node.bounds);
  w.option(node.live, (live) => { w.code(SEMANTICS_POLITENESS, live.politeness); w.bool(live.atomic); w.bool(live.busy); });
  w.bool(node.protected);
  w.list(node.customActions ?? [], (action) => { w.str(action.name); w.str(action.label); });
  w.bool(node.nameFromRelation ?? false); w.bool(node.descriptionFromRelation ?? false);
}
