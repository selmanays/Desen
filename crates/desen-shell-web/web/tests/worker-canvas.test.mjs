// Run: node crates/desen-shell-web/web/tests/worker-canvas.test.mjs
import { deepStrictEqual, strictEqual, rejects } from 'node:assert/strict';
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
      inputs: [{ id: 7n, consumed: true }], schedule: { due: null, vsync: false }, diagnostics: [] };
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
console.log('worker canvas: ownership, direct RGBA, damage, resize, output order, fallback and failure passed');
