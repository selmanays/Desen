// Checks web/wire.js against the byte fixtures the Rust tests write
// (crates/desen-shell-web/src/wire/samples.rs has the same values).
// Run: node crates/desen-shell-web/web/tests/wire.test.mjs

import { readFileSync } from 'node:fs';
import { deepStrictEqual, strictEqual, throws, doesNotThrow } from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

import {
  WIRE_VERSION, WireError, decodeMessage, decodeOutput, encodeMessage, encodeOutput,
} from '../wire.js';

const fixtures = JSON.parse(readFileSync(fileURLToPath(new URL('./fixtures.json', import.meta.url)), 'utf8'));

const hexToBytes = (hex) => Uint8Array.from(hex.match(/../g) ?? [], (h) => parseInt(h, 16));
const bytesToHex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
const filled = (n, v) => new Uint8Array(n).fill(v);
const ascii = (s) => new TextEncoder().encode(s);
const mods = (shift, alt, ctrl, cmd) => ({ shift, alt, ctrl, cmd });
const NO_MODS = mods(false, false, false, false);
const P = { x: 10.5, y: 20.25 };
const FILE = { reference: 9n, name: 'a.png', mimeType: 'image/png', size: 3n, bytes: Uint8Array.of(1, 2, 3) };

const directoryOutput = {
  type: 'tick', frame: null, requests: [{ type: 'directory-open', id: 300n }], inputs: [],
  schedule: { due: null, vsync: false }, diagnostics: [],
};
strictEqual(encodeOutput(directoryOutput)[4], 16);
deepStrictEqual(decodeOutput(encodeOutput(directoryOutput)), directoryOutput);

for (const operation of ['create', 'open', 'read', 'write', 'history', 'export']) {
  const output = {
    ...directoryOutput,
    requests: [{ type: 'store', id: 300n, operation, store: 'capability', prefix: 'document.desen',
      revision: 'head', label: 'Save point', files: [{ path: 'assets/font.bin', bytes: Uint8Array.of(0, 255, 1) }] }],
  };
  strictEqual(encodeOutput(output)[4], 17);
  deepStrictEqual(decodeOutput(encodeOutput(output)), output);
}
const conflictMessage = { t: 1, type: 'data', request: 1n, part: { type: 'error', kind: 'conflict', message: 'The head changed.' } };
deepStrictEqual(decodeMessage(encodeMessage(conflictMessage)), conflictMessage);

const ENVIRONMENT = {
  viewport: { width: 1280, height: 800, safeArea: { top: 1, right: 2, bottom: 3, left: 4 } },
  density: 2,
  pointer: 'fine',
  touch: false,
  hover: true,
  keyboard: true,
  modality: 'pointer',
  os: 'macos',
  shell: 'web',
  colorScheme: 'dark',
  locale: 'tr-TR',
  direction: 'ltr',
  timeZone: 'Europe/Istanbul',
  reducedMotion: true,
  reducedTransparency: false,
  contrast: 'more',
  textScale: 1.25,
  windowFocused: true,
  fullscreen: false,
  multiClick: null,
  keyRepeat: { delay: 500, interval: 33 },
  caretBlink: 530,
  scrollLine: null,
  suspended: false,
  clipboardFormats: ['plain-text', 'files'],
  permissions: { camera: 'prompt', microphone: 'denied', notifications: 'unsupported' },
};

const input = (id, value) => ({ t: 2000, type: 'input', id: BigInt(id), input: value });
const text = (value) => input(20, value);
const response = (part) => ({ t: 4000, type: 'response', request: 5n, part });
const data = (part) => ({ t: 5000, type: 'data', request: 6n, part });

const MESSAGES = {
  'load-minimal': { t: 1000.5, type: 'load', archive: ascii('DSNPKG1\n'), hash: null, bindings: null },
  'load-full': { t: 1000.5, type: 'load', archive: Uint8Array.of(0, 255), hash: filled(32, 7), bindings: ascii('{}') },
  launch: {
    t: 1001,
    type: 'launch',
    seed: 0x0123456789abcdefn,
    environment: ENVIRONMENT,
    storage: [[filled(32, 1), ascii('blob')], [filled(32, 2), new Uint8Array(0)]],
    deepLink: null,
    cursors: ['default', 'pointer', 'i-beam', 'hidden'],
  },
  'pointer-down': input(1, {
    type: 'pointer', phase: 'down', pointer: 1n, pointerType: 'mouse', button: 'primary', buttons: ['primary'],
    position: P, pressure: 0.5, modifiers: mods(true, false, false, true),
  }),
  'pointer-move-chorded': input(2, {
    type: 'pointer', phase: 'move', pointer: 300n, pointerType: 'pen', button: null,
    buttons: ['primary', 'secondary', 'forward'], position: { x: -4, y: 1e6 }, pressure: 0.25, modifiers: NO_MODS,
  }),
  'wheel-trackpad': input(3, {
    type: 'wheel', position: P, delta: { x: 0, y: -120 }, unit: 'px', modifiers: mods(false, false, true, false),
    source: 'trackpad', phase: null, momentum: false,
  }),
  'wheel-line': input(4, {
    type: 'wheel', position: P, delta: { x: 1, y: 3 }, unit: 'line', modifiers: NO_MODS, source: 'mouse',
    phase: 'begin', momentum: true,
  }),
  swipe: input(16, { type: 'swipe', position: P, direction: 'left' }),
  gesture: input(5, { type: 'gesture', kind: 'rotate', phase: 'change', scale: 1.5, angle: -0.75, position: P }),
  'key-down': input(6, {
    type: 'key', phase: 'down', key: 'a', physical: 'a', text: 'A', repeat: false, modifiers: mods(true, false, false, false),
    clipboard: null,
  }),
  'key-paste': input(8, {
    type: 'key', phase: 'down', key: 'v', physical: 'v', text: null, repeat: false, modifiers: mods(false, false, false, true),
    clipboard: {
      text: 'pasted text',
      files: [FILE],
    },
  }),
  'key-up': input(7, {
    type: 'key', phase: 'up', key: 'Enter', physical: 'Enter', text: null, repeat: true, modifiers: mods(false, true, true, false),
    clipboard: null,
  }),
  insert: text({ type: 'insert', text: 'héllo 🎉' }),
  delete: text({ type: 'delete', direction: 'forward', unit: 'word' }),
  compose: text({ type: 'compose', text: 'かな', cursor: 2 }),
  'compose-end': text({ type: 'compose-end', text: '仮名' }),
  'compose-cancel': text({ type: 'compose-cancel' }),
  replace: text({ type: 'replace', range: { start: 1, end: 300 }, text: 'x' }),
  select: text({ type: 'select', range: { start: 0, end: 5 } }),
  'clipboard-paste': input(8, { type: 'clipboard', command: 'paste', text: 'pasted', files: [FILE] }),
  'clipboard-copy': input(9, { type: 'clipboard', command: 'copy', text: null, files: [] }),
  'select-all': input(10, { type: 'select-all', token: null }),
  'select-all-menu': input(10, { type: 'select-all', token: 9007199254740993n }),
  drop: input(11, { type: 'drop', phase: 'drop', position: P, offered: ['files', 'plain-text'], modifiers: mods(true, true, false, false), files: [{ ...FILE, bytes: null }], text: 't' }),
  'assist-cursor': { t:4998,type:'input',id:71n,input:{type:'assist-cursor',node:'screens/home.dsn#home/item'} },
  'assist-cursor-clear': { t:4999,type:'input',id:72n,input:{type:'assist-cursor',node:null} },
  'assist-invoke': input(12, { type: 'assist', node: '/a/b', action: { invoke: 'expand' } }),
  'assist-activate': input(13, { type: 'assist', node: 'n', action: 'activate' }),
  back: input(14, { type: 'back' }),
  'deep-link': input(0xffffffffffffffffn, { type: 'deep-link', url: 'https://example.com/x' }),
  'history-back': input(15, { type: 'history-back', url: '/workflow?step=2' }),
  'environment-partial': {
    t: 3000,
    type: 'environment',
    update: {
      viewport: { width: 640, height: 480, safeArea: { top: 0, right: 0, bottom: 0, left: 0 } },
      density: 1.5,
      colorScheme: 'light',
      locale: 'en',
      windowFocused: false,
      multiClick: null,
      keyRepeat: { delay: 250, interval: 50 },
      suspended: true,
      clipboardFormats: null,
      permissions: { camera: 'granted', microphone: 'granted', notifications: 'denied' },
    },
  },
  'environment-empty': { t: 3000, type: 'environment', update: {} },
  'response-head': response({ type: 'head', status: 404, headers: [{ name: 'content-type', value: 'text/plain' }] }),
  'response-chunk': response({ type: 'chunk', bytes: Uint8Array.of(9, 8) }),
  'response-progress': response({ type: 'progress', value: 0.5 }),
  'response-end': response({ type: 'end' }),
  'response-error': response({ type: 'error', reason: 'timeout' }),
  'data-update': data({
    type: 'update',
    value: { record: [['text', 'hi'], ['n', -2.5], ['list', [null, true, { file: FILE }]]] },
  }),
  'data-end': data({ type: 'end', value: null }),
  'data-error': data({ type: 'error', kind: 'unsupported', message: 'no' }),
  'data-cancelled': data({ type: 'cancelled' }),
  tick: { t: 6000.25, type: 'tick' },
};

const SESSION = {
  target:'screens/access.dsn#access/editor',
  type: 'text-input',
  phase: 'update',
  caret: { x: 1, y: 2, width: 1.5, height: 16 },
  value: 'añb',
  selection: { start: 1, end: 2 },
  preedit: { start: 1, end: 2 },
  inputType: 'multiline',
  keyboardType: 'email',
  autocomplete: 'username',
  secure: false,
  readonly: true,
  editable: true,
  reset: true,
};

const header = (name, value) => ({ name, value });
const PLAIN_HTTP = {
  type: 'http', id: 9n, method: 'get', url: 'http://127.0.0.1:8787/api/tasks',
  headers: [header('Accept', 'application/json')], body: null, credentials: [], cookies: false, stream: null,
  timeout: 30000,
};
const HTTP_REQUESTS = [
  PLAIN_HTTP,
  {
    type: 'http', id: 10n, method: 'post', url: 'https://api.acme.com/v1/threads/a%2Fb/summary',
    headers: [header('Content-Type', 'application/json'), header('X-Client', 'désen')],
    body: { type: 'bytes', bytes: ascii('{"lang":"tr"}') },
    credentials: [{ slot: 'token', header: 'Authorization', format: 'Bearer {value}' }],
    cookies: true, stream: 'sse', timeout: 5000,
  },
  {
    ...PLAIN_HTTP, id: 300n, method: 'put', url: 'https://api.acme.com/v1/files', headers: [],
    body: {
      type: 'multipart',
      parts: [
        { name: 'meta', filename: null, mimeType: 'application/json', content: { type: 'bytes', bytes: ascii('{"n":1}') } },
        { name: 'file', filename: 'a.png', mimeType: 'image/png', content: { type: 'file', file: { ...FILE, bytes: null } } },
      ],
    },
    timeout: 0xffffffff,
  },
  { ...PLAIN_HTTP, id: 11n, method: 'patch', body: { type: 'bytes', bytes: new Uint8Array(0) }, stream: 'ndjson' },
  {
    ...PLAIN_HTTP, id: 12n, url: 'https://api.acme.com/v1/live', headers: [],
    body: { type: 'bytes', bytes: ascii('{"room":"a"}') }, stream: 'websocket', timeout: 0,
  },
  { ...PLAIN_HTTP, id: 0xffffffffffffffffn, method: 'delete', headers: [] },
];

const OUTPUTS = {
  none: { type: 'none' },
  'load-ok': { type: 'load', hash: filled(32, 3), ok: true, reason: null, diagnostics: [] },
  'load-failed': {
    type: 'load', hash: filled(32, 0), ok: false, reason: 'check',
    diagnostics: [{ code: 'D2401', severity: 'error', message: 'type', subject: null }],
  },
  'media-empty': { type: 'media', frame: null },
  'media-frame': { type: 'media', frame: { width: 16, height: 12, damage: [{ x: 2, y: 3, width: 4, height: 5 }] } },
  'tick-empty': { type: 'tick', frame: null, requests: [], inputs: [], schedule: { due: null, vsync: false }, diagnostics: [] },
  'tick-semantics': { type:'tick',frame:null,requests:[],inputs:[],schedule:{due:null,vsync:false},diagnostics:[],
    semantics:{add:[{id:'screens/access.dsn#access/control',parent:null,index:0,role:'slider',name:'Actual name',
      description:'Actual description',value:null,states:[['value-now','2'],['language','en']],
      relations:[['controls',['screens/access.dsn#access/panel']]],actions:['increment','invoke'],
      customActions:[{name:'archive',label:'Archive selected note'}],nameFromRelation:false,descriptionFromRelation:true,
      bounds:{x:1,y:2,width:30,height:40},live:{politeness:'polite',atomic:true,busy:false},protected:true}],
      update:[],remove:['retired-generation'],focus:null,
      announcements:[{text:'First',politeness:'polite'},{text:'Second',politeness:'assertive'}]}},
  'tick-full': {
    type: 'tick',
    frame: { width: 2560, height: 1600, damage: [{ x: 0, y: 0, width: 2560, height: 1600 }] },
    requests: [
      { type: 'storage-write', key: filled(32, 4), value: ascii('{"v":1}') },
      { type: 'storage-delete', key: filled(32, 5) },
      { type: 'clipboard-write', text: 'copied' },
      { type: 'clipboard-read', id: 1n },
      { type: 'open-url', url: 'https://example.com' },
      { type: 'cursor', kind: 'pointer', image: null },
      {
        type: 'cursor', kind: 'custom',
        image: { width: 1, height: 2, hotspot: { x: 0.5, y: 1 }, pixels: Uint8Array.of(1, 2, 3, 4, 5, 6, 7, 8) },
      },
      {
        type: 'edit-menu', kind: 'callout', position: { x: 3, y: 4 }, anchor: { x: 1, y: 2, width: 3, height: 4 },
        commands: ['copy', 'select-all'], token: 18446744073709551615n,
      },
      { type: 'edit-menu-close' },
      SESSION,
      { type: 'window', id: 2n, title: 'Title', fullscreen: null },
      { type: 'window', id: 3n, title: null, fullscreen: true },
      { type: 'request-cancel', id: 4n },
      { type: 'file-open', id: 5n, multiple: true, accept: ['image/*', '.dsn'] },
      { type: 'file-save', id: 6n, name: 'a.txt', content: ascii('hi'), url: null },
      { type: 'http-cancel', id: 7n },
      { type: 'image-fetch', id: 8n, url: 'https://example.com/a.png' },
      {
        type: 'drag-prepare', id: 28n, input: 29n, pointer: 30n, effect: 'copy',
        text: 'press snapshot', files: [], imageRequired: true,
        image: { width: 1, height: 1, hotspot: { x: -2.5, y: 3 }, pixels: Uint8Array.of(10, 20, 30, 255) },
        sourceEpoch: 31n, press: { x: 10, y: 15 }, slop: 4,
        toLocal: [0.5, 0, -10, 0, 0.5, -5, 0, 0, 1],
      },
      {
        type: 'drag-prepare', mode: 'data', id: 32n, input: 29n, pointer: 30n, effect: 'copy',
        text: 'press snapshot', files: [], imageRequired: true,
        image: null,
        sourceEpoch: 31n, press: { x: 10, y: 15 }, slop: 4,
        toLocal: [0.5, 0, -10, 0, 0.5, -5, 0, 0, 1],
      },
      {
        type: 'drag-prepare', mode: 'query', id: 33n, input: 29n, pointer: 30n, effect: 'copy',
        text: 'press snapshot', files: [], imageRequired: true,
        image: { width: 1, height: 1, hotspot: { x: -2.5, y: 3 }, pixels: Uint8Array.of(10, 20, 30, 255) },
        sourceEpoch: 31n, press: { x: 10, y: 15 }, slop: 4,
        toLocal: [0.5, 0, -10, 0, 0.5, -5, 0, 0, 1],
      },
      { type: 'drag-admission', id: 33n, started: false },
      { type: 'drag-admission', id: 33n, started: true },
      {
        type: 'drag-offer', id: 25n, input: 26n, pointer: 27n, effect: 'copy',
        text: 'actual drag text',
        files: [
          { name: 'bytes.txt', mimeType: 'text/plain', size: 2n, source: { type: 'bytes', bytes: ascii('hi') } },
          { name: 'a.png', mimeType: 'image/png', size: 3n, source: { type: 'file', file: { reference: 9n, name: 'a.png', mimeType: 'image/png', size: 3n, bytes: Uint8Array.of(1, 2, 3) } } },
        ],
        imageRequired: true,
        image: { width: 1, height: 1, hotspot: { x: -2.5, y: 3 }, pixels: Uint8Array.of(10, 20, 30, 255) },
      },
    ],
    inputs: [{ id: 1n, consumed: true, textInput: true, nativeDragReady: true }, { id: 2n, consumed: false, textInput: false, nativeDragReady: false }],
    schedule: { due: 1700000000123.5, vsync: true },
    diagnostics: [{ code: 'R7207', severity: 'warning', message: 'quota', subject: '/playground' }],
  },
  'tick-http': {
    type: 'tick',
    frame: null,
    requests: HTTP_REQUESTS,
    inputs: [],
    schedule: { due: null, vsync: false },
    diagnostics: [],
  },
  'tick-navigation': {
    type: 'tick', frame: null,
    requests: [
      { type: 'navigation', operation: 'push', url: '/items/%C3%A7%2Fa?count=12.5', input: 0xffffffffffffffffn },
      { type: 'navigation', operation: 'replace', url: '/', input: null },
      { type: 'navigation', operation: 'back', url: null, input: 300n },
    ],
    inputs: [], schedule: { due: null, vsync: false }, diagnostics: [],
  },
  rejected: { type: 'rejected', reason: 'unknown message tag 9' },
};

let passed = 0;
function test(name, body) {
  try {
    body();
    passed++;
  } catch (error) {
    console.error(`FAIL ${name}`);
    throw error;
  }
}

test('fixture version', () => strictEqual(fixtures.version, WIRE_VERSION));

test('every fixture has an expected value', () => {
  deepStrictEqual(fixtures.messages.map((f) => f.name).sort(), Object.keys(MESSAGES).sort());
  deepStrictEqual(fixtures.outputs.map((f) => f.name).sort(), Object.keys(OUTPUTS).sort());
});

for (const { name, hex } of fixtures.messages) {
  test(`message ${name}: encodes to the Rust bytes`, () => strictEqual(bytesToHex(encodeMessage(MESSAGES[name])), hex));
  test(`message ${name}: decodes from the Rust bytes`, () => deepStrictEqual(decodeMessage(hexToBytes(hex)), MESSAGES[name]));
}

for (const { name, hex } of fixtures.outputs) {
  test(`output ${name}: decodes from the Rust bytes`, () => deepStrictEqual(decodeOutput(hexToBytes(hex)), OUTPUTS[name]));
  test(`output ${name}: encodes to the Rust bytes`, () => strictEqual(bytesToHex(encodeOutput(OUTPUTS[name])), hex));
}

test('truncated buffers throw WireError', () => {
  for (const { hex } of [...fixtures.messages]) {
    const bytes = hexToBytes(hex);
    for (let end = 0; end < bytes.length; end++) {
      throws(() => decodeMessage(bytes.subarray(0, end)), WireError);
    }
  }
  for (const { hex } of fixtures.outputs) {
    const bytes = hexToBytes(hex);
    for (let end = 0; end < bytes.length; end++) {
      throws(() => decodeOutput(bytes.subarray(0, end)), WireError);
    }
  }
});

test('an http request takes request tag 15, after image-fetch', () => {
  const tick = (request) => encodeOutput({ ...OUTPUTS['tick-empty'], requests: [request] });
  // Version, tick tag, no frame, one request, then the request's tag.
  strictEqual(tick({ type: 'image-fetch', id: 1n, url: '' })[4], 14);
  for (const request of HTTP_REQUESTS) strictEqual(tick(request)[4], 15);
});

test('unknown http body and part tags throw', () => {
  const tick = (request) => encodeOutput({ ...OUTPUTS['tick-empty'], requests: [request] });
  const bytes = tick({ ...PLAIN_HTTP, body: { type: 'bytes', bytes: Uint8Array.of(0xaa) } });
  const at = bytes.indexOf(0xaa) - 2; // the body's tag, before its length
  strictEqual(bytes[at], 0);
  throws(() => decodeOutput(Uint8Array.of(...bytes.subarray(0, at), 2, ...bytes.subarray(at + 1))), WireError);
  const part = { name: 'p', filename: null, mimeType: 't', content: { type: 'bytes', bytes: Uint8Array.of(0xbb) } };
  const multipart = tick({ ...PLAIN_HTTP, body: { type: 'multipart', parts: [part] } });
  const tag = multipart.indexOf(0xbb) - 2;
  strictEqual(multipart[tag], 0);
  throws(() => decodeOutput(Uint8Array.of(...multipart.subarray(0, tag), 2, ...multipart.subarray(tag + 1))), WireError);
});

test('trailing bytes and bad versions throw', () => {
  const tick = hexToBytes(fixtures.messages.find((f) => f.name === 'tick').hex);
  throws(() => decodeMessage(Uint8Array.of(...tick, 0)), WireError);
  throws(() => decodeMessage(Uint8Array.of(WIRE_VERSION + 1, ...tick.subarray(1))), WireError);
  // Version 3 had no edit-menu or select-all token: refused whole, both ways.
  throws(() => decodeMessage(Uint8Array.of(3, ...tick.subarray(1))), WireError);
  const empty = hexToBytes(fixtures.outputs.find((f) => f.name === 'tick-empty').hex);
  throws(() => decodeOutput(Uint8Array.of(3, ...empty.subarray(1))), WireError);
});

test('a reserved input tag never decodes as a null input kind', () => {
  throws(() => decodeMessage(Uint8Array.of(WIRE_VERSION, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 7)), WireError);
});
test('a reserved input name never encodes through an enum hole', () => {
  throws(() => encodeMessage({ t: 0, type: 'input', id: 1n, input: { type: null } }), WireError);
});

console.log(`wire: ${passed} passed`);


// Native cancellation has its own append-only phase code in both inputs.
for (const input of [
  { type: 'gesture', kind: 'pinch', phase: 'cancel', scale: 2, angle: 0, position: P },
  { type: 'gesture', kind: 'rotate', phase: 'cancel', scale: 1, angle: 45, position: P },
  { type: 'wheel', phase: 'cancel', momentum: false, position: P, delta: { x: 0, y: 0 }, unit: 'px', source: 'trackpad', modifiers: NO_MODS },
]) {
  const message = { type: 'input', t: 42, id: 991n, input };
  doesNotThrow(() => deepStrictEqual(decodeMessage(encodeMessage(message)), message));
}
