// Consumer admission witnesses. The mocked Core result is not a Core claim
// proof or evidence of an actual trusted browser/OS transfer.
import { strictEqual, deepStrictEqual } from 'node:assert/strict';
import { test } from 'node:test';
globalThis.document = { visibilityState: 'visible', addEventListener() {} };
globalThis.window = globalThis;
globalThis.innerWidth = 640;
globalThis.innerHeight = 480;
globalThis.devicePixelRatio = 1;
globalThis.requestAnimationFrame = () => 1;
globalThis.addEventListener = () => {};
globalThis.matchMedia = () => ({ addEventListener() {} });
globalThis.history = { state: null, replaceState() {} };
globalThis.location = { href: 'http://localhost/', origin: 'http://localhost' };
Object.defineProperty(globalThis, 'navigator', { value: { platform: 'MacIntel', userAgent: 'test' }, configurable: true });
const { WebShell } = await import(process.env.DESEN_NATIVE_DRAG_SHELL ?? '../desen.js');
const wire = await import(process.env.DESEN_NATIVE_DRAG_WIRE ?? '../wire.js');

test('wire preserves exact-input native drag readiness', () => {
  const out = { type: 'tick', frame: null, requests: [], inputs: [
    { id: 41n, consumed: false, textInput: false, nativeDragReady: true },
    { id: 42n, consumed: true, textInput: true, nativeDragReady: false },
  ], schedule: { due: null, vsync: false }, diagnostics: [] };
  const decoded = wire.decodeOutput(wire.encodeOutput(out));
  strictEqual(decoded.inputs[0].nativeDragReady, true, 'BASE has no native admission field on the existing wire output');
  deepStrictEqual(decoded, out);
});

function tick(inputs) {
  return { type: 'tick', frame: null, requests: [], inputs, diagnostics: [], schedule: { due: null, vsync: false } };
}
function setup({ ready = true, wrong = false, deferred = false } = {}) {
  const messages = [], captures = [], listeners = new Map();
  let finish;
  const canvas = { getContext: () => null, focus() {},
    setPointerCapture(id) { captures.push(id); }, hasPointerCapture: () => true,
    addEventListener(type, callback) { listeners.set(type, callback); } };
  const shell = new WebShell({ engine: {
    send(message) { messages.push(message); return { type: 'none' }; },
    tick() {
      const down = messages.findLast((message) => message.type === 'input' && message.input.phase === 'down');
      const output = tick([{ id: down.id + (wrong ? 1n : 0n), consumed: false, textInput: false, nativeDragReady: ready }]);
      return deferred ? new Promise((resolve) => { finish = () => resolve(output); }) : output;
    },
  }, canvas, panel: { add() {}, note() {}, contains: () => false } });
  shell.launched = true;
  shell.observeSize = () => {};
  return { shell, canvas, messages, captures, listeners, finish: () => finish() };
}
function pointer(shell, type = 'pointerdown', extras = {}) {
  return { type, target: shell.canvas, isTrusted: true, isPrimary: true,
    pointerId: 3, pointerType: 'mouse', button: type === 'pointermove' ? -1 : 0,
    buttons: type === 'pointerup' ? 0 : 1, clientX: 10, clientY: 12, pressure: 0.5,
    prevented: 0, preventDefault() { this.prevented++; }, getModifierState: () => false, ...extras };
}

test('only the same synchronous actual Down preserves native browser defaults', async () => {
  const s = setup();
  const down = pointer(s.shell);
  s.shell.onPointer(down);
  strictEqual(s.canvas.draggable, true, 'BASE cancels every real Down before using its Core admission');
  strictEqual(down.prevented, 0);
  strictEqual(s.messages.filter((message) => message.type === 'input').length, 1, 'the real Down is delivered exactly once');
  strictEqual(s.messages.some((message) => message.type === 'data'), false, 'admission must not manufacture a request, payload or ClaimStart');
  s.shell.listen();
  const mouse = pointer(s.shell, 'mousedown');
  s.listeners.get('mousedown')(mouse);
  strictEqual(mouse.prevented, 0, 'the compatibility mouse default belongs to the same confirmed press');
  const move = pointer(s.shell, 'pointermove', { clientX: 30 });
  s.shell.onPointer(move);
  strictEqual(move.prevented, 0);
  s.shell.onPointer(pointer(s.shell, 'pointerup'));
  strictEqual(s.canvas.draggable, false);
  const ended = pointer(s.shell, 'mousedown');
  s.listeners.get('mousedown')(ended);
  strictEqual(ended.prevented, 1);

  for (const options of [{ ready: false }, { wrong: true }, { deferred: true }]) {
    const n = setup(options), event = pointer(n.shell);
    n.shell.onPointer(event);
    strictEqual(n.canvas.draggable, false);
    strictEqual(event.prevented, 1);
    if (options.deferred) {
      n.finish();
      await Promise.resolve(); await Promise.resolve();
      strictEqual(n.canvas.draggable, false, 'a late Worker/Promise result cannot change the finished Down callback');
    }
  }
  for (const extras of [{ pointerType: 'touch' }, { button: 2, buttons: 2 }, { isTrusted: false }]) {
    const n = setup(), event = pointer(n.shell, 'pointerdown', extras);
    n.shell.onPointer(event);
    strictEqual(n.canvas.draggable, false);
    strictEqual(event.prevented, 1);
  }
  for (const stop of ['pointercancel', 'lostpointercapture']) {
    const n = setup(); n.shell.onPointer(pointer(n.shell));
    n.shell.onPointer(pointer(n.shell, stop));
    strictEqual(n.canvas.draggable, false);
  }
  const n = setup(); n.shell.onPointer(pointer(n.shell));
  n.shell.cancelPointers();
  strictEqual(n.canvas.draggable, false, 'window loss retires the exact admission lease');
});
