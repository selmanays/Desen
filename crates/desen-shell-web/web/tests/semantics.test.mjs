// The existing public tick entry is intentional: BASE ignores its semantics
// payload and reaches an actual missing-DOM assertion, not an import failure.
import { strictEqual, deepStrictEqual, ok } from 'node:assert/strict';
import test from 'node:test';

class Node {
  constructor(document, tag = null) {
    this.ownerDocument = document; this.tagName = tag?.toUpperCase();
    this.parentNode = null; this.childNodes = []; this.style = {};
    this.attributes = new Map(); this.listeners = new Map(); this.nodeValue = '';
  }
  get children() { return this.childNodes.filter((node) => node.tagName); }
  get nextSibling() { return this.parentNode?.childNodes[this.parentNode.childNodes.indexOf(this) + 1] ?? null; }
  get id() { return this.getAttribute('id') ?? ''; }
  set id(value) { this.setAttribute('id', value); }
  get textContent() { return this.tagName ? this.childNodes.map((node) => node.textContent).join('') : this.nodeValue; }
  set textContent(value) {
    if (!this.tagName) { this.nodeValue = String(value); return; }
    this.replaceChildren(this.ownerDocument.createTextNode(String(value)));
  }
  setAttribute(key, value) { this.attributes.set(key, String(value)); }
  getAttribute(key) { return this.attributes.get(key) ?? null; }
  removeAttribute(key) { this.attributes.delete(key); }
  appendChild(node) { return this.insertBefore(node, null); }
  insertBefore(node, before) {
    if (before !== null && before.parentNode !== this) throw Error('foreign insertion anchor');
    node.remove(); node.parentNode = this;
    this.childNodes.splice(before === null ? this.childNodes.length : this.childNodes.indexOf(before), 0, node);
    return node;
  }
  replaceChildren(...nodes) { for (const node of [...this.childNodes]) node.remove(); for (const node of nodes) this.appendChild(node); }
  remove() {
    if (this.parentNode) this.parentNode.childNodes.splice(this.parentNode.childNodes.indexOf(this), 1);
    this.parentNode = null;
  }
  contains(node) { for (; node; node = node.parentNode) if (node === this) return true; return false; }
  addEventListener(type, fn) { if (!this.listeners.has(type)) this.listeners.set(type, new Set()); this.listeners.get(type).add(fn); }
  removeEventListener(type, fn) { this.listeners.get(type)?.delete(fn); }
  focus() {
    const old = this.ownerDocument.activeElement;
    if (old === this) return;
    this.ownerDocument.activeElement = this;
    if (old) fire(old, 'focusout', { relatedTarget: this });
    fire(this, 'focusin', { relatedTarget: old });
  }
  blur() {
    if (this.ownerDocument.activeElement !== this) return;
    this.ownerDocument.activeElement = null; fire(this, 'focusout', { relatedTarget: null });
  }
  setSelectionRange(start, end) { this.selectionStart = start; this.selectionEnd = end; }
}
class Document {
  constructor() { this.body = new Node(this, 'body'); this.activeElement = null; this.visibilityState = 'visible'; }
  createElement(tag) { return new Node(this, tag); }
  createTextNode(text) { const node = new Node(this); node.nodeValue = text; return node; }
}
function fire(target, type, fields = {}) {
  const path = []; for (let node = target; node; node = node.parentNode) path.push(node);
  const event = { type, target, key: '', code: '', isTrusted: true, defaultPrevented: false,
    preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this.stopped = true; },
    composedPath: () => path, ...fields };
  for (const node of path) { for (const fn of node.listeners.get(type) ?? []) fn(event); if (event.stopped) break; }
  return event;
}
globalThis.window = globalThis;
globalThis.innerWidth = 640; globalThis.innerHeight = 480; globalThis.devicePixelRatio = 2;
globalThis.document = new Document();
globalThis.addEventListener = () => {};
Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { platform: 'MacIntel', userAgent: 'Mozilla/5.0 (Macintosh) AppleWebKit/537.36 Chrome/130.0.0.0 Safari/537.36' } });
const { WebShell } = await import('../desen.js');
const row = (id, change = {}) => ({ id, parent: null, index: 0, role: 'button', name: 'Apply',
  description: '', value: null, states: [], relations: [], actions: ['activate', 'focus'],
  bounds: { x: 80, y: 100, width: 240, height: 64 }, live: null, protected: false, ...change });
function fixture() {
  const doc = new Document(), sent = [], observed = [];
  const canvas = doc.createElement('canvas'); canvas.getContext = () => ({}); doc.body.appendChild(canvas);
  const shell = new WebShell({ engine: { send() {} }, canvas,
    panel: { contains: () => false, hasSelection: () => false, add() {}, note() {} },
    network: { semanticsDocument: doc, assistiveFocus: (id) => observed.push(id) } });
  shell.planTick = () => {}; shell.input = (value) => sent.push(value);
  function tick(add = [], update = [], remove = [], focus = null, announcements = [], density = 2) {
    shell.handleOutput({ type: 'tick', frame: null, requests: [], inputs: [], diagnostics: [],
      schedule: { due: null, vsync: false }, semantics: { add, update, remove, focus, announcements } }, density);
  }
  function find(id) {
    const visit = (node) => node.getAttribute('data-desen-node') === id ? node
      : node.childNodes.map(visit).find(Boolean);
    return visit(doc.body);
  }
  return { doc, sent, observed, shell, tick, find };
}

test('public tick projects exact roles, state, safe identity, order and actual density', () => {
  const f = fixture(), strange = 'root/child" > [x]';
  f.tick([row('root', { role: 'group', name: 'Tools' }), row('second', { parent: 'root', index: 1 }),
    row(strange, { parent: 'root', index: 0, states: [['pressed', 'mixed'], ['level', '3']] })]);
  const child = f.find(strange);
  ok(child, 'the old public tick must reach a real semantic DOM node');
  strictEqual(child.getAttribute('role'), 'button');
  strictEqual(child.getAttribute('aria-label'), 'Apply');
  strictEqual(child.getAttribute('aria-pressed'), 'mixed');
  strictEqual(child.getAttribute('aria-level'), '3');
  ok(/^desen-ax-\d+-\d+$/.test(child.id), 'runtime identity is not a selector or HTML fragment');
  deepStrictEqual([child.style.left, child.style.top, child.style.width, child.style.height], ['40px', '50px', '120px', '32px']);
  strictEqual(f.find('root').children.filter((node) => node.children.some((v) => v.getAttribute('data-desen-node')))[0].children[0], child);
  f.tick([], [], [], null, [], 4);
  strictEqual(child.style.width, '60px', 'retained bounds rescale with the actual window density');
});

test('reparent update escapes a removed ancestor and retains actual DOM identity', () => {
  const f = fixture(); f.tick([row('a'), row('b', { index: 1 }), row('child', { parent: 'a' })]);
  const child = f.find('child'); ok(child, 'Core tick must project the actual child before reparent checks');
  f.tick([], [row('child', { parent: 'b' })], ['a']);
  strictEqual(f.find('child'), child); ok(f.find('b').contains(child)); strictEqual(f.find('a'), undefined);
  f.tick([], [], ['b']); strictEqual(f.find('child'), undefined);
});

test('full updates clear old state and never expose a protected semantic value', () => {
  const f = fixture(); f.tick([row('value', { value: 'shown', states: [['selected', 'true']] })]);
  const element = f.find('value'); ok(element, 'Core tick must project the actual protected-value owner'); strictEqual(element.getAttribute('aria-valuetext'), 'shown');
  f.tick([], [row('value', { protected: true, value: 'secret-must-not-leak', states: [['disabled', 'true']] })]);
  strictEqual(element.getAttribute('aria-valuetext'), null); strictEqual(element.getAttribute('aria-selected'), null);
  strictEqual(element.getAttribute('aria-disabled'), 'true');
  ok(![...element.attributes.values(), element.textContent].join(' ').includes('secret-must-not-leak'));
});

test('relation references follow real nodes and preserve Core winning-name precedence', () => {
  const f = fixture(), relation = [['labelled-by', ['label']], ['controls', ['peer']]];
  f.tick([row('owner', { name: 'Explicit', relations: relation }), row('label', { role: 'static-text', name: 'Related' }), row('peer')]);
  const owner = f.find('owner'); ok(owner, 'Core tick must project the actual relation owner'); strictEqual(owner.getAttribute('aria-labelledby'), null);
  strictEqual(owner.getAttribute('aria-controls'), f.find('peer').id);
  f.tick([], [row('owner', { name: 'Related', nameFromRelation: true, relations: relation })]);
  strictEqual(owner.getAttribute('aria-labelledby'), f.find('label').id);
  f.tick([], [], ['label', 'peer']);
  strictEqual(owner.getAttribute('aria-labelledby'), null); strictEqual(owner.getAttribute('aria-controls'), null);
  strictEqual(owner.getAttribute('aria-label'), 'Related', 'computed Core fallback remains');
});

test('offered actions have one owner and Core focus does not echo as Assist', () => {
  const f = fixture(); f.tick([row('button')], [], [], 'button');
  const element = f.find('button'); ok(element, 'Core tick must project the actual action owner'); strictEqual(f.doc.activeElement, element); deepStrictEqual(f.sent, []);
  fire(element, 'click'); deepStrictEqual(f.sent, [{ type: 'assist', node: 'button', action: 'activate' }]);
  const key = fire(element, 'keydown', { key: 'Enter', code: 'Enter' }); f.shell.onKey(key);
  const repeat = fire(element, 'keydown', { key: 'Enter', code: 'Enter', repeat: true }); f.shell.onKey(repeat);
  const up = fire(element, 'keyup', { key: 'Enter', code: 'Enter' }); f.shell.onKey(up);
  strictEqual(f.sent.filter((input) => input.type === 'assist').length, 1, 'only the native accessibility click is Assist');
  deepStrictEqual(f.sent.filter((input) => input.type === 'key').map(({ key, phase, repeat }) => ({ key, phase, repeat })), [
    { key: 'Enter', phase: 'down', repeat: undefined },
    { key: 'Enter', phase: 'down', repeat: true },
    { key: 'Enter', phase: 'up', repeat: false },
  ], 'hardware repeats and releases retain the normal keyboard stream');
  f.tick([], [row('button', { states: [['disabled', 'true']] })]); fire(element, 'click'); strictEqual(f.sent.length, 4);
  f.tick([], [], [], null); strictEqual(f.doc.activeElement, null);
  deepStrictEqual(f.observed, [], 'programmatic focus projection is not an independent AT cursor input');
});

test('hardware keys on semantic proxies remain ordinary Core keyboard input', () => {
  const f = fixture(); f.tick([row('button')], [], [], 'button');
  const element = f.find('button'); ok(element);
  f.shell.refreshEnvironment = () => {};
  for (const [key, code] of [['Enter', 'Enter'], [' ', 'Space'], ['ArrowUp', 'ArrowUp']]) {
    f.shell.onKey(fire(element, 'keydown', { key, code }));
    f.shell.onKey(fire(element, 'keyup', { key, code }));
  }
  deepStrictEqual(f.sent.map(({ type, key, phase }) => ({ type, key, phase })), [
    { type: 'key', key: 'Enter', phase: 'down' },
    { type: 'key', key: 'Enter', phase: 'up' },
    { type: 'key', key: 'Space', phase: 'down' },
    { type: 'key', key: 'Space', phase: 'up' },
    { type: 'key', key: 'ArrowUp', phase: 'down' },
    { type: 'key', key: 'ArrowUp', phase: 'up' },
  ], 'hardware key modality and Core press/release timing must not become Assist actions');
});

test('custom actions retain authored names and labels without duplicate keyboard handlers', () => {
  const f = fixture(); f.tick([row('row', { customActions: [{ name: 'archive-record', label: 'Archive' }] })]);
  ok(f.find('row'), 'Core tick must project the actual custom-action owner');
  const host = f.find('row').parentNode, button = host.children.flatMap((n) => n.children).find((n) => n.tagName === 'BUTTON');
  ok(button); strictEqual(button.textContent, 'Archive');
  const key = fire(button, 'keydown', { key: 'Enter', code: 'Enter' }); f.shell.onKey(key);
  deepStrictEqual(f.sent, [], 'the real button default owns key activation');
  fire(button, 'click'); deepStrictEqual(f.sent, [{ type: 'assist', node: 'row', action: { invoke: 'archive-record' } }]);
  f.tick([], [row('row', { customActions: [] })]); fire(button, 'click'); strictEqual(f.sent.length, 1);
});

test('actual text session target shares its native input without changing text or IME handlers', () => {
  const f = fixture(); f.tick([row('text', { role: 'textbox', actions: ['focus'], name: 'Title' })]);
  const input = f.doc.createElement('input'), originalParent = f.doc.createElement('div');
  originalParent.appendChild(input); f.doc.body.appendChild(originalParent);
  input.id = 'native-edit'; input.setAttribute('aria-hidden', 'true'); input.style.left = '19px'; input.value = 'edited';
  let ime = 0; input.addEventListener('compositionstart', () => ime++);
  f.shell.textElements = { line: input }; f.shell.configure = () => {}; f.shell.mirror = () => {}; f.shell.placeCaret = () => {};
  const savedDocument = globalThis.document; globalThis.document = f.doc;
  try {
    f.shell.session({ phase: 'open', target: 'text', inputType: 'line', secure: false, reset: false });
    strictEqual(f.find('text'), input); strictEqual(input.value, 'edited'); strictEqual(input.style.left, '19px');
    fire(input, 'click'); fire(input, 'compositionstart'); strictEqual(ime, 1); deepStrictEqual(f.sent, []);
    f.shell.session({ phase: 'close' });
  } finally { globalThis.document = savedDocument; }
  strictEqual(input.parentNode, originalParent); strictEqual(input.id, 'native-edit');
  strictEqual(input.getAttribute('aria-hidden'), 'true'); ok(f.find('text') !== input);
});

test('explicit announcements use stable channels and do not replay from ordinary updates', () => {
  const f = fixture(); f.tick([row('live', { live: { politeness: 'polite', atomic: true, busy: false } })], [], [], null,
    [{ text: 'Ready', politeness: 'polite' }, { text: 'Ready', politeness: 'polite' }]);
  const channels = f.doc.body.children.find((node) => node.children.some((n) => n.getAttribute('aria-live') === 'assertive'));
  ok(channels, 'Core tick must create actual explicit live-announcement channels');
  const polite = channels.children.find((n) => n.getAttribute('aria-live') === 'polite');
  strictEqual(polite.children.length, 2); strictEqual(f.find('live').getAttribute('aria-live'), 'off');
  f.tick([], [row('live')]); strictEqual(polite.children.length, 2);
  f.tick([], [], ['live'], null, [{ text: 'Saved', politeness: 'polite' }]);
  strictEqual(polite.children.length, 1); strictEqual(polite.textContent, 'Saved');
  f.shell.semantics.reset(); strictEqual(channels.parentNode, null);
});

test('load-lifetime reset makes detached actions inert and never reuses projection IDs', () => {
  const f = fixture(); f.tick([row('reused')]); const old = f.find('reused'); ok(old, 'Core tick must project the actual node before lifetime checks'); const id = old.id;
  f.shell.semantics.reset(); fire(old, 'click'); deepStrictEqual(f.sent, []);
  f.tick([row('reused')]); ok(f.find('reused').id !== id); fire(f.find('reused'), 'click'); strictEqual(f.sent.length, 1);
});
