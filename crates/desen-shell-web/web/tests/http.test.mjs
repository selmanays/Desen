// The web shell's HTTP transport (web/http.js; spec 09 §5.4, §4.6) with a
// fake fetch, a fake WebSocket and fake timers: what goes out, the head
// timeout, http-cancel, and the response parts in stream order.
// Run: node crates/desen-shell-web/web/tests/http.test.mjs

import { deepStrictEqual, ok, strictEqual } from 'node:assert/strict';

import { decodeMessage, decodeOutput, encodeMessage, encodeOutput } from '../wire.js';
import { HttpTransport, sendable } from '../http.js';

// desen.js reads the page's globals.
globalThis.window = globalThis;
globalThis.innerWidth = 1280;
globalThis.innerHeight = 800;
globalThis.devicePixelRatio = 1;
globalThis.document = { visibilityState: 'visible' };
globalThis.requestAnimationFrame = () => 0;

const { WebShell } = await import('../desen.js');

const utf8 = (text) => new TextEncoder().encode(text);
const text = (bytes) => new TextDecoder().decode(bytes);
// Lets every pending promise settle.
const settle = () => new Promise((resolve) => setImmediate(resolve));

/** Timers that run only when the test advances the clock. */
class FakeClock {
  constructor() {
    this.now = 0;
    this.timers = new Map();
    this.delays = [];
    this.next = 1;
    this.setTimeout = (callback, ms) => {
      const id = this.next++;
      this.delays.push(ms);
      this.timers.set(id, { at: this.now + ms, callback });
      return id;
    };
    this.clearTimeout = (id) => this.timers.delete(id);
  }

  advance(ms) {
    const end = this.now + ms;
    for (;;) {
      let first = null;
      for (const [id, timer] of this.timers) {
        if (timer.at <= end && (first === null || timer.at < first[1].at)) first = [id, timer];
      }
      if (first === null) break;
      this.timers.delete(first[0]);
      this.now = first[1].at;
      first[1].callback();
    }
    this.now = end;
  }
}

/** fetch that waits for the test: each call can resolve with a streamed body. */
class FakeFetch {
  constructor() {
    this.calls = [];
    this.fetch = (url, init) =>
      new Promise((resolve, reject) => {
        const call = { url, init, resolve, reject, aborted: false, body: null };
        init.signal.addEventListener('abort', () => {
          call.aborted = true;
          const error = new DOMException('The operation was aborted.', 'AbortError');
          reject(error);
          try {
            call.body?.error(error);
          } catch {
            // The body had already finished.
          }
        });
        this.calls.push(call);
      });
  }

  /** Answers call `index` with a head; returns the body's controller. */
  head(index, status = 200, headers = [['content-type', 'application/json']]) {
    const call = this.calls[index];
    const body = new ReadableStream({
      start(controller) {
        call.body = controller;
      },
    });
    call.resolve(new Response(body, { status, headers }));
    return call.body;
  }
}

class FakeSocket {
  constructor(url) {
    this.url = url;
    this.sent = [];
    this.closed = null;
    FakeSocket.all.push(this);
  }

  send(data) {
    this.sent.push(data);
  }

  close(code) {
    this.closed = code;
  }
}
FakeSocket.all = [];

function transport(options = {}) {
  const clock = new FakeClock();
  const net = new FakeFetch();
  const parts = [];
  const http = new HttpTransport({
    respond: (id, part) => parts.push([id, part]),
    fetch: net.fetch,
    WebSocket: FakeSocket,
    setTimeout: clock.setTimeout,
    clearTimeout: clock.clearTimeout,
    ...options,
  });
  return { http, clock, net, parts };
}

const GET = {
  type: 'http',
  id: 7n,
  method: 'get',
  url: 'http://127.0.0.1:8787/api/tasks',
  headers: [{ name: 'Accept', value: 'application/json' }],
  body: null,
  credentials: [],
  cookies: false,
  stream: null,
  timeout: 30000,
};

let passed = 0;
async function test(name, body) {
  try {
    await body();
    passed++;
  } catch (error) {
    console.error(`FAIL ${name}`);
    throw error;
  }
}

await test('a GET goes out without credentials or cache and streams head, chunks and end in order', async () => {
  const { http, net, parts } = transport();
  http.send(GET);
  strictEqual(net.calls.length, 1);
  const { url, init } = net.calls[0];
  strictEqual(url, 'http://127.0.0.1:8787/api/tasks');
  strictEqual(init.method, 'GET');
  deepStrictEqual(init.headers, [['Accept', 'application/json']]);
  strictEqual(init.body, undefined);
  strictEqual(init.credentials, 'omit');
  strictEqual(init.cache, 'no-store');
  strictEqual(init.redirect, 'follow');
  const body = net.head(0, 200, [['content-type', 'application/json'], ['x-total', '2']]);
  await settle();
  body.enqueue(utf8('{"data":'));
  body.enqueue(new Uint8Array(0));
  body.enqueue(utf8('[]}'));
  body.close();
  await settle();
  deepStrictEqual(parts, [
    [7n, { type: 'head', status: 200, headers: [{ name: 'content-type', value: 'application/json' }, { name: 'x-total', value: '2' }] }],
    [7n, { type: 'chunk', bytes: utf8('{"data":') }],
    [7n, { type: 'chunk', bytes: utf8('[]}') }],
    [7n, { type: 'end' }],
  ]);
  strictEqual(http.active.size, 0);
});

await test('an error status is a head like any other', async () => {
  const { http, net, parts } = transport();
  http.send({ ...GET, method: 'post', body: { type: 'bytes', bytes: utf8('{"title":"a"}') } });
  strictEqual(net.calls[0].init.method, 'POST');
  deepStrictEqual(net.calls[0].init.body, utf8('{"title":"a"}'));
  net.head(0, 409).close();
  await settle();
  deepStrictEqual(parts.map(([, p]) => p.type), ['head', 'end']);
  strictEqual(parts[0][1].status, 409);
});

await test('cookies: true sends the browser credentials (09 §5.4 item 5)', async () => {
  const { http, net } = transport();
  http.send({ ...GET, cookies: true });
  strictEqual(net.calls[0].init.credentials, 'include');
});

await test('credential slots with a value become headers after the request headers', async () => {
  const credentials = new Map([['token', 'a$&c'], ['team', 't1']]);
  const { http, net } = transport({ credentials });
  http.send({
    ...GET,
    credentials: [
      { slot: 'token', header: 'Authorization', format: 'Bearer {value}' },
      { slot: 'missing', header: 'X-Missing', format: '{value}' },
      { slot: 'team', header: 'X-Team', format: '{value}/{value}' },
    ],
  });
  deepStrictEqual(net.calls[0].init.headers, [
    ['Accept', 'application/json'],
    ['Authorization', 'Bearer a$&c'],
    ['X-Team', 't1/t1'],
  ]);
});

await test('no head within the timeout: the fetch is aborted and one timeout error answers', async () => {
  const { http, clock, net, parts } = transport();
  http.send({ ...GET, timeout: 5000 });
  clock.advance(4999);
  await settle();
  deepStrictEqual(parts, []);
  clock.advance(1);
  await settle();
  strictEqual(net.calls[0].aborted, true);
  deepStrictEqual(parts, [[7n, { type: 'error', reason: 'timeout' }]]);
  // A head that still arrives is not sent.
  net.calls[0].resolve(new Response('late'));
  await settle();
  strictEqual(parts.length, 1);
});

await test('the timeout ends with the head; a stream has no total timeout', async () => {
  const { http, clock, net, parts } = transport();
  http.send({ ...GET, timeout: 100, stream: 'ndjson' });
  const body = net.head(0);
  await settle();
  strictEqual(clock.timers.size, 0, 'the timer is disarmed');
  clock.advance(10_000);
  body.enqueue(utf8('{"a":1}\n'));
  body.close();
  await settle();
  deepStrictEqual(parts.map(([, p]) => p.type), ['head', 'chunk', 'end']);
});

await test('a timeout beyond the largest timer delay is waited out in steps', async () => {
  const { http, clock, parts } = transport();
  const max = 2 ** 31 - 1;
  http.send({ ...GET, timeout: 0xffffffff });
  deepStrictEqual(clock.delays, [max]);
  clock.advance(0xffffffff - 1);
  await settle();
  deepStrictEqual(parts, [], 'not yet');
  deepStrictEqual(clock.delays, [max, max, 1]);
  clock.advance(1);
  await settle();
  deepStrictEqual(parts, [[7n, { type: 'error', reason: 'timeout' }]]);
});

await test('http-cancel before the head aborts the fetch and nothing answers', async () => {
  const { http, clock, net, parts } = transport();
  http.send(GET);
  http.cancel(7n);
  strictEqual(net.calls[0].aborted, true);
  strictEqual(clock.timers.size, 0);
  await settle();
  clock.advance(60_000);
  await settle();
  deepStrictEqual(parts, []);
  // An unknown or finished id is ignored.
  http.cancel(7n);
  http.cancel(99n);
});

await test('http-cancel while the body streams stops it after the parts already sent', async () => {
  const { http, net, parts } = transport();
  http.send(GET);
  const body = net.head(0);
  await settle();
  body.enqueue(utf8('one'));
  await settle();
  http.cancel(7n);
  strictEqual(net.calls[0].aborted, true);
  await settle();
  deepStrictEqual(parts.map(([, p]) => p.type), ['head', 'chunk']);
});

await test('a failed fetch or a broken body is a network error', async () => {
  const { http, net, parts } = transport();
  http.send(GET);
  http.send({ ...GET, id: 8n });
  net.calls[0].reject(new TypeError('Failed to fetch'));
  const body = net.head(1);
  await settle();
  body.enqueue(utf8('x'));
  await settle();
  body.error(new TypeError('network changed'));
  await settle();
  deepStrictEqual(parts, [
    [7n, { type: 'error', reason: 'network' }],
    [8n, { type: 'head', status: 200, headers: [{ name: 'content-type', value: 'application/json' }] }],
    [8n, { type: 'chunk', bytes: utf8('x') }],
    [8n, { type: 'error', reason: 'network' }],
  ]);
});

await test('a multipart body is built with its own boundary and streams held files', async () => {
  const photo = new File([Uint8Array.of(1, 2, 3)], 'photo.png', { type: 'image/png' });
  const files = new Map([[3n, photo]]);
  const { http, net } = transport({ files, random: (bytes) => bytes.fill(0xab) });
  const boundary = `desen-${'ab'.repeat(16)}`;
  http.send({
    ...GET,
    method: 'post',
    url: 'https://api.acme.com/v1/files',
    headers: [{ name: 'content-type', value: 'multipart/form-data' }, { name: 'X-A', value: '1' }],
    body: {
      type: 'multipart',
      parts: [
        { name: 'meta', filename: null, mimeType: 'application/json', content: { type: 'bytes', bytes: utf8('{"n":1}') } },
        {
          name: 'file',
          filename: 'a "b"\r\n.png',
          mimeType: 'image/png',
          content: { type: 'file', file: { reference: 3n, name: 'photo.png', mimeType: 'image/png', size: 3n, bytes: null } },
        },
        {
          name: 'copy',
          filename: 'c.txt',
          mimeType: 'text/plain',
          content: { type: 'file', file: { reference: 4n, name: 'c.txt', mimeType: 'text/plain', size: 2n, bytes: utf8('hi') } },
        },
      ],
    },
  });
  const { init } = net.calls[0];
  deepStrictEqual(init.headers, [['X-A', '1'], ['Content-Type', `multipart/form-data; boundary=${boundary}`]]);
  ok(init.body instanceof Blob);
  const sent = new Uint8Array(await init.body.arrayBuffer());
  const expected = [
    `--${boundary}\r\nContent-Disposition: form-data; name="meta"\r\nContent-Type: application/json\r\n\r\n{"n":1}\r\n`,
    `--${boundary}\r\nContent-Disposition: form-data; name="file"; filename="a %22b%22%0D%0A.png"\r\n`,
    'Content-Type: image/png\r\n\r\n\u0001\u0002\u0003\r\n',
    `--${boundary}\r\nContent-Disposition: form-data; name="copy"; filename="c.txt"\r\nContent-Type: text/plain\r\n\r\nhi\r\n`,
    `--${boundary}--\r\n`,
  ].join('');
  strictEqual(text(sent), expected);
});

await test('a part the shell cannot send is a network error and nothing goes out', async () => {
  const { http, clock, net, parts } = transport();
  const file = { reference: 5n, name: 'x', mimeType: 'text/plain', size: 1n, bytes: null };
  const multipart = (part) => ({ ...GET, method: 'post', body: { type: 'multipart', parts: [part] } });
  // A file the shell does not hold and whose bytes did not cross.
  http.send(multipart({ name: 'f', filename: 'x', mimeType: 'text/plain', content: { type: 'file', file } }));
  // A type that would add a header line to the part.
  const bytes = { type: 'bytes', bytes: utf8('x') };
  http.send({ ...multipart({ name: 'g', filename: null, mimeType: 'text/plain\r\nX-Injected: 1', content: bytes }), id: 8n });
  strictEqual(net.calls.length, 0);
  deepStrictEqual(parts, [[7n, { type: 'error', reason: 'network' }], [8n, { type: 'error', reason: 'network' }]]);
  strictEqual(clock.timers.size, 0);
});

await test('only https, or http to a loopback host, is sent (09 §5.4 item 7)', async () => {
  for (const url of [
    'https://api.acme.com/v1/tasks',
    'HTTPS://API.ACME.COM/x',
    'http://localhost:8787/api',
    'http://127.0.0.1/api',
    'http://[::1]:8787/api',
  ]) {
    strictEqual(sendable(url), true, url);
  }
  for (const url of [
    'http://api.acme.com/v1',
    'http://127.0.0.2/api',
    'http://localhost.acme.com/api',
    'http://app.localhost/api',
    'ftp://127.0.0.1/a',
    'data:application/json,{}',
    'blob:http://127.0.0.1:8001/1',
    'file:///etc/passwd',
    'ws://127.0.0.1:9/ws',
    '/api/tasks',
    '',
  ]) {
    strictEqual(sendable(url), false, url);
  }
  FakeSocket.all = [];
  const { http, clock, net, parts } = transport();
  http.send({ ...GET, url: 'data:application/json,{}' });
  http.send({ ...GET, id: 8n, url: 'http://api.acme.com/live', stream: 'websocket' });
  strictEqual(net.calls.length, 0);
  strictEqual(FakeSocket.all.length, 0);
  strictEqual(clock.timers.size, 0);
  deepStrictEqual(parts, [[7n, { type: 'error', reason: 'network' }], [8n, { type: 'error', reason: 'network' }]]);
});

await test('a WebSocket: handshake head, the body as the first message, chunks and a normal close', async () => {
  FakeSocket.all = [];
  const { http, clock, parts } = transport();
  http.send({ ...GET, url: 'https://api.acme.com/v1/live', stream: 'websocket', body: { type: 'bytes', bytes: utf8('{"room":"é"}') } });
  http.send({ ...GET, id: 8n, url: 'http://localhost:9/ws', stream: 'websocket' });
  const [secure, local] = FakeSocket.all;
  strictEqual(secure.url, 'wss://api.acme.com/v1/live');
  strictEqual(local.url, 'ws://localhost:9/ws');
  secure.onopen({});
  deepStrictEqual(secure.sent, ['{"room":"é"}']);
  secure.onmessage({ data: '{"a":1}' });
  secure.onmessage({ data: Uint8Array.of(7).buffer });
  secure.onclose({ code: 1000, wasClean: true });
  local.onopen({});
  deepStrictEqual(local.sent, [], 'no body, no message');
  local.onclose({ code: 1006, wasClean: false });
  strictEqual(clock.timers.size, 0);
  deepStrictEqual(parts, [
    [7n, { type: 'head', status: 101, headers: [] }],
    [7n, { type: 'chunk', bytes: utf8('{"a":1}') }],
    [7n, { type: 'chunk', bytes: Uint8Array.of(7) }],
    [7n, { type: 'end' }],
    [8n, { type: 'head', status: 101, headers: [] }],
    [8n, { type: 'error', reason: 'network' }],
  ]);
});

await test('a WebSocket times out before its handshake and closes on http-cancel', async () => {
  FakeSocket.all = [];
  const { http, clock, parts } = transport();
  http.send({ ...GET, stream: 'websocket', timeout: 50 });
  http.send({ ...GET, id: 8n, stream: 'websocket' });
  const [slow, cancelled] = FakeSocket.all;
  clock.advance(50);
  strictEqual(slow.closed, 1000);
  slow.onclose({ code: 1006, wasClean: false });
  cancelled.onopen({});
  http.cancel(8n);
  strictEqual(cancelled.closed, 1000);
  cancelled.onmessage({ data: 'late' });
  // Cancelled before its handshake: the body is never sent.
  http.send({ ...GET, id: 9n, stream: 'websocket', body: { type: 'bytes', bytes: utf8('{}') } });
  const early = FakeSocket.all[2];
  http.cancel(9n);
  early.onopen({});
  deepStrictEqual(early.sent, []);
  cancelled.onclose({ code: 1000, wasClean: true });
  deepStrictEqual(parts, [
    [7n, { type: 'error', reason: 'timeout' }],
    [8n, { type: 'head', status: 101, headers: [] }],
  ]);
});

await test('the web shell sends http requests and posts the parts as response messages', async () => {
  const clock = new FakeClock();
  const net = new FakeFetch();
  const sent = [];
  const engine = { send: (message) => void sent.push(decodeMessage(encodeMessage(message))) };
  const panel = { add() {}, note() {} };
  const network = { fetch: net.fetch, setTimeout: clock.setTimeout, clearTimeout: clock.clearTimeout };
  const shell = new WebShell({ engine, canvas: { getContext: () => null }, panel, network });
  shell.launched = true;
  // The requests as the module's tick output carries them.
  const tick = { type: 'tick', frame: null, inputs: [], schedule: { due: null, vsync: false }, diagnostics: [] };
  const requests = (list) => decodeOutput(encodeOutput({ ...tick, requests: list })).requests;
  for (const q of requests([GET, { ...GET, id: 8n, timeout: 10 }])) shell.request(q);
  strictEqual(net.calls.length, 2);
  const body = net.head(0, 201);
  await settle();
  body.enqueue(utf8('{}'));
  body.close();
  await settle();
  for (const q of requests([{ type: 'http-cancel', id: 8n }])) shell.request(q);
  strictEqual(net.calls[1].aborted, true);
  clock.advance(1000);
  await settle();
  deepStrictEqual(
    sent.map((m) => [m.type, m.request, m.part.type]),
    [['response', 7n, 'head'], ['response', 7n, 'chunk'], ['response', 7n, 'end']],
  );
  deepStrictEqual(sent[1].part.bytes, utf8('{}'));
  strictEqual(sent[0].part.status, 201);
});

await test('response parts keep stream order behind a message that waits for async work', async () => {
  const net = new FakeFetch();
  const sent = [];
  const engine = { send: (message) => void sent.push(decodeMessage(encodeMessage(message))) };
  const shell = new WebShell({ engine, canvas: { getContext: () => null }, panel: { add() {}, note() {} }, network: { fetch: net.fetch } });
  shell.launched = true;
  let open;
  const opened = new Promise((resolve) => {
    open = resolve;
  });
  // An opened file is read before its data message goes (desen.js postAsync).
  shell.postAsync(async () => {
    await opened;
    return { type: 'data', request: 3n, part: { type: 'end', value: null } };
  });
  shell.request(GET);
  net.head(0).close();
  await settle();
  deepStrictEqual(sent, [], 'the parts wait behind the data message');
  open();
  await settle();
  deepStrictEqual(sent.map((m) => [m.type, m.part.type]), [['data', 'end'], ['response', 'head'], ['response', 'end']]);
  shell.http.cancel(7n);
});

await test('credential requests store, persist, replace as memory-only and clear host slots', () => {
  const values = new Map();
  const storage = { get length() { return values.size; }, key(i) { return [...values.keys()][i] ?? null; }, getItem(key) { return values.get(key) ?? null; }, setItem(key, value) { values.set(key, value); }, removeItem(key) { values.delete(key); } };
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { value: storage, configurable: true });
  try {
    const http = new HttpTransport({ respond() {} });
    const shell = { http };
    WebShell.prototype.request.call(shell, { type: 'credential-store', slot: 'token', value: 'first', persist: true });
    strictEqual(http.credentials.get('token'), 'first', 'the host must receive the credential update');
    strictEqual(new HttpTransport({ respond() {} }).credentials.get('token'), 'first', 'persistent slot survives a new host store');
    WebShell.prototype.request.call(shell, { type: 'credential-store', slot: 'token', value: 'second', persist: false });
    strictEqual(http.credentials.get('token'), 'second');
    strictEqual(new HttpTransport({ respond() {} }).credentials.get('token'), undefined, 'memory-only replacement removes the old persisted value');
    WebShell.prototype.request.call(shell, { type: 'credential-clear', slots: ['token'] });
    strictEqual(http.credentials.get('token'), undefined);
    strictEqual(storage.length, 0);
  } finally {
    if (descriptor) Object.defineProperty(globalThis, 'localStorage', descriptor);
    else delete globalThis.localStorage;
  }
});

console.log(`http: ${passed} passed`);
