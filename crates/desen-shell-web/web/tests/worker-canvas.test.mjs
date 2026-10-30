// Run: node crates/desen-shell-web/web/tests/worker-canvas.test.mjs
import { deepStrictEqual, strictEqual, rejects } from 'node:assert/strict';
import { Worker as NodeWorker } from 'node:worker_threads';
import { encodeOutput } from '../wire.js';

globalThis.window = globalThis;
globalThis.innerWidth = 3;
globalThis.innerHeight = 2;
globalThis.devicePixelRatio = 2;
globalThis.document = { visibilityState: 'visible' };
globalThis.ImageData = class {
  constructor(pixels, width, height) { Object.assign(this, { pixels, width, height }); }
};
class Offscreen {
  constructor(width, height) { this.width = width; this.height = height; this.uploads = []; }
  set width(value) { this._width = value; this.pixels = null; }
  get width() { return this._width; }
  set height(value) { this._height = value; this.pixels = null; }
  get height() { return this._height; }
  getContext() {
    return { putImageData: (image, x, y, left, top, width, height) => {
      this.uploads.push({ buffer: image.pixels.buffer, left, top, width, height });
      this.pixels ??= new Uint8ClampedArray(this.width * this.height * 4);
      for (let row = top; row < top + height; row++) {
        const start = (row * image.width + left) * 4;
        this.pixels.set(image.pixels.subarray(start, start + width * 4), start);
      }
    } };
  }
}
globalThis.OffscreenCanvas = Offscreen;
const memory = { buffer: new ArrayBuffer(8192) };
let current;
const exports = {
  memory, desen_create: () => 1, desen_output_ptr: () => 1024,
  desen_tick: () => {
    const bytes = encodeOutput(current);
    new Uint8Array(memory.buffer).set(bytes, 1024);
    return bytes.length;
  },
  desen_pixels_ptr: () => 4096,
  desen_pixels_len: () => current.frame.width * current.frame.height * 4,
};
WebAssembly.instantiateStreaming = async () => ({ instance: { exports } });
globalThis.fetch = async () => new Response(null, { headers: { 'Content-Type': 'application/wasm' } });
globalThis.self = {};
await import('../worker.js');
class Worker {
  constructor() { Worker.last = this; this.messages = []; }
  postMessage(data, transfer = []) {
    this.messages.push({ data, transfer });
    self.postMessage = (reply, buffers) => {
      this.lastTransfer = buffers;
      this.onmessage({ data: reply });
    };
    queueMicrotask(() => {
      if (data.type === 'capabilities' && Worker.canvasSupport === false) {
        this.onmessage({ data: { id: data.id, output: { canvas: false } } });
      } else self.onmessage({ data });
    });
  }
  terminate() { this.terminated = true; }
}
globalThis.Worker = Worker;
const { WorkerEngine } = await import('../worker-engine.js');
const { WebShell } = await import('../desen.js');
const offscreen = new Offscreen(1, 1);
let transfers = 0;
const canvas = {
  width: 1, height: 1, style: {},
  transferControlToOffscreen() { transfers++; return offscreen; },
  getContext() { throw new Error('the transferred surface belongs to the worker'); },
};
const engine = await WorkerEngine.create('https://test.example/core.wasm', canvas);
try {
  strictEqual(engine.ownsCanvas, true, 'transfer the visible surface to the worker before acquiring its context');
  strictEqual(transfers, 1);
  deepStrictEqual(Worker.last.messages.find(({ data }) => data.type === 'init').transfer, [offscreen]);
  const shell = new WebShell({ engine, canvas, panel: {} });
  strictEqual(shell.context, null);
  const tick = async (width, height, damage, pixels) => {
    new Uint8Array(memory.buffer).set(pixels, 4096);
    current = { type: 'tick', frame: { width, height, damage }, requests: [],
      inputs: [{ id: 7n, consumed: true, textInput: false, nativeDragReady: false }], schedule: { due: null, vsync: false }, diagnostics: [] };
    return engine.tick(1);
  };
  const pixels = Uint8ClampedArray.from({ length: 24 }, (_, i) => i % 4 === 3 ? 127 : i);
  const full = await tick(3, 2, [{ x: 0, y: 0, width: 3, height: 2 }], pixels);
  deepStrictEqual(full, current, 'pixels no longer cross the message stream; all outputs still do');
  deepStrictEqual(Worker.last.lastTransfer, []);
  deepStrictEqual([...offscreen.pixels], [...pixels]);
  strictEqual(offscreen.uploads[0].buffer, memory.buffer, 'upload directly from the current Wasm view');
  shell.present(full.frame, 2);
  deepStrictEqual([canvas.width, canvas.height], [1, 1], 'main must not resize the transferred backing store');
  deepStrictEqual([canvas.style.width, canvas.style.height], ['auto', 'auto'], 'the worker bitmap supplies its own natural size');
  deepStrictEqual([canvas.style.transformOrigin, canvas.style.transform], ['0 0', 'scale(0.5)'], 'physical DPR maps pixels from the unchanged input origin');
  pixels[0] = 99;
  const partial = await tick(3, 2, [{ x: 0, y: 0, width: 1, height: 1 }], pixels);
  deepStrictEqual([...offscreen.pixels], [...pixels], 'unchanged RGBA pixels survive sparse updates');
  shell.present(partial.frame, 1);
  strictEqual(canvas.style.transform, 'scale(1)', 'a new frame carries its own DPR');
  const resized = pixels.subarray(0, 16);
  const resizedOutput = await tick(2, 2, [{ x: 0, y: 0, width: 2, height: 2 }], resized);
  deepStrictEqual([offscreen.width, offscreen.height, ...offscreen.pixels], [2, 2, ...resized]);
  shell.present(resizedOutput.frame, 1);
  strictEqual(canvas.style.transform, 'scale(1)', 'viewport resize keeps a constant raster scale');
  strictEqual(canvas.style.width, 'auto');
  memory.buffer = new ArrayBuffer(16384);
  await tick(2, 2, [{ x: 0, y: 0, width: 2, height: 2 }], resized);
  strictEqual(offscreen.uploads.at(-1).buffer, memory.buffer, 'memory growth cannot reuse a detached Wasm view');
  await tick(0, 0, [], []);
  strictEqual(offscreen.uploads.length, 4, 'empty frames do not upload');
} finally { engine.close(); }
strictEqual(Worker.last.terminated, true, 'closing the endpoint releases its owning worker');

delete globalThis.OffscreenCanvas;
const fallback = await WorkerEngine.create('https://test.example/core.wasm', canvas);
try {
  strictEqual(fallback.ownsCanvas, false);
  strictEqual(transfers, 1, 'unsupported browsers keep their existing main-thread surface');
  current.frame = { width: 1, height: 1, damage: [{ x: 0, y: 0, width: 1, height: 1 }] };
  const output = await fallback.tick(1);
  deepStrictEqual([...output.frame.tiles[0].pixels], [99, 1, 2, 127]);
  strictEqual(Worker.last.lastTransfer[0], output.frame.tiles[0].pixels.buffer);
} finally { fallback.close(); }

globalThis.OffscreenCanvas = Offscreen;
Worker.canvasSupport = false;
const unsupportedWorker = await WorkerEngine.create('https://test.example/core.wasm', canvas);
strictEqual(unsupportedWorker.ownsCanvas, false, 'worker support must be established before an irreversible visible transfer');
strictEqual(transfers, 1, 'main-thread canvas support alone cannot detach the visible surface');
unsupportedWorker.close();
delete Worker.canvasSupport;
const used = { transferControlToOffscreen() { throw new Error('context already acquired'); } };
const main = await WorkerEngine.create('https://test.example/core.wasm', used);
strictEqual(main.ownsCanvas, false, 'an existing main-thread context keeps tile transport');
main.close();
const invalid = { transferControlToOffscreen: () => ({ getContext: () => null }) };
await rejects(WorkerEngine.create('https://test.example/core.wasm', invalid), /worker canvas has no 2D context/);
strictEqual(Worker.last.terminated, true, 'an unusable transferred context fails explicitly and closes');

// Block a real worker's canvas upload. The page must receive actual core
// decisions while it is blocked, without allowing a later command to overtake it.
{
  const gate = new Int32Array(new SharedArrayBuffer(8));
  const events = [];
  let firstUpload;
  let secondUpload;
  const uploading = new Promise((resolve) => { firstUpload = resolve; });
  const uploaded = new Promise((resolve) => { secondUpload = resolve; });
  const thread = new NodeWorker(`
    const { parentPort, workerData } = await import('node:worker_threads');
    const { encodeOutput } = await import(${JSON.stringify(new URL('../wire.js', import.meta.url).href)});
    const gate = new Int32Array(workerData);
    const memory = { buffer: new ArrayBuffer(8192) };
    let time = 0;
    const output = (value) => {
      const bytes = encodeOutput(value);
      new Uint8Array(memory.buffer).set(bytes, 1024);
      return bytes.length;
    };
    const exports = {
      memory, desen_create: () => 1, desen_alloc: () => 2048, desen_output_ptr: () => 1024,
      desen_send: () => {
        parentPort.postMessage({ test: 'send' });
        return output({ type: 'none' });
      },
      desen_tick: (handle, t) => {
        time = t;
        parentPort.postMessage({ test: 'tick', t });
        new Uint8Array(memory.buffer).set([1, 2, 3, 255], 4096);
        return output({
          type: 'tick', frame: { width: 1, height: 1, damage: [{ x: 0, y: 0, width: 1, height: 1 }] },
          requests: [{ type: 'text-input', phase: 'open', caret: { x: 0, y: 0, width: 1, height: 16 },
            value: '', selection: { start: 0, end: 0 }, preedit: null, inputType: 'line',
            keyboardType: 'text', autocomplete: 'off', secure: false, readonly: false, editable: true, reset: false }],
          inputs: [{ id: 7n, consumed: true, textInput: true, nativeDragReady: false }],
          schedule: { due: null, vsync: false }, diagnostics: [],
        });
      },
      desen_pixels_ptr: () => 4096, desen_pixels_len: () => 4,
    };
    WebAssembly.instantiateStreaming = async () => ({ instance: { exports } });
    globalThis.fetch = async () => new Response(null, { headers: { 'Content-Type': 'application/wasm' } });
    globalThis.ImageData = class {
      constructor(pixels, width, height) { Object.assign(this, { pixels, width, height }); }
    };
    const canvas = { width: 1, height: 1, getContext: () => ({ putImageData: (image) => {
      parentPort.postMessage({ test: 'upload-start', t: time });
      Atomics.wait(gate, 0, 0);
      if (time === 3) throw new Error('canvas upload failed');
      parentPort.postMessage({ test: 'upload-done', t: time, pixels: [...image.pixels] });
      Atomics.add(gate, 1, 1);
    } }) };
    globalThis.self = { postMessage: (data, transfer) => parentPort.postMessage(data, transfer) };
    await import(${JSON.stringify(new URL('../worker.js', import.meta.url).href)});
    parentPort.on('message', (data) => {
      if (data.type === 'init') data.canvas = canvas;
      self.onmessage({ data });
    });
  `, { eval: true, type: 'module', workerData: gate.buffer });
  const endpoint = {
    postMessage: (data, transfer) => thread.postMessage(data, transfer),
    terminate() { this.terminated = true; return thread.terminate(); },
  };
  thread.on('message', (data) => {
    if (data.test) {
      events.push(data);
      if (data.test === 'upload-start' && data.t === 1) firstUpload();
      if (data.test === 'upload-done' && data.t === 2) secondUpload();
    } else endpoint.onmessage({ data });
  });
  thread.on('error', (error) => endpoint.onerror({ message: String(error) }));
  const concurrent = new WorkerEngine(endpoint);
  try {
    await concurrent.command({ type: 'init', wasm: 'https://test.example/core.wasm' });
    let output;
    concurrent.tick(1).then((value) => { output = value; }, () => {});
    await Promise.race([
      uploading,
      concurrent.closed.then((error) => { throw error; }),
    ]);
    strictEqual(output?.type, 'tick', 'completed core decisions reach the page before a blocked canvas upload finishes');
    strictEqual(output.requests[0].phase, 'open');
    deepStrictEqual(output.inputs, [{ id: 7n, consumed: true, textInput: true, nativeDragReady: false }]);
    strictEqual(Atomics.load(gate, 1), 0, 'the receipt did not wait for presentation');
    const later = concurrent.send({ t: 2, type: 'environment', update: { windowFocused: false } });
    const next = concurrent.tick(2);
    Atomics.store(gate, 0, 1);
    Atomics.notify(gate, 0);
    await Promise.all([later, next, uploaded]);
    deepStrictEqual(events.map(({ test, t }) => [test, t]), [
      ['tick', 1], ['upload-start', 1], ['upload-done', 1], ['send', undefined],
      ['tick', 2], ['upload-start', 2], ['upload-done', 2],
    ], 'a reply releases the page while the owning worker finishes its frame before the next command');
    deepStrictEqual(events.filter(({ test }) => test === 'upload-done').map(({ pixels }) => pixels), [
      [1, 2, 3, 255], [1, 2, 3, 255],
    ]);
    const failedFrame = await concurrent.tick(3);
    deepStrictEqual(failedFrame.inputs, output.inputs, 'a completed core reply precedes a later presentation failure');
    const failure = await concurrent.closed;
    strictEqual(failure.message, 'Error: canvas upload failed');
    strictEqual(endpoint.terminated, true, 'an error after the reply still closes the real WorkerEngine endpoint');
    strictEqual(concurrent.pending.size, 0);
    await rejects(concurrent.tick(4), /canvas upload failed/);
  } finally {
    Atomics.store(gate, 0, 1);
    Atomics.notify(gate, 0);
    concurrent.close();
  }
}
console.log('worker canvas: ownership, direct RGBA, damage, resize, early decisions, command order, fallback and failure passed');
