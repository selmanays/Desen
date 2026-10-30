// Run: node crates/desen-shell-web/web/tests/worker.test.mjs
import { deepStrictEqual, strictEqual, ok } from 'node:assert/strict';
import { Worker as NodeWorker } from 'node:worker_threads';
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

globalThis.window = globalThis;
globalThis.innerWidth = 640;
globalThis.innerHeight = 480;
globalThis.devicePixelRatio = 1;
globalThis.document = { visibilityState: 'visible' };
const callbacks = [];
globalThis.requestAnimationFrame = (callback) => callbacks.push(callback);
const { WebShell } = await import('../desen.js');
const settle = async () => { for (let i = 0; i < 12; i++) await Promise.resolve(); };
const deferred = () => {
  let resolve;
  let reject;
  const promise = new Promise((a, b) => { resolve = a; reject = b; });
  return { promise, resolve, reject };
};
const tick = (requests = []) => ({
  type: 'tick', frame: null, requests, inputs: [],
  schedule: { due: null, vsync: false }, diagnostics: [],
});

// A delayed core must preserve file/input order, apply its requests, and
// allow only one frame in flight while later inputs keep arriving.
{
  const browserTimeout = globalThis.setTimeout;
  const browserClearTimeout = globalThis.clearTimeout;
  const timers = new Map();
  let nextTimer = 1;
  globalThis.setTimeout = (callback, delay) => {
    const id = nextTimer++;
    timers.set(id, { callback, delay });
    return id;
  };
  globalThis.clearTimeout = (id) => timers.delete(id);
  const messages = [];
  const ticks = [];
  const notes = [];
  const engine = {
    send(message) { messages.push(message); return Promise.resolve({ type: 'none' }); },
    tick(t) { const next = deferred(); ticks.push({ ...next, t }); return next.promise; },
  };
  const canvas = { style: {}, getContext: () => null };
  const shell = new WebShell({ engine, canvas, panel: { add() {}, note: (text) => notes.push(text) } });
  shell.launched = true;
  const file = deferred();
  shell.postAsync(() => file.promise);
  shell.post({ type: 'input', id: 2n, input: { type: 'select-all' } });
  strictEqual(messages.length, 0);
  file.resolve({ type: 'data', request: 1n, part: { type: 'end', value: [] } });
  await settle();
  deepStrictEqual(messages.map((message) => message.type), ['data', 'input']);
  strictEqual(callbacks.length, 1);
  callbacks.shift()();
  strictEqual(ticks.length, 1);
  shell.post({ type: 'input', id: 3n, input: { type: 'select-all' } });
  await settle();
  strictEqual(callbacks.length, 1, 'one boundary observation while a core frame is unfinished');
  strictEqual(ticks.length, 1, 'no queued core frames behind an unfinished core frame');
  ticks[0].resolve(tick([{ type: 'cursor', kind: 'pointer', image: null }]));
  await settle();
  strictEqual(canvas.style.cursor, 'pointer', 'asynchronous core requests reach the platform');
  strictEqual(callbacks.length, 1, 'inputs during a frame schedule its successor');
  callbacks.shift()();
  strictEqual(ticks.length, 2);
  ticks[1].resolve({ ...tick(), schedule: { due: null, vsync: true } });
  await settle();
  strictEqual(callbacks.length, 1, 'animation schedules its next vsync after the reply');
  callbacks.shift()();
  strictEqual(ticks.length, 3);
  strictEqual(callbacks.length, 1, 'one boundary observation while animation runs');
  ticks[2].resolve({ ...tick(), schedule: { due: performance.timeOrigin + performance.now() - 1, vsync: false } });
  await settle();
  strictEqual(timers.size, 1, 'the core due time reaches the page scheduler');
  const timer = [...timers.values()][0];
  strictEqual(timer.delay, 0);
  timer.callback();
  callbacks.shift()();
  strictEqual(ticks.length, 4);
  ticks[3].resolve(tick());
  await settle();
  strictEqual(callbacks.length, 0);
  strictEqual(timers.size, 0);
  deepStrictEqual(notes, []);
  globalThis.setTimeout = browserTimeout;
  globalThis.clearTimeout = browserClearTimeout;
}

// Run the real worker module on a separate thread. The fake Wasm ABI pins
// transport, damage pixels, cursor bytes and failure without a build step.
class BrowserWorker {
  constructor(script, options) {
    strictEqual(options.type, 'module');
    this.working = deferred();
    this.messages = [];
    this.gate = new Int32Array(new SharedArrayBuffer(4));
    const wire = new URL('../wire.js', import.meta.url).href;
    this.thread = new NodeWorker(`
      const { parentPort, workerData } = await import('node:worker_threads');
      const { encodeOutput, decodeMessage } = await import(${JSON.stringify(wire)});
      const memory = { buffer: new ArrayBuffer(8192) };
      const output = (value) => {
        const bytes = encodeOutput(value);
        new Uint8Array(memory.buffer).set(bytes, 1024);
        return bytes.length;
      };
      const exports = {
        memory, desen_create: () => 1, desen_alloc: () => 2048,
        desen_output_ptr: () => 1024,
        desen_load: (handle, t) => {
          parentPort.postMessage({ test: 'message', message: { type: 'load', t } });
          return output({ type: 'load', hash: new Uint8Array(32), ok: true, reason: null, diagnostics: [] });
        },
        desen_send: (handle, ptr, len) => {
          const message = decodeMessage(new Uint8Array(memory.buffer, ptr, len));
          parentPort.postMessage({ test: 'message', message });
          return output({ type: 'none' });
        },
        desen_tick: (handle, t) => {
          parentPort.postMessage({ test: 'working' });
          Atomics.wait(new Int32Array(workerData), 0, 0);
          for (let i = 0; i < 48; i++) new Uint8Array(memory.buffer)[4096 + i] = i;
          return output({
            type: 'tick', frame: { width: 4, height: 3, damage: [{ x: 1, y: 1, width: 2, height: 2 }] },
            requests: [{ type: 'cursor', kind: 'custom', image: {
              width: 1, height: 1, hotspot: { x: 0, y: 0 }, pixels: Uint8Array.of(1, 2, 3, 255),
            } }],
            inputs: [{ id: 2n, consumed: true, textInput: false, nativeDragReady: false }], schedule: { due: null, vsync: false }, diagnostics: [],
          });
        },
        desen_pixels_ptr: () => 4096, desen_pixels_len: () => 48,
      };
      globalThis.fetch = async () => new Response(null, { headers: { 'Content-Type': 'application/wasm' } });
      WebAssembly.instantiateStreaming = async () => ({ instance: { exports } });
      globalThis.self = { postMessage: (message, transfer) => parentPort.postMessage(message, transfer) };
      await import(${JSON.stringify(script.href)});
      parentPort.on('message', (data) => self.onmessage({ data }));
    `, { eval: true, type: 'module', workerData: this.gate.buffer });
    this.thread.on('message', (data) => {
      if (data.test === 'working') this.working.resolve();
      else if (data.test === 'message') this.messages.push(data.message);
      else this.onmessage?.({ data });
    });
    this.thread.on('error', (error) => this.onerror?.({ message: String(error) }));
    BrowserWorker.last = this;
  }
  postMessage(message) { this.thread.postMessage(message); }
  terminate() { this.thread.terminate(); }
}
globalThis.Worker = BrowserWorker;
const { WorkerEngine } = await import('../worker-engine.js');
const engine = await WorkerEngine.create('https://test.example/engine.wasm');
try {
  strictEqual((await engine.load(1, Uint8Array.of(7))).ok, true);
  await engine.send({ t: 2, type: 'input', id: 2n, input: { type: 'select-all' } });
  let done = false;
  const frame = engine.tick(3).then((out) => { done = true; return out; });
  await BrowserWorker.last.working.promise;
  await new Promise((resolve) => setTimeout(resolve, 0));
  strictEqual(done, false, 'page timers run while the core and renderer are busy');
  const later = engine.send({ t: 4, type: 'environment', update: { windowFocused: false } });
  Atomics.store(BrowserWorker.last.gate, 0, 1);
  Atomics.notify(BrowserWorker.last.gate, 0);
  const [out] = await Promise.all([frame, later]);
  deepStrictEqual(BrowserWorker.last.messages.map(({ type, t }) => [type, t]), [['load', 1], ['input', 2], ['environment', 4]]);
  deepStrictEqual([...out.frame.tiles[0].pixels], [20, 21, 22, 23, 24, 25, 26, 27, 36, 37, 38, 39, 40, 41, 42, 43]);
  deepStrictEqual([...out.requests[0].image.pixels], [1, 2, 3, 255]);
  deepStrictEqual(out.inputs, [{ id: 2n, consumed: true, textInput: false, nativeDragReady: false }]);
  const painted = [];
  globalThis.ImageData = class { constructor(pixels, width, height) { Object.assign(this, { pixels, width, height }); } };
  WebShell.prototype.present.call({
    canvas: { width: 4, height: 3, style: {} },
    context: { putImageData: (...args) => painted.push(args) },
  }, out.frame);
  deepStrictEqual(painted.map(([image, x, y]) => [image.width, image.height, x, y]), [[2, 2, 1, 1]]);
  const failures = await Promise.allSettled([
    engine.send({ t: 5, type: 'unknown' }),
    engine.tick(6),
  ]);
  deepStrictEqual(failures.map((result) => result.status), ['rejected', 'rejected']);
  strictEqual(engine.pending.size, 0);
} finally {
  engine.close();
}

// The gate builds this module before the JavaScript suites. Compare the
// actual core and renderer through both transports on the same input stream.
class WasmWorker {
  constructor(script) {
    this.thread = new NodeWorker(`
      const { parentPort } = await import('node:worker_threads');
      const { readFile } = await import('node:fs/promises');
      globalThis.fetch = async (url) => new Response(await readFile(new URL(url)), {
        headers: { 'Content-Type': 'application/wasm' },
      });
      globalThis.self = { postMessage: (data, transfer) => parentPort.postMessage(data, transfer) };
      await import(${JSON.stringify(script.href)});
      parentPort.on('message', (data) => self.onmessage({ data }));
    `, { eval: true, type: 'module' });
    this.thread.on('message', (data) => this.onmessage?.({ data }));
    this.thread.on('error', (error) => this.onerror?.({ message: String(error) }));
  }
  postMessage(data) { this.thread.postMessage(data); }
  terminate() { this.thread.terminate(); }
}
// Cargo writes its outputs where CARGO_TARGET_DIR points, as for the build named below.
const built = process.env.CARGO_TARGET_DIR
  ? pathToFileURL(`${process.env.CARGO_TARGET_DIR}/`)
  : new URL('../../../../target/', import.meta.url);
const wasm = new URL('wasm32-unknown-unknown/release/desen_shell_web.wasm', built);
const wasmBytes = await readFile(wasm).catch((error) => {
  throw new Error('Build the worker oracle module first: cargo build -p desen-shell-web --target wasm32-unknown-unknown --release', { cause: error });
});
const { Engine } = await import('../engine.js');
const { decodeMessage } = await import('../wire.js');
const direct = new Engine((await WebAssembly.instantiate(wasmBytes, {})).instance);
globalThis.Worker = WasmWorker;
const remote = await WorkerEngine.create(wasm.href);
try {
  const files = {
    'package.dsn': 'desen 1\n\npackage test/worker\n  version: "0.0.0"\n  engine: "1.0"\n  entry: home\n',
    'pages/home.dsn': `page home

thing home
  geometry.size.width: 640
  geometry.size.height: 480
  layout.flow: free
  appearance.fill.color: #FFFFFF
  structure.screen: true

  thing color
    geometry.position.x: 20
    geometry.position.y: 20
    geometry.size.width: 80
    geometry.size.height: 40
    state.local: { $on: boolean = false }
    appearance.fill.color: $on ? #FF0000 : #0000FF
    interaction.pointer.click: set $on = not $on
`,
  };
  const parts = [Buffer.from('DSNPKG1\n')];
  for (const [path, source] of Object.entries(files).sort()) {
    const bytes = Buffer.from(source);
    const length = Buffer.alloc(8);
    length.writeBigUInt64BE(BigInt(bytes.length));
    parts.push(Buffer.from(path + '\0'), length, bytes);
  }
  const archive = new Uint8Array(Buffer.concat(parts));
  const loaded = await remote.load(1000, archive);
  strictEqual(loaded.ok, true);
  deepStrictEqual(loaded, direct.load(1000, archive));
  const fixtures = JSON.parse(await readFile(new URL('./fixtures.json', import.meta.url), 'utf8'));
  const bytes = Uint8Array.from(fixtures.messages.find((entry) => entry.name === 'launch').hex.match(/../g), (byte) => parseInt(byte, 16));
  const launch = decodeMessage(bytes);
  launch.t = 1001;
  launch.environment.viewport = { width: 640, height: 480, safeArea: { top: 0, right: 0, bottom: 0, left: 0 } };
  launch.environment.density = 1;
  deepStrictEqual(await remote.send(launch), direct.send(launch));
  let presented;
  let partialDamage = false;
  let changedFrames = 0;
  for (let i = 0; i < 8; i++) {
    if (i > 0) {
      const message = { t: 1002 + i * 16, type: 'input', id: BigInt(i), input: {
        type: 'pointer', phase: i % 2 ? 'down' : 'up', pointer: 1n, pointerType: 'mouse', button: 'primary',
        buttons: i % 2 ? ['primary'] : [], position: { x: 40, y: 40 }, pressure: 0,
        modifiers: { shift: false, alt: false, ctrl: false, cmd: false },
      } };
      deepStrictEqual(await remote.send(message), direct.send(message));
    }
    const actual = await remote.tick(1003 + i * 16);
    const expected = direct.tick(1003 + i * 16);
    if (actual.frame) {
      const { frame } = actual;
      const tiles = frame.tiles;
      delete frame.tiles;
      if (!presented || presented.length !== frame.width * frame.height * 4) presented = new Uint8ClampedArray(frame.width * frame.height * 4);
      for (const tile of tiles) {
        const row = tile.width * 4;
        for (let y = 0; y < tile.height; y++) {
          presented.set(tile.pixels.subarray(y * row, (y + 1) * row), ((tile.y + y) * frame.width + tile.x) * 4);
        }
        partialDamage ||= tile.width * tile.height < frame.width * frame.height;
      }
      changedFrames++;
      deepStrictEqual(presented, direct.pixels(frame.width, frame.height));
    }
    deepStrictEqual(actual, expected);
  }
  ok(changedFrames > 1 && partialDamage, 'clicks exercise subsequent partial damage');
} finally {
  remote.close();
  direct.x.desen_destroy(direct.handle);
}

console.log('worker: scheduling, off-thread ABI, failure and actual Wasm pixel/output equivalence passed');
