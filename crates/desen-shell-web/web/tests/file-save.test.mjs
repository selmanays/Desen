// Run: node crates/desen-shell-web/web/tests/file-save.test.mjs
import { test } from 'node:test';
import { deepStrictEqual, strictEqual, ok } from 'node:assert/strict';

globalThis.window = globalThis;
globalThis.innerWidth = 640;
globalThis.innerHeight = 480;
globalThis.devicePixelRatio = 1;
globalThis.requestAnimationFrame = () => 0;
Object.defineProperty(globalThis, 'navigator', { value: { platform: 'MacIntel', userAgent: 'test' }, configurable: true });
const anchors = [];
globalThis.document = { createElement() {
  const anchor = { click() { anchors.push({ name: this.download, url: this.href }); } };
  return anchor;
} };
const { WebShell } = await import('../desen.js');
const settle = async () => { for (let i = 0; i < 40; i++) await Promise.resolve(); };

function shell(network = {}) {
  const replies = [];
  const value = new WebShell({
    engine: { send: async () => ({ type: 'none' }) },
    canvas: { getContext: () => null }, panel: { note() {} }, network,
  });
  value.data = (request, part) => replies.push({ request, part });
  return { value, replies };
}

test('binary content saves to the selected file and picker dismissal is cancelled', async () => {
  const written = [];
  let closed = 0;
  let suggested;
  globalThis.showSaveFilePicker = async (options) => {
    suggested = options.suggestedName;
    return { createWritable: async () => ({
      write: async (bytes) => written.push(Array.from(bytes)), close: async () => { closed++; }, abort: async () => {},
    }) };
  };
  const { value, replies } = shell();
  value.request({ type: 'file-save', id: 1n, name: 'project.zip', content: new Uint8Array([80, 75, 255, 0]), url: null });
  await settle();
  strictEqual(suggested, 'project.zip');
  deepStrictEqual(written, [[80, 75, 255, 0]]);
  strictEqual(closed, 1);
  deepStrictEqual(replies, [{ request: 1n, part: { type: 'end', value: null } }]);
  globalThis.showSaveFilePicker = async () => { throw new DOMException('dismissed', 'AbortError'); };
  const dismissed = shell();
  dismissed.value.request({ type: 'file-save', id: 2n, name: 'project.zip', content: new Uint8Array([1]), url: null });
  await settle();
  deepStrictEqual(dismissed.replies, [{ request: 2n, part: { type: 'cancelled' } }]);
  delete globalThis.showSaveFilePicker;
});

test('URL saves fetch bytes without credentials or referrer and report progress before completion', async () => {
  delete globalThis.showSaveFilePicker;
  let call;
  let answer;
  let body;
  const { value, replies } = shell({ fetch: (url, options) => {
    call = { url, options };
    return new Promise((resolve) => { answer = resolve; });
  } });
  const blobs = [];
  const original = URL.createObjectURL;
  URL.createObjectURL = (blob) => { blobs.push(blob); return 'blob:test-download'; };
  try {
    const before = anchors.length;
    value.request({ type: 'file-save', id: 3n, name: 'project.zip', content: null, url: 'https://cdn.example.test/export' });
    strictEqual(call?.url, 'https://cdn.example.test/export');
    strictEqual(call.options.credentials, 'omit');
    strictEqual(call.options.referrerPolicy, 'no-referrer');
    strictEqual(call.options.redirect, 'error');
    strictEqual(anchors.length, before);
    const stream = new ReadableStream({ start(controller) { body = controller; } });
    answer(new Response(stream, { headers: { 'content-length': '4' } }));
    await settle();
    body.enqueue(new Uint8Array([80, 75]));
    await settle();
    deepStrictEqual(replies.at(-1), { request: 3n, part: { type: 'update', value: { record: [['progress', 0.5]] } } });
    strictEqual(anchors.length, before);
    body.enqueue(new Uint8Array([255, 0]));
    body.close();
    await settle();
    deepStrictEqual(Array.from(new Uint8Array(await blobs[0].arrayBuffer())), [80, 75, 255, 0]);
    deepStrictEqual(anchors.at(-1), { name: 'project.zip', url: 'blob:test-download' });
    deepStrictEqual(replies.at(-1), { request: 3n, part: { type: 'end', value: null } });
  } finally {
    URL.createObjectURL = original;
  }
});

test('cancel aborts an in-flight save and HTTP failures never report success', async () => {
  delete globalThis.showSaveFilePicker;
  let signal;
  let reject;
  const cancelled = shell({ fetch: (_url, options) => {
    signal = options.signal;
    return new Promise((_resolve, fail) => { reject = fail; });
  } });
  cancelled.value.request({ type: 'file-save', id: 4n, name: 'project.zip', content: null, url: 'https://cdn.example.test/export' });
  ok(signal);
  cancelled.value.request({ type: 'request-cancel', id: 4n });
  strictEqual(signal.aborted, true);
  reject(new DOMException('cancelled', 'AbortError'));
  await settle();
  deepStrictEqual(cancelled.replies, []);
  const failed = shell({ fetch: async () => new Response('missing', { status: 404 }) });
  failed.value.request({ type: 'file-save', id: 5n, name: 'project.zip', content: null, url: 'https://cdn.example.test/missing' });
  await settle();
  strictEqual(failed.replies.length, 1);
  strictEqual(failed.replies[0].part.type, 'error');
  strictEqual(failed.replies[0].part.kind, 'network');
  failed.value.request({ type: 'file-save', id: 6n, name: 'project.zip', content: null, url: 'http://example.test/export' });
  await settle();
  strictEqual(failed.replies.at(-1).part.kind, 'denied');
});

test('loopback downloads use the same credential-free policy while public HTTP stays denied', async () => {
  delete globalThis.showSaveFilePicker;
  for (const url of ['http://127.0.0.1:8000/export', 'http://localhost:8000/export', 'http://[::1]:8000/export']) {
    let call;
    const { value, replies } = shell({ fetch: async (source, options) => {
      call = { source, options };
      return new Response(new Uint8Array([80, 75]));
    } });
    value.request({ type: 'file-save', id: 7n, name: 'project.zip', content: null, url });
    await settle();
    strictEqual(call?.source, url);
    strictEqual(call.options.credentials, 'omit');
    strictEqual(call.options.referrerPolicy, 'no-referrer');
    strictEqual(call.options.redirect, 'error');
    deepStrictEqual(replies.at(-1), { request: 7n, part: { type: 'end', value: null } });
  }
  for (const url of ['http://example.test/export', 'http://localhost.evil/export', 'http://127.0.0.1.evil/export', 'http://user@localhost/export', 'http://@localhost/export', 'https://user@example.test/export', 'https://@example.test/export', 'file:///tmp/export']) {
    let fetched = false;
    const { value, replies } = shell({ fetch: async () => { fetched = true; return new Response('unexpected'); } });
    value.request({ type: 'file-save', id: 8n, name: 'project.zip', content: null, url });
    await settle();
    strictEqual(fetched, false, url);
    strictEqual(replies.at(-1).part.kind, 'denied', url);
  }
});
