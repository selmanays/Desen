// Run: node crates/desen-shell-web/web/tests/touch.test.mjs
import { deepStrictEqual, strictEqual } from 'node:assert/strict';
import { test } from 'node:test';

globalThis.window = globalThis;
globalThis.document = { createElement: () => ({}) };
const { WebShell } = await import('../desen.js');
const { OutgoingDrag } = await import('../outgoing-drag.js');
let passed = 0;

function shell() {
  const s = Object.create(WebShell.prototype);
  let next = 1;
  Object.assign(s, {
    sent: [],
    captured: [],
    zoom: 1,
    pixelRatio: 2,
    gestureScale: 1,
    touches: new Map(),
    capturedPointers: new Map(),
    touchPinch: null,
    zoomCandidates: new Map(),
    canvas: { setPointerCapture(id) { s.captured.push(id); }, hasPointerCapture: () => false },
    focusSink() {},
    input(input) {
      s.sent.push(input);
      return next++;
    },
  });
  s.files = new Map();
  s.outgoingDrag = new OutgoingDrag({ files: s.files, respond: (id, part) => s.data(id, part) });
  return s;
}
const keys = { shiftKey: false, altKey: false, ctrlKey: false, metaKey: false };
const gesture = (type, scale) => ({ type, scale, preventDefault() {}, ...keys });
const touch = (type, pointerId, x, y = 50) => ({
  type, pointerId, pointerType: 'touch', button: type === 'pointermove' ? -1 : 0,
  buttons: type === 'pointerup' ? 0 : 1, clientX: x, clientY: y, pressure: 1, preventDefault() {}, ...keys,
});
const wheels = (s) => s.sent.filter((input) => input.type === 'wheel');

// Touch contacts reach the core as pointers (spec 06 §5.8 item 4); the
// shell keeps which are down and where.
const s = shell();
WebShell.prototype.onPointer.call(s, touch('pointerdown', 3, 100));
WebShell.prototype.onPointer.call(s, touch('pointerdown', 4, 200));
deepStrictEqual([...s.touches.keys()], [3, 4]);
passed++;

// Safari's gesture events for those fingers are not a second zoom.
WebShell.prototype.onGesture.call(s, gesture('gesturestart', 1));
WebShell.prototype.onGesture.call(s, gesture('gesturechange', 2));
deepStrictEqual(wheels(s), []);
passed++;

// Within the touch SLOP (4 CSS px = 8 device px) nothing pinches.
WebShell.prototype.onPointer.call(s, touch('pointermove', 4, 204));
strictEqual(s.zoomCandidates.size, 0);
passed++;

// Past it, each move offers the page zoom by the distance ratio; the core's
// pinch consumes it when the design takes the pinch.
WebShell.prototype.onPointer.call(s, touch('pointermove', 4, 230));
deepStrictEqual([...s.zoomCandidates.values()], [{ factor: 130 / 100 }]);
WebShell.prototype.onPointer.call(s, touch('pointermove', 4, 256));
deepStrictEqual([...s.zoomCandidates.values()].at(-1), { factor: 156 / 130 });
passed++;

// One finger up ends the pinch; the other moving alone zooms nothing.
WebShell.prototype.onPointer.call(s, touch('pointerup', 4, 256));
WebShell.prototype.onPointer.call(s, touch('pointermove', 3, 60));
strictEqual(s.zoomCandidates.size, 2);
WebShell.prototype.onPointer.call(s, touch('pointercancel', 3, 60));
strictEqual(s.touches.size, 0);
passed++;

// Safari can give touches negative signed 32-bit ids. Preserve their bit
// patterns in the unsigned wire id, including every phase of a contact.
const signed = shell();
const a = -1774803184;
const b = -1774803183;
WebShell.prototype.onPointer.call(signed, touch('pointerdown', a, 100));
WebShell.prototype.onPointer.call(signed, touch('pointerdown', b, 200));
deepStrictEqual([...signed.touches.keys()], [a, b]);
deepStrictEqual(signed.captured, [a, b]);
WebShell.prototype.onPointer.call(signed, touch('pointermove', a, 110));
WebShell.prototype.onPointer.call(signed, touch('pointerup', a, 110));
WebShell.prototype.onPointer.call(signed, touch('pointercancel', b, 200));
deepStrictEqual(signed.sent.filter((input) => input.type === 'pointer').map((input) => input.pointer),
  [2520164112n, 2520164113n, 2520164112n, 2520164112n, 2520164113n]);
strictEqual(signed.touches.size, 0);
passed++;

// A trackpad pinch, with no touch down, stays the ctrl+wheel other browsers send.
WebShell.prototype.onGesture.call(s, gesture('gesturestart', 1));
WebShell.prototype.onGesture.call(s, gesture('gesturechange', 2));
deepStrictEqual(wheels(s).map((w) => [w.delta.y, w.modifiers.ctrl]), [[-100, true]]);
passed++;

await test('capture loss cancels an active pointer once and preserves a completed touch activation', () => {
  const s = shell();
  s.zoom = 2;
  s.onPointer(touch('pointerdown', a, 100));
  s.onPointer(touch('pointermove', a, 120, 80));
  s.onPointer(touch('lostpointercapture', a, 0, 0));
  const cancelled = s.sent.filter((input) => input.phase === 'cancel');
  strictEqual(cancelled.length, 1, 'a lost capture must terminate the core press');
  deepStrictEqual(cancelled[0], {
    type: 'pointer', phase: 'cancel', pointer: 2520164112n, pointerType: 'touch',
    button: null, buttons: [], position: { x: 60, y: 40 }, pressure: 0,
    modifiers: { shift: false, ctrl: false, alt: false, cmd: false },
  });
  strictEqual(s.touches.size, 0);
  strictEqual(s.capturedPointers.size, 0);
  s.onPointer(touch('lostpointercapture', a, 0, 0));
  strictEqual(s.sent.filter((input) => input.phase === 'cancel').length, 1);
  for (const pointerType of ['mouse', 'pen']) {
    s.onPointer({ ...touch('pointerdown', 5, 80), pointerType });
    s.onPointer({ ...touch('pointermove', 5, 100), pointerType });
    s.onPointer({ ...touch('lostpointercapture', 5, 0), pointerType: '' });
    strictEqual(s.sent.at(-1).phase, 'cancel');
    strictEqual(s.sent.at(-1).pointerType, pointerType, 'cancel preserves the captured device type');
    deepStrictEqual(s.sent.at(-1).position, { x: 50, y: 25 });
  }

  s.onPointer(touch('pointerdown', b, 100));
  s.onPointer(touch('pointerup', b, 100));
  const release = s.touchRelease;
  const activation = { release, element: {} };
  s.textActivation = activation;
  const count = s.sent.length;
  s.onPointer(touch('lostpointercapture', b, 0, 0));
  strictEqual(s.sent.length, count, 'implicit loss after up sends no cancel');
  strictEqual(s.touchRelease, release);
  strictEqual(s.textActivation, activation);
  passed++;
});

await test('window blur and suspension cancel active contacts and clear touch bookkeeping', () => {
  for (const inactive of [{ windowFocused: false }, { suspended: true }]) {
    const s = shell();
    s.environment = { windowFocused: true, suspended: false, modality: 'touch' };
    s.readEnvironment = () => ({ ...s.environment, ...inactive });
    s.post = () => {};
    s.onPointer(touch('pointerdown', a, 100));
    s.onPointer(touch('pointerdown', b, 200));
    s.touchRelease = { id: 99 };
    s.textActivation = { release: s.touchRelease, element: {} };
    s.refreshEnvironment();
    deepStrictEqual(s.sent.filter((input) => input.phase === 'cancel').map((input) => input.pointer),
      [2520164112n, 2520164113n], 'inactive windows must end every active contact');
    strictEqual(s.touches.size, 0);
    strictEqual(s.touchPinch, null);
    strictEqual(s.capturedPointers.size, 0);
    strictEqual(s.touchRelease, null);
    strictEqual(s.textActivation, null);
    const count = s.sent.length;
    s.refreshEnvironment();
    s.onPointer(touch('lostpointercapture', a, 0, 0));
    strictEqual(s.sent.length, count, 'a second loss cannot cancel ended contacts again');

    s.environment = { windowFocused: true, suspended: false, modality: 'touch' };
    s.onPointer(touch('pointerdown', 9, 300));
    s.onPointer(touch('pointermove', 9, 350));
    deepStrictEqual([...s.touches.keys()], [9]);
    strictEqual(s.touchPinch, null, 'the previous contacts cannot start a new pinch');
    strictEqual(s.zoomCandidates.size, 0);
  }
  passed++;
});

console.log(`touch: ${passed} passed`);
