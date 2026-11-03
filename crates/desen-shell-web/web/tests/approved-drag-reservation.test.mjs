// Consumer-policy controls, not physical trusted-event or real Core proofs.
// BASE reaches wire admission / actual Worker carrier assertions. Deeper
// frozen-image/source-coordinate branches are GREEN depth controls only.
import { test } from 'node:test';
import { deepStrictEqual, strictEqual, doesNotThrow } from 'node:assert/strict';

globalThis.document = { visibilityState: 'visible', addEventListener() {} };
globalThis.window = globalThis;
globalThis.innerWidth = 640; globalThis.innerHeight = 480;
globalThis.devicePixelRatio = 2;
globalThis.requestAnimationFrame = () => 1;
globalThis.addEventListener = () => {};
globalThis.matchMedia = () => ({ addEventListener() {} });
globalThis.history = { state: null, replaceState() {} };
globalThis.location = { href: 'http://localhost/', origin: 'http://localhost' };
Object.defineProperty(globalThis, 'navigator', { value: { platform: 'MacIntel', userAgent: 'test' }, configurable: true });
const { WebShell } = await import('../desen.js');
const { WorkerEngine } = await import('../worker-engine.js');
const wire = await import('../wire.js');
const prepared = (input = 1n) => ({ type: 'drag-prepare', id: 41n, input, pointer: 3n,
  effect: 'copy', text: 'completed press value', files: [], imageRequired: true,
  image: { width: 1, height: 1, hotspot: { x: 3, y: 4 }, pixels: Uint8Array.of(0, 0, 255, 153) },
  sourceEpoch: 19n, press: { x: 10, y: 15 }, slop: 4,
  toLocal: [0.5, 0, -10, 0, 0.5, -5, 0, 0, 1] });
const output = (requests = []) => ({ type: 'tick', frame: null, requests, inputs: [],
  diagnostics: [], schedule: { due: null, vsync: false } });

test('the existing wire admits a typed same-source preparation with actual bitmap metadata', () => {
  const value = output([prepared()]);
  let bytes;
  doesNotThrow(() => { bytes = wire.encodeOutput(value); }, 'BASE rejects the new preparation at real wire capability admission');
  deepStrictEqual(wire.decodeOutput(bytes), value);
});

class Endpoint {
  constructor() { this.commands = []; }
  postMessage(message) { this.commands.push(message); }
  terminate() {}
  answer(command, value) { this.onmessage({ data: { id: command.id, output: value } }); }
}
function event(shell, type = 'pointerdown', x = 20) {
  return { target: shell.canvas, type, isTrusted: true, isPrimary: true,
    pointerId: 3, pointerType: 'mouse', button: type === 'pointermove' ? -1 : 0,
    buttons: type === 'pointerup' || type === 'pointercancel' ? 0 : 1,
    clientX: x, clientY: 20, pressure: 0.5,
    getModifierState: () => false, prevented: 0,
    preventDefault() { this.prevented++; } };
}
const settle = async () => { await Promise.resolve(); await Promise.resolve(); };
async function ready() {
  const endpoint = new Endpoint(), engine = new WorkerEngine(endpoint);
  const canvas = { getContext: () => null, focus() {}, setPointerCapture() {},
    hasPointerCapture: () => true, addEventListener() {} };
  const shell = new WebShell({ engine, canvas, panel: { add() {}, note() {}, contains: () => false } });
  shell.launched = true; shell.zoom = 2; shell.pixelRatio = 2;
  shell.environment = { density: 4 };
  let mounted;
  shell.outgoingDrag.image = (image) => ({
    element: { pixels: new Uint8Array(image.pixels), remove() {} }, x: 3, y: 4,
    mount() { mounted = this.element; },
  });
  const down = event(shell);
  shell.onPointer(down);
  strictEqual(canvas.draggable, true, 'the actual Worker transport carrier listens before a Core Promise returns');
  strictEqual(down.prevented, 0, 'listening is not a semantic transfer grant');
  deepStrictEqual(endpoint.commands.map((command) => command.type), ['send', 'tick'], 'the genuine Down owns one ordered real frame boundary');
  const [sent, frame] = endpoint.commands;
  strictEqual(sent.message.type, 'input');
  strictEqual(sent.message.input.phase, 'down');
  endpoint.answer(sent, { type: 'none' });
  endpoint.answer(frame, output([prepared(sent.message.id)]));
  await settle();
  strictEqual(shell.outgoingDrag.prepared?.text, 'completed press value');
  return { endpoint, shell, mounted: () => mounted };
}
function native(shell, type = 'dragstart') {
  const writes = [];
  return { ...event(shell, type, 30), writes,
    dataTransfer: { dropEffect: 'copy', effectAllowed: 'none',
      items: { add(file) { writes.push(['file', file]); return {}; }, clear() {} },
      setData(...entry) { writes.push(entry); }, clearData() {},
      setDragImage(...entry) { writes.push(['image', ...entry]); } } };
}

test('normal Worker consumes frozen pixels once across pending real motion, with source-local native receipt', async () => {
  const s = await ready();
  const frozen = s.shell.outgoingDrag.prepared.image.element;
  const duplicate = prepared(); duplicate.image.pixels = Uint8Array.of(255, 0, 0, 255);
  strictEqual(s.shell.prepareOutgoingDrag(duplicate), false, 'the same preparation cannot replace press-time pixels');
  s.shell.onPointer(event(s.shell, 'pointermove', 30));
  strictEqual(s.shell.pendingCalls > 0, true, 'the real motion has actually been posted to Worker');
  const begin = native(s.shell);
  strictEqual(s.shell.onOutgoingDrag(begin), true, 'completed reservation permits the native callback without awaiting that motion Promise');
  strictEqual(begin.prevented, 0);
  deepStrictEqual(begin.writes.find((item) => item[0] === 'text/plain'), ['text/plain', 'completed press value']);
  strictEqual(s.mounted(), frozen);
  deepStrictEqual([...frozen.pixels], [0, 0, 255, 153], 'the actual received press bitmap is unchanged');
  const commands = s.endpoint.commands.filter((command) => command.type === 'send').map((command) => command.message);
  const receipt = commands.find((message) => message.type === 'data' && message.request === 41n);
  strictEqual(receipt.part.type, 'update');
  const record = Object.fromEntries(receipt.part.value.record);
  strictEqual(record.kind, 'native-drag-begin');
  strictEqual(record.input, '1'); strictEqual(record.pointer, '3'); strictEqual(record['source-epoch'], '19');
  deepStrictEqual(Object.fromEntries(record.position.record), { x: 20, y: 15 },
    'normal viewport conversion uses density exactly once, then the actual issued inverse');
  deepStrictEqual(commands.filter((message) => message.type === 'input').map((message) => message.input.phase), ['down', 'move'], 'no synthetic movement, lift or ClaimStart');
  strictEqual(s.shell.onOutgoingDrag(native(s.shell)), false, 'native begin consumes once');
  s.shell.onPointer(event(s.shell, 'pointercancel', 30));
  strictEqual(s.shell.onOutgoingDrag(native(s.shell, 'dragend')), true);
  strictEqual(s.shell.onOutgoingDrag(native(s.shell, 'dragend')), false);
  const ends = s.endpoint.commands.filter((command) => command.type === 'send' && command.message.type === 'data'
    && command.message.request === 41n && command.message.part.type === 'end');
  strictEqual(ends.length, 1);
});

test('known mutation, real cancel and replacement epoch cannot consume the old preparation', async () => {
  for (const mode of ['known-source-input', 'cancel', 'epoch']) {
    const s = await ready();
    if (mode === 'known-source-input') s.shell.post({ type: 'environment', update: { density: 3 } });
    else if (mode === 'cancel') s.shell.onPointer(event(s.shell, 'pointercancel'));
    else s.shell.outgoingDrag.reset();
    const begin = native(s.shell);
    strictEqual(s.shell.onOutgoingDrag(begin), false, mode);
    strictEqual(begin.prevented, 1);
    deepStrictEqual(begin.writes, [], 'no stale or late Promise can write to a finished native callback');
  }
});


// A backing store is an asynchronous platform capability, never a native
// callback extension. The live Chrome probe separately verifies its Files.
import { File } from 'node:buffer';
import { OutgoingDrag } from '../outgoing-drag.js';
globalThis.File = File;
const byteOffer = () => ({ ...prepared(), text: null, files: [{ name: 'actual.txt',
  mimeType: 'text/plain', size: 3n, source: { type: 'bytes', bytes: Uint8Array.of(0, 65, 255) } }] });
function backingOwner() {
  const pending = [], replies = [], releases = [];
  const backing = { stage(descriptor) { return new Promise((resolve) => pending.push({ descriptor, resolve })); },
    reset() { releases.push('reset'); } };
  const owner = new OutgoingDrag({ files: new Map(), respond: (...reply) => replies.push(reply), backing,
    image: () => ({ element: { remove() {} }, x: 0, y: 0, mount() {} }) });
  owner.pointer({ isTrusted: true }, { phase: 'down', button: 'primary', pointerType: 'mouse', pointer: 3n }, 1n);
  return { owner, pending, replies, releases, finish() {
    const actual = new File([Uint8Array.of(0, 65, 255)], 'actual.txt', { type: 'text/plain' });
    pending[0].resolve({ file: actual, release: (handed) => releases.push(handed) }); return actual;
  } };
}
function byteNative() { const files = []; return { isTrusted: true, prevented: false, files,
  preventDefault() { this.prevented = true; }, dataTransfer: { dropEffect: 'copy',
    items: { add(file) { files.push(file); return {}; }, clear() {} }, clearData() {},
    setData() {}, setDragImage() {} } }; }

test('byte file preparation completes before the one synchronous native callback', async () => {
  const s = backingOwner(); s.owner.prepare(byteOffer(), 2);
  strictEqual(s.pending.length, 1, 'actual bytes must be staged through the platform backing owner');
  strictEqual(s.owner.prepared.files, null, 'no recreated unbacked File can be published');
  const actual = s.finish(); await settle();
  const start = byteNative(); strictEqual(s.owner.startReserved(start, { x: 70, y: 40 }), true);
  strictEqual(start.files[0], actual, 'the actual backed File is used without a new File wrapper');
  strictEqual(s.owner.end(byteNative()), true); deepStrictEqual(s.releases, [true]);
});

test('late byte preparation cannot revive a rejected callback, cancel, mutation or old Core', async () => {
  for (const retirement of ['early-callback', 'cancel', 'mutation', 'reset', 'replacement']) {
    const s = backingOwner(); s.owner.prepare(byteOffer(), 2);
    strictEqual(s.pending.length, 1, 'BASE never asks for platform byte custody');
    if (retirement === 'early-callback') {
      const start = byteNative(); strictEqual(s.owner.startReserved(start, { x: 70, y: 40 }), false);
      strictEqual(start.prevented, true); deepStrictEqual(start.files, []);
    } else if (retirement === 'cancel') s.owner.cancel(41n);
    else if (retirement === 'mutation') s.owner.refusePrepared('actual source mutation');
    else if (retirement === 'reset') s.owner.reset();
    else s.owner.pointer({ isTrusted: true }, { phase: 'down', button: 'primary', pointerType: 'mouse', pointer: 3n }, 2n);
    s.finish(); await settle();
    strictEqual(s.owner.prepared, null, retirement);
    deepStrictEqual(s.releases.filter((entry) => entry !== 'reset'), [false], retirement);
    const late = byteNative(); strictEqual(s.owner.startReserved(late, { x: 70, y: 40 }), false);
    deepStrictEqual(late.files, [], 'late promise never writes into any native callback');
  }
});


test('engine close and pagehide release byte backing without replying to a closed Core', async () => {
  for (const reason of ['engine', 'pagehide']) {
    let close;
    const callbacks = [], sent = [];
    const add = window.addEventListener;
    window.addEventListener = (type, callback) => { if (type === 'pagehide') callbacks.push(callback); };
    const shell = new WebShell({ engine: { closed: new Promise((resolve) => { close = resolve; }),
      send(message) { sent.push(message); return { type: 'none' }; } },
      canvas: { getContext: () => null }, panel: { note() {}, contains: () => false } });
    window.addEventListener = add;
    let released = 0;
    shell.outgoingDrag.backing = { reset() { released++; } };
    shell.outgoingDrag.image = () => ({ element: { remove() {} }, x: 0, y: 0, mount() {} });
    shell.launched = true;
    shell.outgoingDrag.pointer({ isTrusted: true }, { phase: 'down', button: 'primary', pointerType: 'mouse', pointer: 3n }, 1n);
    shell.outgoingDrag.prepare(prepared(), 2);
    if (reason === 'engine') close(); else for (const callback of callbacks) callback();
    await settle();
    strictEqual(released, 1, 'package teardown owns the actual temporary file store');
    strictEqual(shell.outgoingDrag.prepared, null);
    deepStrictEqual(sent, [], 'closed Core does not receive a new cancellation request');
  }
});


test('canonical filename metadata retains the original decomposed browser File grant', () => {
  const s = backingOwner();
  const actual = new File([Uint8Array.of(0, 65, 255)], 'cafe\u0301.txt', { type: 'text/plain' });
  s.owner.files.set(77n, actual);
  const name = actual.name.normalize('NFC');
  const file = { name, mimeType: actual.type, size: 3n, source: { type: 'file',
    file: { reference: 77n, name, mimeType: actual.type, size: 3n, bytes: null } } };
  strictEqual(s.owner.prepare({ ...byteOffer(), files: [file] }, 2), true,
    'Core canonical NFC metadata must resolve the same actual browser grant');
  const start = byteNative(); strictEqual(s.owner.startReserved(start, { x: 70, y: 40 }), true);
  strictEqual(start.files[0], actual, 'normalizing metadata must not replace the platform File');
});
