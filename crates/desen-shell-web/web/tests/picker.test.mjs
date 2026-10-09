// Run: node crates/desen-shell-web/web/tests/picker.test.mjs
import { deepStrictEqual, strictEqual, match } from 'node:assert/strict';

globalThis.window = globalThis;
globalThis.innerWidth = 640;
globalThis.innerHeight = 480;
globalThis.devicePixelRatio = 1;
globalThis.requestAnimationFrame = () => 1;
Object.defineProperty(globalThis, 'navigator', { value: { platform: 'MacIntel', userAgent: 'test' }, configurable: true });
const pickers = [];
globalThis.document = {
  createElement() {
    const listeners = new Map();
    const picker = {
      webkitdirectory: false, files: [],
      addEventListener(name, listener) { listeners.set(name, listener); },
      click() {},
      emit(name) { listeners.get(name)?.(); },
    };
    pickers.push(picker);
    return picker;
  },
};
const { WebShell } = await import('../desen.js');
const messages = [];
const shell = new WebShell({
  engine: { send(message) { messages.push(message); return Promise.resolve({ type: 'none' }); } },
  canvas: { getContext: () => null },
  panel: { note() {} },
});
shell.launched = true;
const settle = async () => { for (let i = 0; i < 40; i++) await Promise.resolve(); };
const file = (path, text) => {
  const bytes = new TextEncoder().encode(text);
  return {
    name: path.split('/').at(-1), webkitRelativePath: path, size: bytes.length, type: '',
    arrayBuffer: async () => bytes.buffer,
  };
};

shell.request({ type: 'directory-open', id: 1n });
let picker = pickers.at(-1);
strictEqual(picker.webkitdirectory, true);
picker.files = [file('design/pages/home.dsn', 'page home\n'), file('design/package.dsn', 'manifest')];
picker.emit('change');
await settle();
let reply = messages.at(-1);
strictEqual(reply.request, 1n);
strictEqual(reply.part.type, 'end');
deepStrictEqual(reply.part.value.record.map(([path]) => path), ['package.dsn', 'pages/home.dsn']);
strictEqual(reply.part.value.record[1][1].file.name, 'home.dsn');
deepStrictEqual(Array.from(reply.part.value.record[1][1].file.bytes), Array.from(new TextEncoder().encode('page home\n')));
picker.emit('cancel');
await settle();
strictEqual(messages.at(-1), reply, 'the picker has only one terminal reply');

shell.openDirectory({ id: 2n });
picker = pickers.at(-1);
picker.files = [];
picker.emit('change');
await settle();
deepStrictEqual(messages.at(-1).part, { type: 'end', value: { record: [] } });

shell.openDirectory({ id: 3n });
picker = pickers.at(-1);
shell.openDirectory({ id: 4n });
await settle();
strictEqual(messages.at(-1).part.kind, 'denied');
picker.emit('cancel');
await settle();
deepStrictEqual(messages.at(-1).part, { type: 'cancelled' });

shell.openDirectory({ id: 5n });
picker = pickers.at(-1);
picker.files = [{ ...file('design/large.dsn', ''), size: 16 * 1024 * 1024 + 1 }];
picker.emit('change');
await settle();
strictEqual(messages.at(-1).part.kind, 'network');
match(messages.at(-1).part.message, /larger/);

shell.openDirectory({ id: 6n });
picker = pickers.at(-1);
picker.files = [{ ...file('design/unreadable.dsn', ''), arrayBuffer: async () => { throw new Error('unreadable'); } }];
picker.emit('change');
await settle();
strictEqual(messages.at(-1).part.kind, 'network');
match(messages.at(-1).part.message, /unreadable/);

shell.openDirectory({ id: 7n });
picker = pickers.at(-1);
picker.files = [file('design/same.dsn', 'first'), file('design/same.dsn', 'second')];
picker.emit('change');
await settle();
strictEqual(messages.at(-1).part.kind, 'network');
match(messages.at(-1).part.message, /repeats/);

shell.openFiles({ id: 8n, multiple: true, accept: ['.dsn'] });
picker = pickers.at(-1);
strictEqual(picker.multiple, true);
strictEqual(picker.accept, '.dsn');
picker.files = [file('selected.dsn', 'file content')];
picker.emit('change');
await settle();
strictEqual(messages.at(-1).part.value[0].file.name, 'selected.dsn');

shell.openDirectory({ id: 9n });
picker = pickers.at(-1);
picker.files = [file('design/cafe\u0301.dsn', 'first'), file('design/caf\u00e9.dsn', 'second')];
picker.emit('change');
await settle();
strictEqual(messages.at(-1).part.kind, 'network');
match(messages.at(-1).part.message, /repeats/);

shell.openDirectory({ id: 10n });
picker = pickers.at(-1);
picker.files = [file('design/\ud83d\ude00.dsn', ''), file('design/\ue000.dsn', ''), file('design/cafe\u0301.dsn', '')];
picker.emit('change');
await settle();
deepStrictEqual(messages.at(-1).part.value.record.map(([path]) => path), ['caf\u00e9.dsn', '\ue000.dsn', '\ud83d\ude00.dsn']);

shell.openDirectory({ id: 11n });
picker = pickers.at(-1);
picker.files = [{ ...file('design/large.dsn', ''), size: 16 * 1024 * 1024 }];
picker.emit('change');
await settle();
strictEqual(messages.at(-1).part.kind, 'network', 'relative path bytes count toward the response limit');
console.log('picker: ok');
