// Ordinary file requests through WebShell's existing request API, without
// a DOM window, a server or a permission prompt.
import { deepStrictEqual, ok, strictEqual } from 'node:assert/strict';
import { test } from 'node:test';
globalThis.window = globalThis;
globalThis.document = { createElement: () => ({ click() {} }) };
const { WebShell } = await import('../desen.js');
const utf8 = (s) => new TextEncoder().encode(s);
const settle = () => new Promise((resolve) => setImmediate(resolve));
function shell() {
  const replies = [];
  const notes = [];
  const s = Object.create(WebShell.prototype);
  Object.assign(s, { launched: true, pendingAsync: 0, outbox: Promise.resolve(), files: new Map(), nextFileRef: 1,
    panel: { note: (message) => notes.push(message) }, data: (request, part) => replies.push({ request, part }),
    deliver: (message) => replies.push(message) });
  return { s, replies, notes };
}
function writer() {
  const events = [];
  return { events, value: { write: async (bytes) => events.push(['write', [...new Uint8Array(await new Blob([bytes]).arrayBuffer())]]),
    close: async () => events.push(['close']), abort: async () => events.push(['abort']) } };
}
function choose(w) {
  window.showSaveFilePicker = async (options) => {
    w.events.push(['choose', options]);
    return { createWritable: async () => w.value };
  };
}
const request = (id, content = utf8('Türkçe'), url = null) => ({ type: 'file-save', id, name: 'notes.dsn', content, url });

test('save waits for the actual writer and picker dismissal is cancelled', async () => {
  const { s, replies } = shell();
  const w = writer(); choose(w);
  await s.saveFile(request(1));
  deepStrictEqual(w.events, [['choose', { suggestedName: 'notes.dsn' }], ['write', [...utf8('Türkçe')]], ['close']]);
  deepStrictEqual(replies, [{ request: 1, part: { type: 'end', value: null } }]);
  window.showSaveFilePicker = async () => { throw new DOMException('cancel', 'AbortError'); };
  await s.saveFile(request(2));
  deepStrictEqual(replies.at(-1), { request: 2, part: { type: 'cancelled' } });
});

test('a browser without an observable picker refuses instead of inventing success', async () => {
  delete window.showSaveFilePicker;
  const { s, replies } = shell();
  // Old link download would report success; the actual capability is absent.
  globalThis.document = { createElement: () => ({ click() {} }) };
  await s.saveFile(request(3));
  strictEqual(replies.length, 1);
  strictEqual(replies[0].part.type, 'error');
  strictEqual(replies[0].part.kind, 'unsupported');
});

test('URL saves stream actual bytes and observable progress without credentials or redirects', async () => {
  const { s, replies } = shell(); const w = writer(); choose(w);
  const calls = [];
  globalThis.fetch = async (url, init) => {
    calls.push({ url, init });
    return new Response(new ReadableStream({ start(controller) { controller.enqueue(utf8('ab')); controller.enqueue(utf8('cd')); controller.close(); } }), { status: 200, headers: { 'content-length': '4' } });
  };
  await s.saveFile(request(4, null, 'https://files.example/a'));
  strictEqual(calls.length, 1);
  deepStrictEqual([calls[0].url, calls[0].init.credentials, calls[0].init.referrerPolicy, calls[0].init.redirect], ['https://files.example/a', 'omit', 'no-referrer', 'error']);
  deepStrictEqual(w.events.filter((event) => event[0] === 'write'), [['write', [...utf8('ab')]], ['write', [...utf8('cd')]]]);
  deepStrictEqual(replies.map((r) => r.part), [
    { type: 'update', value: { record: [['progress', 0.5]] } },
    { type: 'update', value: { record: [['progress', 1]] } },
    { type: 'end', value: null },
  ]);
});

test('decoded and CORS-filtered lengths do not invent download progress', async () => {
  for (const [type, encoding] of [['basic', 'gzip'], ['cors', null], ['cors', 'br']]) {
    const { s, replies } = shell(); const w = writer(); choose(w);
    const response = new Response(utf8('decoded bytes'), { headers: { 'content-length': '3', ...(encoding ? { 'content-encoding': encoding } : {}) } });
    Object.defineProperty(response, 'type', { value: type });
    globalThis.fetch = async () => response;
    await s.saveFile(request(12, null, 'https://files.example/a'));
    deepStrictEqual(replies.map((r) => r.part), [{ type: 'end', value: null }], `${type}/${encoding}`);
    deepStrictEqual(w.events.filter((event) => event[0] === 'write'), [['write', [...utf8('decoded bytes')]]]);
  }
  const { s, replies } = shell(); const w = writer(); choose(w);
  const response = new Response(utf8('ab'), { headers: { 'content-length': '2', 'content-encoding': 'identity' } });
  Object.defineProperty(response, 'type', { value: 'cors' });
  globalThis.fetch = async () => response;
  await s.saveFile(request(13, null, 'https://files.example/a'));
  deepStrictEqual(replies.map((r) => r.part), [{ type: 'update', value: { record: [['progress', 1]] } }, { type: 'end', value: null }]);
});

test('request cancellation aborts a download and ignores its late result', async () => {
  const { s, replies } = shell(); const w = writer(); choose(w);
  let call;
  globalThis.fetch = (url, init) => new Promise((resolve, reject) => { call = { init, resolve }; init.signal.addEventListener('abort', () => reject(new DOMException('cancel', 'AbortError'))); });
  const saving = s.saveFile(request(5, null, 'https://files.example/a'));
  await settle();
  ok(call, 'actual media fetch started');
  s.request({ type: 'request-cancel', id: 5 });
  ok(call.init.signal.aborted);
  call.resolve(new Response(utf8('late')));
  await saving;
  deepStrictEqual(replies, []);
  strictEqual(w.events.filter((event) => event[0] === 'write').length, 0);
});

test('unknown download length produces no made-up progress and write failures are terminal errors', async () => {
  const { s, replies } = shell(); const w = writer(); choose(w);
  globalThis.fetch = async () => new Response(utf8('x'));
  w.value.write = async () => { throw new Error('disk full'); };
  await s.saveFile(request(6, null, 'https://files.example/a'));
  strictEqual(replies.length, 1);
  strictEqual(replies[0].part.type, 'error');
  strictEqual(replies[0].part.kind, 'network');
  ok(replies[0].part.message.includes('disk full'));
});

test('selected-file read failures finish the handle instead of leaving it pending', async () => {
  const { s, replies, notes } = shell(); const events = new Map();
  const picker = { files: [{ name: 'unreadable.dsn', type: 'text/plain', size: 4, arrayBuffer: async () => { throw new Error('cannot read selected file'); } }],
    addEventListener: (name, fn) => events.set(name, fn), click() {} };
  globalThis.document = { createElement: () => picker };
  s.openFiles({ id: 7, multiple: false, accept: ['.dsn', 'text/plain'] });
  deepStrictEqual([picker.type, picker.multiple, picker.accept], ['file', false, '.dsn,text/plain']);
  events.get('change')();
  await s.outbox;
  strictEqual(replies.length, 1);
  strictEqual(replies[0].part.type, 'error');
  strictEqual(replies[0].part.kind, 'network');
  deepStrictEqual(notes, []);
});

test('a cancelled chooser ignores a late selection without reading it', async () => {
  const { s, replies } = shell(); const events = new Map();
  let reads = 0;
  const picker = { files: [{ name: 'late.dsn', type: '', size: 4, arrayBuffer: async () => { reads++; return utf8('late').buffer; } }],
    addEventListener: (name, fn) => events.set(name, fn), click() {} };
  globalThis.document = { createElement: () => picker };
  s.openFiles({ id: 8, multiple: false, accept: [] });
  s.request({ type: 'request-cancel', id: 8 });
  events.get('change')(); events.get('cancel')();
  await s.outbox;
  strictEqual(reads, 0);
  deepStrictEqual(replies, []);
});

test('selected files preserve actual unknown MIME and byte length', async () => {
  const { s } = shell(); const bytes = utf8('binary');
  const actual = { name: 'blob', type: '', size: bytes.length, arrayBuffer: async () => bytes.buffer };
  const record = await s.fileRecord(actual);
  strictEqual(record.mimeType, '');
  strictEqual(record.size, BigInt(bytes.length));
  deepStrictEqual([...record.bytes], [...bytes]);
});
