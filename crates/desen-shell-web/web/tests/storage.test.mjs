// The web shell's storage (spec 09 §4.3 item 3, §5.5): a storage-write
// lands in localStorage under `desen:` and the address in lowercase hex,
// its value in standard base64, and launch reads every such entry back into
// the launch message. The playground's stored design at
// http://127.0.0.1:8000 lives under that key; a different key or encoding
// would lose track of it, so both are pinned here against a fake
// localStorage. scripts/trial-guard.sh protects this file.
// Run: node crates/desen-shell-web/web/tests/storage.test.mjs

import { deepStrictEqual, strictEqual } from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

import { decodeMessage, encodeMessage } from '../wire.js';

// desen.js reads the page's globals.
globalThis.window = globalThis;
globalThis.innerWidth = 1280;
globalThis.innerHeight = 800;
globalThis.devicePixelRatio = 1;
globalThis.document = { visibilityState: 'visible' };
globalThis.requestAnimationFrame = () => 0;

const { WebShell } = await import('../desen.js');

const unhex = (hex) => Uint8Array.from(hex.match(/../g), (h) => parseInt(h, 16));
const utf8 = (text) => new TextEncoder().encode(text);

// The address of the playground's `$document` (04 §3.2), as
// crates/desen-core/src/runtime/persist/tests.rs pins it.
const DOCUMENT = '477ab9574aafb8ab32dcccbf4871745bad53d86de5b30c533fb0baadd673b0bc';
const OTHER = '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef';
const LAST = 'f'.repeat(64);
// Base64 of each value, with and without padding.
const DOCUMENT_VALUE = utf8('{"desen":1,"v":{"s":"şekil"}}');
const DOCUMENT_BASE64 = 'eyJkZXNlbiI6MSwidiI6eyJzIjoixZ9la2lsIn19';
const OTHER_VALUE = utf8('{"desen":1,"v":8}');
const OTHER_BASE64 = 'eyJkZXNlbiI6MSwidiI6OH0=';

// A launch message must encode; the rest of the environment is the DOM's.
const ENVIRONMENT = {
  viewport: { width: 1280, height: 800, safeArea: { top: 0, right: 0, bottom: 0, left: 0 } },
  density: 1,
  pointer: 'fine',
  touch: false,
  hover: true,
  keyboard: true,
  modality: 'pointer',
  os: 'macos',
  shell: 'web',
  colorScheme: 'light',
  locale: 'tr-TR',
  direction: 'ltr',
  timeZone: 'Europe/Istanbul',
  reducedMotion: false,
  reducedTransparency: false,
  contrast: 'standard',
  textScale: 1,
  windowFocused: true,
  fullscreen: false,
  multiClick: null,
  keyRepeat: null,
  caretBlink: null,
  scrollLine: null,
  suspended: false,
  clipboardFormats: null,
  permissions: { camera: 'unsupported', microphone: 'unsupported', notifications: 'unsupported' },
};

/** localStorage over a Map, in insertion order, counting the writes. */
class FakeStorage {
  constructor(entries = []) {
    this.items = new Map(entries);
    this.writes = 0;
  }

  get length() {
    return this.items.size;
  }

  key(index) {
    return [...this.items.keys()][index] ?? null;
  }

  getItem(key) {
    return this.items.has(key) ? this.items.get(key) : null;
  }

  setItem(key, value) {
    this.writes++;
    this.items.set(key, String(value));
  }

  removeItem(key) {
    this.writes++;
    this.items.delete(key);
  }
}

/**
 * A shell over `storage` whose engine takes messages through the wire
 * format, as the module would, and answers none of them.
 */
function shellOver(storage) {
  Object.defineProperty(globalThis, 'localStorage', { value: storage, configurable: true, writable: true });
  const sent = [];
  const notes = [];
  const engine = { send: (message) => void sent.push(decodeMessage(encodeMessage(message))) };
  const panel = { add() {}, note: (message) => notes.push(message) };
  const shell = new WebShell({ engine, canvas: { getContext: () => null }, panel });
  shell.readEnvironment = () => ENVIRONMENT;
  return { shell, sent, notes };
}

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

test('a storage-write is stored under desen:<hex address> as base64', () => {
  const storage = new FakeStorage();
  const { shell, notes } = shellOver(storage);
  shell.request({ type: 'storage-write', key: unhex(DOCUMENT), value: DOCUMENT_VALUE });
  shell.request({ type: 'storage-write', key: unhex(OTHER), value: OTHER_VALUE });
  deepStrictEqual([...storage.items], [
    ['desen:477ab9574aafb8ab32dcccbf4871745bad53d86de5b30c533fb0baadd673b0bc', DOCUMENT_BASE64],
    ['desen:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef', OTHER_BASE64],
  ]);
  deepStrictEqual(notes, []);
});

test('a later storage-write replaces the value under the same key', () => {
  const storage = new FakeStorage([[`desen:${DOCUMENT}`, OTHER_BASE64]]);
  const { shell } = shellOver(storage);
  shell.request({ type: 'storage-write', key: unhex(DOCUMENT), value: DOCUMENT_VALUE });
  deepStrictEqual([...storage.items], [[`desen:${DOCUMENT}`, DOCUMENT_BASE64]]);
});

test('a storage-delete removes only its key', () => {
  const storage = new FakeStorage([[`desen:${DOCUMENT}`, DOCUMENT_BASE64], [`desen:${OTHER}`, OTHER_BASE64]]);
  const { shell } = shellOver(storage);
  shell.request({ type: 'storage-delete', key: unhex(OTHER) });
  deepStrictEqual([...storage.items], [[`desen:${DOCUMENT}`, DOCUMENT_BASE64]]);
});

test('a stored playground document of every kind is written and read back byte for byte', () => {
  const fixture = new URL('../../tests/data/document-every-kind.json', import.meta.url);
  const blob = new Uint8Array(readFileSync(fileURLToPath(fixture)));
  // Over 32 KiB, the base64 is built in chunks.
  const large = Uint8Array.from({ length: 0x10000 + 5 }, (_, i) => (i * 7) & 0xff);
  const storage = new FakeStorage();
  const first = shellOver(storage);
  first.shell.request({ type: 'storage-write', key: unhex(DOCUMENT), value: blob });
  first.shell.request({ type: 'storage-write', key: unhex(OTHER), value: large });
  strictEqual(storage.getItem(`desen:${DOCUMENT}`), Buffer.from(blob).toString('base64'));
  strictEqual(storage.getItem(`desen:${OTHER}`), Buffer.from(large).toString('base64'));
  const again = shellOver(storage);
  again.shell.launch();
  deepStrictEqual(again.sent[0].storage, [[unhex(OTHER), large], [unhex(DOCUMENT), blob]]);
});

test('launch sends every desen: entry, by address, and writes nothing', () => {
  const storage = new FakeStorage([
    [`desen:${DOCUMENT}`, DOCUMENT_BASE64],
    ['theme', 'dark'],
    [`desen2:${OTHER}`, OTHER_BASE64],
    [`desen:${DOCUMENT.toUpperCase()}`, OTHER_BASE64],
    [`desen:${DOCUMENT.slice(2)}`, OTHER_BASE64],
    [`Desen:${OTHER}`, OTHER_BASE64],
    [`desen:${LAST}`, 'AP+A'],
    [`desen:${OTHER}`, OTHER_BASE64],
  ]);
  const { shell, sent, notes } = shellOver(storage);
  shell.launch();
  strictEqual(sent.length, 1);
  strictEqual(sent[0].type, 'launch');
  // By address, whatever order localStorage keeps.
  deepStrictEqual(sent[0].storage, [
    [unhex(OTHER), OTHER_VALUE],
    [unhex(DOCUMENT), DOCUMENT_VALUE],
    [unhex(LAST), Uint8Array.of(0, 255, 128)],
  ]);
  strictEqual(storage.writes, 0, 'launch only reads');
  deepStrictEqual(notes, []);
});

test('launch skips an unreadable value and names it', () => {
  const storage = new FakeStorage([[`desen:${OTHER}`, '#not base64#'], [`desen:${DOCUMENT}`, DOCUMENT_BASE64]]);
  const { shell, sent, notes } = shellOver(storage);
  shell.launch();
  deepStrictEqual(sent[0].storage, [[unhex(DOCUMENT), DOCUMENT_VALUE]]);
  deepStrictEqual(notes, [`unreadable stored value ${OTHER}`]);
});

test('launch with an empty storage sends an empty snapshot', () => {
  const { shell, sent } = shellOver(new FakeStorage());
  shell.launch();
  deepStrictEqual(sent[0].storage, []);
});

console.log(`storage: ${passed} passed`);
