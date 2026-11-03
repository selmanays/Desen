// Candidate placement: web/tests/worker-media.test.mjs. Unexecuted.
// The real worker.js/Engine/WorkerEngine run with a bounded fake Wasm ABI.
import { strictEqual, deepStrictEqual } from 'node:assert/strict';
import { encodeOutput } from '../wire.js';
import { WorkerEngine } from '../worker-engine.js';

const memory = { buffer: new ArrayBuffer(8192) }, calls = [];
const id = 0x12345678fedcba98n;
let allocation = 2048, current = null;
const write = (value) => {
  const bytes = encodeOutput(value); new Uint8Array(memory.buffer).set(bytes, 512); return bytes.length;
};
const exports = { memory, desen_create: () => 1, desen_output_ptr: () => 512,
  desen_alloc: (length) => { const ptr = allocation; allocation += length; return ptr; },
  desen_send: () => { throw Error('renderer pixels must never enter the Core message codec'); },
  desen_tick: () => write(current),
  desen_media: (handle, lo, hi, width, height, ptr, length) => {
    calls.push({ id: BigInt(lo) | BigInt(hi) << 32n, pixels: [...new Uint8Array(memory.buffer, ptr, length)] });
    new Uint8Array(memory.buffer).set([1, 2, 3, 255], 4096);
    return write({ type: 'media', frame: { width, height, damage: [{ x: 0, y: 0, width, height }] } });
  },
  desen_pixels_ptr: () => 4096, desen_pixels_len: () => 4,
};
globalThis.fetch = async () => new Response(null, { headers: { 'Content-Type': 'application/wasm' } });
WebAssembly.instantiateStreaming = async () => ({ instance: { exports } });
globalThis.self = {};
await import('../worker.js');
class BrowserWorker {
  constructor() { BrowserWorker.last = this; this.messages = []; }
  postMessage(message, transfer = []) {
    this.messages.push({ type: message.type, transfer: transfer.length });
    const data = structuredClone(message, { transfer });
    self.postMessage = (reply, buffers = []) => {
      const output = structuredClone(reply, { transfer: buffers });
      queueMicrotask(() => this.onmessage({ data: output }));
    };
    queueMicrotask(() => self.onmessage({ data }));
  }
  terminate() { this.terminated = true; }
}
globalThis.Worker = BrowserWorker;
const engine = await WorkerEngine.create('https://fixture.invalid/engine.wasm');
try {
  current = { type: 'tick', frame: null, requests: [{ type: 'media-open', id, kind: 'video',
    source: { kind: 'content', mimeType: 'video/mp4', bytes: new Uint8Array(0) },
    settings: { playing: false, time: null, loop: false, muted: true, volume: 1, rate: 1 } }],
    inputs: [], schedule: { due: 99, vsync: true }, diagnostics: [] };
  const opened = await engine.tick(1);
  strictEqual(typeof opened.requests[0].mediaLease, 'bigint', 'BASE reaches this real missing-renderer-lease assertion');
  const lease = opened.requests[0].mediaLease;
  const source = Uint8Array.of(9, 8, 7, 255);
  const painted = await engine.media(id, lease, 1, 1, source);
  strictEqual(source.byteLength, 0, 'the page relinquishes its owned pixel buffer');
  strictEqual(painted.type, 'media');
  deepStrictEqual([...painted.frame.tiles[0].pixels], [1, 2, 3, 255]);
  deepStrictEqual(calls, [{ id, pixels: [9, 8, 7, 255] }]);
  strictEqual('schedule' in painted, false); strictEqual('requests' in painted, false); strictEqual('inputs' in painted, false);
  current = { ...current, requests: [{ type: 'media-close', id }] };
  await engine.tick(2);
  const removed = await engine.media(id, lease, 1, 1, Uint8Array.of(3, 2, 1, 255));
  strictEqual(removed.frame, null); strictEqual(calls.length, 1, 'removed IDs never reach the raw pixel ABI');
  deepStrictEqual(BrowserWorker.last.messages.map((message) => message.type), ['init', 'tick', 'media-frame', 'tick', 'media-frame']);
  strictEqual(BrowserWorker.last.messages[2].transfer, 1);
} finally { engine.close(); }
strictEqual(BrowserWorker.last.terminated, true);
