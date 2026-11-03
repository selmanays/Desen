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


// File codec/incoming grants are independent of the Web host's explicit
// unsupported outbound-file policy; no temporary backing store is allocated.
import { File } from 'node:buffer';
globalThis.File = File;
const byteOffer = () => ({ ...prepared(), text: null, files: [{ name: 'actual.txt',
  mimeType: 'text/plain', size: 3n, source: { type: 'bytes', bytes: Uint8Array.of(0, 65, 255) } }] });

test('byte-only export is refused without any browser filesystem allocation', async () => {
  const s = await ready();
  strictEqual(s.shell.prepareOutgoingDrag({ ...byteOffer(), id: 42n }), false);
  strictEqual(s.shell.outgoingDrag.prepared, null);
  const start = native(s.shell);
  strictEqual(s.shell.onOutgoingDrag(start), false);
  deepStrictEqual(start.writes, []);
});

test('refused file export cannot revive after cancel, mutation, reset or replacement', async () => {
  for (const retirement of ['cancel', 'mutation', 'reset', 'replacement']) {
    const s = await ready();
    strictEqual(s.shell.prepareOutgoingDrag({ ...byteOffer(), id: 42n }), false);
    if (retirement === 'cancel') s.shell.outgoingDrag.cancel(41n);
    else if (retirement === 'mutation') s.shell.outgoingDrag.refusePrepared('actual source mutation');
    else if (retirement === 'reset') s.shell.outgoingDrag.reset();
    else s.shell.outgoingDrag.pointer({ isTrusted: true },
      { phase: 'down', button: 'primary', pointerType: 'mouse', pointer: 3n }, 2n);
    await settle();
    strictEqual(s.shell.outgoingDrag.prepared, null);
    const late = native(s.shell);
    strictEqual(s.shell.onOutgoingDrag(late), false);
    deepStrictEqual(late.writes, []);
  }
});

test('engine close and pagehide retire the prepared image without replying to a closed Core', async () => {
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
    shell.outgoingDrag.image = () => ({ element: { remove() { released++; } }, x: 0, y: 0, mount() {} });
    shell.launched = true;
    shell.outgoingDrag.pointer({ isTrusted: true }, { phase: 'down', button: 'primary', pointerType: 'mouse', pointer: 3n }, 1n);
    shell.outgoingDrag.prepare(prepared(), 2);
    if (reason === 'engine') close(); else for (const callback of callbacks) callback();
    await settle();
    strictEqual(released, 1, 'package teardown owns its actual prepared image');
    strictEqual(shell.outgoingDrag.prepared, null);
    deepStrictEqual(sent, [], 'closed Core does not receive a new cancellation request');
  }
});


test('refusing a canonical outbound filename preserves the original incoming File grant', async () => {
  const s = await ready();
  const actual = new File([Uint8Array.of(0, 65, 255)], 'cafe\u0301.txt', { type: 'text/plain' });
  s.shell.files.set(77n, actual);
  const name = actual.name.normalize('NFC');
  const file = { name, mimeType: actual.type, size: 3n, source: { type: 'file',
    file: { reference: 77n, name, mimeType: actual.type, size: 3n, bytes: null } } };
  strictEqual(s.shell.prepareOutgoingDrag({ ...byteOffer(), files: [file] }), false);
  strictEqual(s.shell.files.get(77n), actual, 'rejecting export does not revoke incoming custody');
});

test('the normal Web shell refuses file export before allocation or native publication', () => {
  for (const content of ['grant', 'bytes', 'mixed']) {
    const replies = [], allocations = [];
    const shell = new WebShell({ engine: { send(message) { replies.push(message); return { type: 'none' }; } },
      canvas: { getContext: () => null }, panel: { note() {}, contains: () => false } });
    shell.launched = true; shell.environment = { density: 4 }; shell.zoom = 2; shell.pixelRatio = 2;
    shell.outgoingDrag.image = () => {
      allocations.push('image');
      return { element: { remove() {} }, x: 0, y: 0, mount() {} };
    };
    const actual = new File([Uint8Array.of(0, 65, 255)], 'actual.txt', { type: 'text/plain' });
    shell.files.set(77n, actual);
    shell.outgoingDrag.pointer({ isTrusted: true },
      { phase: 'down', button: 'primary', pointerType: 'mouse', pointer: 3n }, 1n);
    const offer = byteOffer();
    if (content !== 'bytes') offer.files[0].source = { type: 'file', file: {
      reference: 77n, name: actual.name, mimeType: actual.type, size: 3n, bytes: null } };
    if (content === 'mixed') offer.text = 'must not silently replace the files';
    strictEqual(shell.prepareOutgoingDrag(offer), false, content);
    const reply = replies.at(-1);
    strictEqual(reply.type, 'data'); strictEqual(reply.request, 41n);
    strictEqual(reply.part.type, 'error'); strictEqual(reply.part.kind, 'unsupported');
    strictEqual(reply.part.message.includes('native Desen app'), true);
    deepStrictEqual(allocations, [], 'rejected file exports allocate neither preview nor temporary copies');
    strictEqual(shell.files.get(77n), actual, 'incoming grants remain usable');
    strictEqual(shell.outgoingDrag.prepared, null);
    shell.dirty = false; // the fake engine has no pending source tick
    const start = native(shell);
    strictEqual(shell.onOutgoingDrag(start), false);
    deepStrictEqual(start.writes, [], 'no file, partial text, preview or native start is published');
    const text = { ...prepared(), id: 42n };
    strictEqual(shell.prepareOutgoingDrag(text), true, 'the same press can still offer actual text');
    strictEqual(shell.onOutgoingDrag(native(shell)), true);
  }
});
