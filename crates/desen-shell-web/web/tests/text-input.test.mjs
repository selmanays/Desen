// Run: node crates/desen-shell-web/web/tests/text-input.test.mjs
import { deepStrictEqual, strictEqual } from 'node:assert/strict';
import test from 'node:test';

// The DOM model supplies the observed mousedown default; it does not model
// native keyboard appearance. The Safari trace establishes that separately.
class Element extends EventTarget {
  constructor(tag) {
    super();
    this.tagName = tag.toUpperCase();
    this.style = {};
    this.value = '';
    this.focuses = 0;
    this.blurs = 0;
    this.captures = new Set();
  }
  setAttribute() {}
  append() {}
  dispatchEvent(event) {
    super.dispatchEvent(event);
    if (event.bubbles) {
      Object.defineProperty(event, 'target', { configurable: true, value: this });
      EventTarget.prototype.dispatchEvent.call(document, event);
      EventTarget.prototype.dispatchEvent.call(window, event);
    }
    return !event.defaultPrevented;
  }
  focus() { this.focuses++; document.activeElement = this; }
  blur() {
    this.blurs++;
    if (document.activeElement === this) document.activeElement = null;
  }
  setSelectionRange(start, end) { this.selectionStart = start; this.selectionEnd = end; }
  setPointerCapture(id) { this.captures.add(id); }
  hasPointerCapture(id) { return this.captures.has(id); }
}

const browser = new EventTarget();
Object.assign(browser, {
  history: { state: null, replaceState(state) { this.state = state; } },
  location: new URL('http://127.0.0.1:8000/'),
  crypto: { randomUUID: () => 'text-input-regression' },
  matchMedia: () => ({ addEventListener() {} }),
});
globalThis.window = browser;
globalThis.document = Object.assign(new EventTarget(), {
  activeElement: null,
  body: new Element('body'),
  createElement: (tag) => new Element(tag),
});
Object.defineProperty(globalThis, 'navigator', { configurable: true, value: {} });
const { WebShell } = await import('../desen.js');
const { OutgoingDrag } = await import('../outgoing-drag.js');
const { SemanticsDOM } = await import('../semantics.js');

test('platform selectionchange moves the active text caret and range in code points', () => {
  const s = shell();
  const session = {
    phase: 'open', caret: { x: 20, y: 30, width: 2, height: 18 },
    value: 'a😀bc', selection: { start: 0, end: 0 }, preedit: null,
    inputType: 'line', keyboardType: 'default', autocomplete: null,
    secure: false, readonly: false, editable: true, reset: false,
  };
  s.session(session);
  const input = s.textElements.line;
  input.setSelectionRange(3, 3);
  document.dispatchEvent(new Event('selectionchange'));
  deepStrictEqual(s.sent, [{ type: 'select', range: { start: 2, end: 2 } }]);
  s.session({ ...session, phase: 'update', selection: { start: 2, end: 2 } });
  document.dispatchEvent(new Event('selectionchange'));
  strictEqual(s.sent.length, 1, 'mirroring the core caret must not echo a platform gesture');
  input.setSelectionRange(1, 4);
  document.dispatchEvent(new Event('selectionchange'));
  deepStrictEqual(s.sent[1], { type: 'select', range: { start: 1, end: 3 } });
  s.text.composing = true;
  input.setSelectionRange(0, 0);
  document.dispatchEvent(new Event('selectionchange'));
  strictEqual(s.sent.length, 2, 'IME selection stays in the composition protocol');
  s.text.composing = false;
  s.canvas.focus();
  document.dispatchEvent(new Event('selectionchange'));
  strictEqual(s.sent.length, 2, 'selection elsewhere must not change the text session');
});

function shell() {
  const s = Object.create(WebShell.prototype);
  Object.assign(s, {
    canvas: new Element('canvas'),
    panel: { contains: () => false, hasSelection: () => false, add() {} },
    basePath: '/',
    zoom: 1,
    touches: new Map(),
    capturedPointers: new Map(),
    touchPinch: null,
    touchRelease: null,
    textActivation: null,
    zoomCandidates: new Map(),
    text: null,
    sent: [],
    keysDown: new Map(),
    refreshEnvironment() {},
    observeSize() {},
    planTick() {},
    input(value) { this.sent.push(value); return this.sent.length; },
  });
  s.files = new Map();
  s.semantics = new SemanticsDOM({ document, send: (node, action) => s.input({ type: 'assist', node, action }) });
  s.outgoingDrag = new OutgoingDrag({ files: s.files, respond: (id, part) => s.data(id, part) });
  s.createTextElements();
  s.listen();
  return s;
}

function pointer(canvas, type, pointerType, pointerId = 7) {
  const event = new Event(type, { cancelable: true, bubbles: true });
  Object.assign(event, {
    pointerId, pointerType, button: type === 'pointermove' ? -1 : 0,
    buttons: type === 'pointerdown' ? 1 : 0,
    clientX: 20, clientY: 30, pressure: 1,
    shiftKey: false, altKey: false, ctrlKey: false, metaKey: false,
  });
  canvas.dispatchEvent(event);
  return event;
}

function mouseDown(target) {
  const event = new Event('mousedown', { cancelable: true, bubbles: true });
  target.dispatchEvent(event);
  if (!event.defaultPrevented) target.focus();
  return event;
}

test('a delayed native mouse default preserves the core text session and normal pointer routing', () => {
  const s = shell();
  s.canvas.focus();
  strictEqual(pointer(s.canvas, 'pointerdown', 'touch').defaultPrevented, true);
  strictEqual(pointer(s.canvas, 'pointerup', 'touch').defaultPrevented, true);
  // The real Worker opens the text session before Safari delivers its delayed
  // compatibility mousedown. It is not a second core pointer input.
  const session = {
    phase: 'open', caret: { x: 20, y: 30, width: 2, height: 18 },
    value: '', selection: { start: 0, end: 0 }, preedit: null,
    inputType: 'line', keyboardType: 'default', autocomplete: null,
    secure: false, readonly: false, editable: true, reset: false,
  };
  s.session(session);
  const input = s.textElements.line;
  strictEqual(document.activeElement, input);
  const sent = [...s.sent];
  mouseDown(s.canvas);
  strictEqual(document.activeElement, input, 'the delayed canvas mousedown must not steal the input focus');
  s.canvas.dispatchEvent(new Event('mouseup', { cancelable: true, bubbles: true }));
  s.canvas.dispatchEvent(new Event('click', { cancelable: true, bubbles: true }));
  strictEqual(s.text.session, session, 'browser compatibility events do not close the core session');
  deepStrictEqual(s.sent, sent, 'compatibility mouse events do not duplicate the core pointer stream');

  // A core close must still end native editing and return focus to the canvas.
  s.session({ ...session, phase: 'close' });
  strictEqual(s.text, null);
  strictEqual(input.blurs, 1);
  strictEqual(document.activeElement, s.canvas);

  // Cancellation is local to the canvas; ordinary HTML controls keep their
  // native focus behavior, including the shell's text sinks.
  for (const target of [new Element('button'), new Element('input'), s.textElements.multiline]) {
    strictEqual(mouseDown(target).defaultPrevented, false);
    strictEqual(document.activeElement, target);
  }
  deepStrictEqual(s.sent, sent);

  // Desktop mouse pointer input still reaches the core once per phase even
  // though its following native mousedown does not decide browser focus.
  pointer(s.canvas, 'pointerdown', 'mouse');
  mouseDown(s.canvas);
  pointer(s.canvas, 'pointerup', 'mouse');
  deepStrictEqual(s.sent.slice(sent.length).map(({ type, pointerType, phase }) => [type, pointerType, phase]),
    [['pointer', 'mouse', 'down'], ['pointer', 'mouse', 'up']]);
  strictEqual(document.activeElement, s.canvas);
});

test('only a confirmed current touch release renews native text focus once', () => {
  const s = shell();
  const session = {
    phase: 'open', caret: { x: 20, y: 30, width: 2, height: 18 },
    value: '', selection: { start: 0, end: 0 }, preedit: null,
    inputType: 'line', keyboardType: 'default', autocomplete: null,
    secure: false, readonly: false, editable: true, reset: false,
  };
  s.session(session);
  const input = s.textElements.line;
  const tap = () => {
    pointer(s.canvas, 'pointerdown', 'touch');
    pointer(s.canvas, 'pointerup', 'touch');
    return s.sent.length;
  };
  const receipt = (id, textInput) => s.handleOutput({
    type: 'tick', frame: null, requests: [],
    inputs: [{ id: BigInt(id), consumed: true, textInput }],
    schedule: { due: null, vsync: false }, diagnostics: [],
  });
  const noRenewal = (message) => {
    const before = s.text?.element.focuses;
    mouseDown(s.canvas);
    strictEqual(s.text?.element.focuses, before, message);
  };

  // This tap keeps the same core session and emits no new session request.
  // Its confirmed result must still renew focus inside the native mouse event.
  const first = tap();
  receipt(first, true);
  pointer(s.canvas, 'pointerleave', 'touch');
  const before = input.focuses;
  const sent = [...s.sent];
  mouseDown(s.canvas);
  strictEqual(input.focuses, before + 1, 'an unchanged text session still renews focus after its confirmed tap');
  strictEqual(document.activeElement, input);
  deepStrictEqual(s.sent, sent, 'renewing browser focus adds no core input');
  noRenewal('one native event consumes the confirmed activation');

  receipt(tap(), true);
  const outside = new Element('input');
  mouseDown(outside);
  noRenewal('a native control that took focus must not lose it to an old activation');
  strictEqual(document.activeElement, outside);

  receipt(tap(), true);
  window.dispatchEvent(new Event('blur'));
  noRenewal('window blur invalidates a confirmed release before its native event');

  const pending = tap();
  noRenewal('a pending Worker result cannot authorize focus renewal');
  receipt(pending, true);
  noRenewal('a result arriving after the native event cannot authorize a later mouse event');
  receipt(tap(), false);
  noRenewal('a negative text-input result cannot authorize focus renewal');
  receipt(tap() + 100, true);
  noRenewal('a result for another input cannot authorize focus renewal');

  for (const phase of ['pointercancel', 'pointermove', 'pointerdown']) {
    receipt(tap(), true);
    pointer(s.canvas, phase, 'touch');
    noRenewal(`${phase} invalidates the previous release`);
    pointer(s.canvas, 'pointercancel', 'touch');
  }

  // A new contact sequence, including a second finger, cannot use the result
  // of the earlier release even if that result arrives afterwards.
  const old = tap();
  pointer(s.canvas, 'pointerdown', 'touch');
  pointer(s.canvas, 'pointerdown', 'touch', 8);
  receipt(old, true);
  noRenewal('a late result cannot authorize a newer multiple-contact sequence');
  pointer(s.canvas, 'pointercancel', 'touch');
  pointer(s.canvas, 'pointercancel', 'touch', 8);

  receipt(tap(), true);
  s.session({ ...session, phase: 'update' });
  noRenewal('a session update invalidates an earlier activation even on the same DOM input');

  receipt(tap(), true);
  s.session({ ...session, inputType: 'multiline' });
  const lineFocuses = input.focuses;
  noRenewal('changing the session element invalidates an earlier activation');
  strictEqual(input.focuses, lineFocuses, 'a stale activation never revives the old element');

  s.session({ ...session, readonly: true });
  receipt(tap(), true);
  noRenewal('a readonly native input cannot authorize keyboard activation');

  s.session(session);
  receipt(tap(), true);
  s.session({ ...session, phase: 'close' });
  const closed = input.focuses;
  mouseDown(s.canvas);
  strictEqual(input.focuses, closed, 'a close cannot revive the old input');
  strictEqual(s.text, null);
  strictEqual(document.activeElement, s.canvas);
});
