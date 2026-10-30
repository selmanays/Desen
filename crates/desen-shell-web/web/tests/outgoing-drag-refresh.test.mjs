// Deterministic real host-owner controls; no physical browser gesture claim.
import { strictEqual, deepStrictEqual } from 'node:assert/strict';
import { OutgoingDrag } from '../outgoing-drag.js';
const event = () => ({ isTrusted: true, prevented: 0, writes: [],
  preventDefault() { this.prevented++; }, dataTransfer: null });
function nativeEvent() {
  const e = event();
  e.dataTransfer = { items: { add: () => ({}), clear() {} }, clearData() {},
    setData(...args) { e.writes.push(args); }, setDragImage(...args) { e.writes.push(['image', ...args]); },
    dropEffect: 'copy' };
  return e;
}
function owner(onReply = () => {}) {
  const replies = [], removed = [];
  const drag = new OutgoingDrag({ files: new Map(),
    respond(id, part) { replies.push([id, part]); onReply(drag, id, part); },
    image(image) { return { element: { red: image.pixels[0], remove() { removed.push(image.pixels[0]); } },
      x: 0, y: 0, mount() {} }; } });
  drag.pointer({ isTrusted: true }, { phase: 'down', button: 'primary', pointerType: 'mouse', pointer: 3n }, 5n);
  return { drag, replies, removed };
}
const offer = (red, extra = {}) => ({ id: 41n, input: 5n, pointer: 3n, effect: 'copy', text: 'actual payload',
  files: [], imageRequired: true, image: { width: 1, height: 1, hotspot: { x: 0, y: 0 },
    pixels: new Uint8Array([red, 0, 0, 255]) }, ...extra });

// This first exact assertion is the genuine old-producer boundary: it starts
// without ever requesting a new image. Later cases are separately positive.
const fresh = owner((drag, id, part) => {
  if (part.type === 'update' && part.value === false) strictEqual(drag.prepare(offer(255), 1), true);
});
strictEqual(fresh.drag.prepare(offer(0), 1), true);
const accepted = nativeEvent();
strictEqual(fresh.drag.start(accepted, () => true), true);
deepStrictEqual(fresh.replies.map((entry) => entry[1]),
  [{ type: 'update', value: false }, { type: 'update', value: true }], 'refresh precedes actual native start');
strictEqual(accepted.writes.find((entry) => entry[0] === 'image')[1].red, 255, 'the first frozen bitmap is never handed off');
deepStrictEqual(fresh.removed, [0]);
strictEqual(fresh.drag.end({ isTrusted: true, dataTransfer: accepted.dataTransfer }), true);
strictEqual(fresh.drag.end({ isTrusted: true, dataTransfer: accepted.dataTransfer }), false);

const missing = owner();
strictEqual(missing.drag.prepare(offer(0), 1), true);
const refused = nativeEvent();
strictEqual(missing.drag.start(refused, () => true), false);
strictEqual(refused.prevented, 1);
deepStrictEqual(refused.writes, []);
strictEqual(missing.drag.prepare(offer(255), 1), false, 'late replacement cannot populate the finished callback');

const replaced = owner((drag, id, part) => {
  if (part.type !== 'update' || part.value !== false) return;
  drag.pointer({ isTrusted: true }, { phase: 'down', button: 'primary', pointerType: 'mouse', pointer: 3n }, 6n);
  strictEqual(drag.prepare(offer(128, { id: 42n, input: 6n }), 1), true);
});
strictEqual(replaced.drag.prepare(offer(0), 1), true);
const changedPress = nativeEvent();
strictEqual(replaced.drag.start(changedPress, () => true), false);
deepStrictEqual(changedPress.writes, []);
strictEqual(replaced.drag.prepared.id, 42n, 'an old callback must preserve the new press owner');

const reloaded = owner((drag, id, part) => {
  if (part.type !== 'update' || part.value !== false) return;
  drag.reset();
  drag.pointer({ isTrusted: true }, { phase: 'down', button: 'primary', pointerType: 'mouse', pointer: 3n }, 6n);
  strictEqual(drag.prepare(offer(128, { id: 1n, input: 6n }), 1), true);
});
strictEqual(reloaded.drag.prepare(offer(0), 1), true);
const changedEpoch = nativeEvent();
strictEqual(reloaded.drag.start(changedEpoch, () => true), false);
deepStrictEqual(changedEpoch.writes, []);
strictEqual(reloaded.drag.prepared.id, 1n);
strictEqual(reloaded.drag.retired, 0n, 'old Core callback does not retire the new Core sequence');

const reentrant = owner((drag, id, part) => {
  if (part.type !== 'update' || part.value !== false) return;
  const nested = nativeEvent();
  strictEqual(drag.start(nested, () => true), false);
  strictEqual(nested.prevented, 1);
  strictEqual(drag.prepare(offer(255), 1), true);
});
strictEqual(reentrant.drag.prepare(offer(0), 1), true);
strictEqual(reentrant.drag.start(nativeEvent(), () => true), true);
strictEqual(reentrant.replies.filter((entry) => entry[1].type === 'update' && !entry[1].value).length, 1);

const asynchronous = owner();
strictEqual(asynchronous.drag.prepare(offer(0), 1), true);
const late = nativeEvent();
strictEqual(asynchronous.drag.start(late, () => false), false);
strictEqual(asynchronous.drag.prepare(offer(255), 1), false);
deepStrictEqual(late.writes, []);
console.log('native preview refresh/latest bitmap/owner/reentrancy/late refusal: ok (host controls only)');
