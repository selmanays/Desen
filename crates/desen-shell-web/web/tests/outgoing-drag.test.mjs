// One actual host capability/admission BASE boundary; later branches are
// deterministic host-policy controls, not a claim of real browser gesture proof.
import { strictEqual, deepStrictEqual } from 'node:assert/strict';
import { File } from 'node:buffer';
globalThis.File = File;
globalThis.document = { visibilityState: 'visible' };
globalThis.window = globalThis;
globalThis.innerWidth = 640;
globalThis.innerHeight = 480;
globalThis.devicePixelRatio = 1;
globalThis.requestAnimationFrame = () => 1;
Object.defineProperty(globalThis, 'navigator', { value: { platform: 'MacIntel', userAgent: 'test' }, configurable: true });
const { WebShell } = await import('../desen.js');
const messages = [];
const shell = new WebShell({ engine: { send(message) { messages.push(message); return { type: 'none' }; } },
  canvas: { getContext: () => null }, panel: { note() {}, contains: () => false } });
shell.launched = true;
strictEqual(typeof shell.prepareOutgoingDrag, 'function', 'BASE has no actual prepared outgoing-drag host owner');
let images = 0, retired = 0;
shell.outgoingDrag.image = () => ({ element: { remove() { retired++; } }, x: 3, y: 4, mount() { images++; } });
const pointer = { isTrusted: true, pointerId: 3, pointerType: 'mouse', clientX: 10, clientY: 12,
  pressure: 0.5, buttons: 1, getModifierState: () => false };
const press = shell.pointer(pointer, 'down', 'primary');
const file = new File([new Uint8Array([0, 127, 255])], 'actual.bin', { type: 'application/octet-stream' });
shell.files.set(17n, file);
const offer = { type: 'drag-offer', id: 41n, input: BigInt(press), pointer: 3n, effect: 'copy', text: null,
  files: [{ name: file.name, mimeType: file.type, size: 3n, source: { type: 'file',
    file: { reference: 17n, name: file.name, mimeType: file.type, size: 3n, bytes: null } } }],
  imageRequired: true, image: { width: 1, height: 1, hotspot: { x: 3, y: 4 }, pixels: new Uint8Array([0, 0, 255, 153]) } };
strictEqual(shell.prepareOutgoingDrag(offer), true);
const added = [], data = [], preview = [];
const transfer = { items: { add(value) { added.push(value); return {}; }, clear() {} },
  setData(...value) { data.push(value); }, clearData() {}, setDragImage(...value) { preview.push(value); }, dropEffect: 'copy' };
let prevented = 0;
strictEqual(shell.outgoingDrag.start({ isTrusted: false, dataTransfer: transfer, preventDefault() { prevented++; } }), false);
strictEqual(added.length, 0);
strictEqual(shell.outgoingDrag.start({ isTrusted: true, dataTransfer: transfer, preventDefault() { prevented++; } },
  () => shell.prepareOutgoingDrag(offer)), true);
strictEqual(added[0], file, 'same actual browser grant, not a fabricated file');
strictEqual(transfer.effectAllowed, 'copy');
strictEqual(images, 1);
strictEqual(preview.length, 1);
deepStrictEqual(preview[0].slice(1), [3, 4]);
deepStrictEqual(messages.filter((m) => m.type === 'data' && m.request === 41n && m.part.type === 'update')
  .map((m) => m.part.value), [false, true], 'one preview refresh precedes the one genuine platform start');
strictEqual(shell.outgoingDrag.end({ isTrusted: true, dataTransfer: transfer }), true);
strictEqual(shell.outgoingDrag.end({ isTrusted: true, dataTransfer: transfer }), false);
strictEqual(messages.filter((m) => m.type === 'data' && m.request === 41n && m.part.type === 'end').length, 1);
strictEqual(messages.find((m) => m.request === 41n && m.part.type === 'end').part.value, true);
const press2 = shell.pointer(pointer, 'down', 'primary');
strictEqual(shell.prepareOutgoingDrag({ ...offer, id: 42n, input: BigInt(press2), image: null }), false);
strictEqual(messages.at(-1).part.type, 'error');
strictEqual(messages.at(-1).part.kind, 'unsupported');
strictEqual(shell.prepareOutgoingDrag({ ...offer, id: 43n, input: BigInt(press2), files: [
  { ...offer.files[0], source: { type: 'file', file: { ...offer.files[0].source.file, reference: 999n } } },
] }), false);
strictEqual(messages.at(-1).part.kind, 'unsupported');
strictEqual(shell.prepareOutgoingDrag({ ...offer, id: 44n, input: BigInt(press2) }), true);
shell.outgoingDrag.cancel(44n);
strictEqual(shell.outgoingDrag.start({ isTrusted: true, dataTransfer: transfer, preventDefault() { prevented++; } }), false);
const press3 = shell.pointer(pointer, 'down', 'primary');
strictEqual(shell.prepareOutgoingDrag({ ...offer, id: 45n, input: BigInt(press3) }), true);
shell.outgoingDrag.reset();
strictEqual(shell.outgoingDrag.start({ isTrusted: true, dataTransfer: transfer, preventDefault() { prevented++; } }), false);
strictEqual(shell.prepareOutgoingDrag({ ...offer, id: 46n, input: BigInt(press3) }), false);
strictEqual(prevented, 3);
strictEqual(retired >= 3, true);
const press4 = shell.pointer(pointer, 'down', 'primary');
strictEqual(shell.prepareOutgoingDrag({ ...offer, id: 47n, input: BigInt(press3) }), false);
strictEqual(
  shell.prepareOutgoingDrag({ ...offer, id: 1n, input: BigInt(press4) }),
  true,
  'a stale old-core offer must not retire the new core request sequence',
);
shell.outgoingDrag.cancel(1n);
console.log('outgoing drag host preparation/trusted ledger: ok (native browser eligibility still pending)');


// Deterministic event/transport binding controls. These event descriptors are
// Node fakes, not evidence of a physical trusted browser drag or eligibility.
strictEqual(typeof shell.onOutgoingDrag, 'function', 'BASE has no native dragstart/dragend event binding');
const listeners = new Map();
shell.canvas.addEventListener = (type, callback) => listeners.set(type, callback);
shell.observeSize = () => {};
globalThis.addEventListener = () => {};
globalThis.matchMedia = () => ({ addEventListener() {} });
globalThis.document.addEventListener = () => {};
globalThis.history = { state: null, replaceState() {} };
globalThis.location = { href: 'http://localhost/', origin: 'http://localhost' };
shell.listen();
strictEqual(typeof listeners.get('dragstart'), 'function');
strictEqual(typeof listeners.get('dragend'), 'function');
strictEqual(shell.canvas.draggable, undefined, 'this event binding must not invent native initiation eligibility');
function nativeEvent(owner, type = 'dragstart') {
  const writes = [];
  return { target: owner.canvas, type, isTrusted: true, prevented: 0, writes,
    preventDefault() { this.prevented++; },
    dataTransfer: { items: { add(file) { writes.push(['file', file]); return {}; }, clear() {} },
      setData(...item) { writes.push(item); }, clearData() {},
      setDragImage(...item) { writes.push(['image', ...item]); }, dropEffect: 'copy' } };
}
const sameTick = [];
const direct = new WebShell({ engine: {
  send(message) { sameTick.push(message); return { type: 'none' }; },
  tick() { return { type: 'tick', frame: null, requests: [this.offer], inputs: [], diagnostics: [],
    schedule: { due: null, vsync: false } }; },
}, canvas: { getContext: () => null }, panel: { note() {}, add() {}, contains: () => false } });
direct.launched = true;
direct.outgoingDrag.image = () => ({ element: { remove() {} }, x: 0, y: 0, mount() {} });
const directPress = direct.pointer(pointer, 'down', 'primary');
direct.pointer({ ...pointer, clientX: 30 }, 'move', null);
direct.engine.offer = { ...offer, id: 101n, input: BigInt(directPress), files: [], text: 'actual claim payload' };
const directEvent = nativeEvent(direct);
strictEqual(direct.onOutgoingDrag(directEvent), true, 'same-engine delivered input is flushed inside the callback');
deepStrictEqual(directEvent.writes.find((item) => item[0] === 'text/plain'), ['text/plain', 'actual claim payload']);
strictEqual(sameTick.filter((message) => message.type === 'input').length, 2, 'no synthetic ClaimStart input');
strictEqual(directEvent.prevented, 0);
const directEnd = nativeEvent(direct, 'dragend');
strictEqual(direct.onOutgoingDrag(directEnd), true);
strictEqual(direct.onOutgoingDrag(directEnd), false);
strictEqual(sameTick.filter((message) => message.type === 'data' && message.request === 101n
  && message.part.type === 'end').length, 1, 'the real terminal is delivered once');

let finishSend;
let workerTicks = 0;
const delayed = new WebShell({ engine: { send() { return new Promise((resolve) => { finishSend = resolve; }); },
  tick() { workerTicks++; return Promise.resolve({ type: 'none' }); } },
canvas: { getContext: () => null }, panel: { note() {}, contains: () => false } });
delayed.launched = true;
delayed.pointer(pointer, 'down', 'primary');
const delayedEvent = nativeEvent(delayed);
strictEqual(delayed.pendingCalls, 1);
strictEqual(delayed.onOutgoingDrag(delayedEvent), false, 'an outstanding Worker send has not delivered a claim');
strictEqual(workerTicks, 0);
strictEqual(delayedEvent.prevented, 1);
finishSend({ type: 'none' });
await Promise.resolve();
await Promise.resolve();
strictEqual(delayed.pendingCalls, 0);
deepStrictEqual(delayedEvent.writes, [], 'late completion cannot repopulate the finished dragstart callback');

const guarded = new WebShell({ engine: { send: () => ({ type: 'none' }), tick() { throw Error('must not tick'); } },
canvas: { getContext: () => null }, panel: { note() {}, contains: () => false } });
guarded.launched = true;
guarded.pointer(pointer, 'down', 'primary');
for (const key of ['pendingAsync', 'tickInFlight']) {
  guarded[key] = 1;
  const event = nativeEvent(guarded);
  strictEqual(guarded.onOutgoingDrag(event), false);
  strictEqual(event.prevented, 1);
  deepStrictEqual(event.writes, []);
  guarded[key] = 0;
}
const foreign = nativeEvent(guarded); foreign.target = {};
strictEqual(guarded.onOutgoingDrag(foreign), false);
strictEqual(foreign.prevented, 1);
const untrusted = nativeEvent(guarded); untrusted.isTrusted = false;
strictEqual(guarded.onOutgoingDrag(untrusted), false);
strictEqual(untrusted.prevented, 1);
guarded.dirty = false;
const noOffer = nativeEvent(guarded);
strictEqual(guarded.onOutgoingDrag(noOffer), false, 'missing/prevented/higher-priority claim never becomes an invented offer');
strictEqual(noOffer.prevented, 1);
guarded.outgoingDrag.reset();
const retiredPress = nativeEvent(guarded);
strictEqual(guarded.onOutgoingDrag(retiredPress), false, 'old press/epoch cannot start');
console.log('native outgoing event binding/direct flush and safe async refusal: ok (physical browser admission unproved)');
