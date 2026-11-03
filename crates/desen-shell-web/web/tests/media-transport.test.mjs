// Candidate placement: web/tests/media-transport.test.mjs. Unexecuted.
// Imports only pre-existing public modules, so BASE reaches real assertions.
import { strictEqual, deepStrictEqual, ok } from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
const sourceBytes = readFileSync(new URL('../../../desen-shell/tests/fixtures/media-h264.mp4', import.meta.url));
import { Engine } from '../engine.js';
import { encodeOutput } from '../wire.js';

globalThis.window = globalThis;
globalThis.innerWidth = 10; globalThis.innerHeight = 10; globalThis.devicePixelRatio = 2;
globalThis.addEventListener = () => {};
globalThis.document = { visibilityState: 'visible' };
globalThis.ImageData = class {
  constructor(pixels, width, height) { Object.assign(this, { pixels, width, height }); }
};
const { WebShell } = await import('../desen.js');
const flush = async () => { for (let i = 0; i < 24; i++) await Promise.resolve(); };
const deferred = () => {
  let resolve, reject; const promise = new Promise((a, b) => { resolve = a; reject = b; });
  return { promise, resolve, reject };
};
const settings = { playing: false, time: null, loop: false, muted: true, volume: 1, rate: 1 };
const open = (id = 0xfedcba9876543210n) => ({ type: 'media-open', id, kind: 'video',
  source: { kind: 'content', mimeType: 'video/mp4', bytes: sourceBytes }, settings });
const frame = () => ({ width: 1, height: 1, damage: [{ x: 0, y: 0, width: 1, height: 1 }],
  tiles: [{ x: 0, y: 0, width: 1, height: 1, pixels: Uint8ClampedArray.of(50, 25, 0, 128) }] });
const tick = (requests = []) => ({ type: 'tick', frame: null, requests, inputs: [], diagnostics: [],
  schedule: { due: 1234, vsync: true } });

function shell(engine, network = {}) {
  const painted = [], diagnostics = [], canvas = { style: {}, width: 1, height: 1,
    getContext: () => ({ putImageData: (image) => painted.push([...image.pixels]) }) };
  const value = new WebShell({ engine, canvas,
    panel: { add: (...row) => diagnostics.push(row), note() {} }, network });
  value.planTick = () => { throw Error('a renderer-only repaint must not schedule Core'); };
  value.presentedPixelRatio = 2;
  return { value, painted, diagnostics };
}

test('existing public output entry presents media pixels without replaying Core outputs or schedule', () => {
  const f = shell({ send() {} });
  const originalSchedule = f.value.schedule = { due: 983, vsync: true };
  f.value.request = () => { throw Error('media output must not replay platform requests'); };
  f.value.settleInput = () => { throw Error('media output must not settle old input ids'); };
  f.value.handleOutput({ type: 'media', frame: frame() });
  deepStrictEqual(f.painted, [[50, 25, 0, 128]], 'BASE ignores this output and fails the actual paint assertion');
  strictEqual(f.value.schedule, originalSchedule); deepStrictEqual(f.diagnostics, []);
  deepStrictEqual([f.value.canvas.style.width, f.value.canvas.style.height], ['0.5px', '0.5px']);
  f.value.handleOutput({ type: 'media', frame: null }); strictEqual(f.painted.length, 1);
});

test('existing tick entry issues exact renderer leases and stale pixels never call Core or C ABI', () => {
  const memory = { buffer: new ArrayBuffer(8192) }, calls = [], q = open();
  let pending = tick([q]), allocation = 2048;
  const output = (value) => {
    const bytes = encodeOutput(value); new Uint8Array(memory.buffer).set(bytes, 512); return bytes.length;
  };
  const x = { memory, desen_create: () => 1, desen_output_ptr: () => 512,
    desen_alloc: (length) => { const ptr = allocation; allocation += length; return ptr; },
    desen_tick: () => output(pending),
    desen_send: () => { throw Error('media decoder pixels must not reach Core::send'); },
    desen_media: (handle, lo, hi, width, height, ptr, length) => {
      calls.push({ handle, lo, hi, width, height, pixels: [...new Uint8Array(memory.buffer, ptr, length)] });
      return output({ type: 'media', frame: { width, height, damage: [{ x: 0, y: 0, width, height }] } });
    } };
  const engine = new Engine({ exports: x });
  const first = engine.tick(1).requests[0];
  strictEqual(typeof first.mediaLease, 'bigint', 'BASE emits no renderer revision lease');
  const pixels = Uint8Array.of(64, 32, 0, 128);
  strictEqual(engine.media(q.id, first.mediaLease, 1, 1, pixels).type, 'media');
  deepStrictEqual(calls[0], { handle: 1, lo: 0x76543210, hi: 0xfedcba98, width: 1, height: 1, pixels: [...pixels] });
  pending = tick([{ type: 'media-update', id: q.id, settings: { ...settings, time: 50 } }]);
  const next = engine.tick(2).requests[0]; ok(next.mediaLease > first.mediaLease);
  strictEqual(engine.media(q.id, first.mediaLease, 1, 1, pixels).frame, null); strictEqual(calls.length, 1);
  engine.media(q.id, next.mediaLease, 1, 1, pixels); strictEqual(calls.length, 2);
  pending = tick([{ type: 'media-close', id: q.id }]); engine.tick(3);
  strictEqual(engine.media(q.id, next.mediaLease, 1, 1, pixels).frame, null); strictEqual(calls.length, 2);
});

class Video {
  constructor() {
    this.listeners = new Map(); this.readyState = 2; this.videoWidth = 1; this.videoHeight = 1;
    this.duration = 10; this.currentTime = 0; this.paused = true; this.seeking = false;
  }
  addEventListener(type, fn) { if (!this.listeners.has(type)) this.listeners.set(type, new Set()); this.listeners.get(type).add(fn); }
  removeEventListener(type, fn) { this.listeners.get(type)?.delete(fn); }
  emit(type) { for (const fn of this.listeners.get(type) ?? []) fn(); }
  pause() { this.paused = true; }
  load() {}
  removeAttribute() {}
}

test('public media request captures actual pixels, releases stale bitmaps and retries paused admission', { timeout: 5000 }, async () => {
  const oldDocument = globalThis.document, oldBitmap = globalThis.createImageBitmap;
  const gate = deferred(), jobs = [], events = [], bitmaps = [];
  let admitted = false, nextBitmap = () => gate.promise;
  globalThis.createImageBitmap = () => nextBitmap();
  const context = { clearRect() {}, drawImage: (source) => events.push(source),
    getImageData: () => ({ data: Uint8ClampedArray.of(200, 100, 20, 128) }) };
  globalThis.document = { visibilityState: 'visible', createElement: () => ({ width: 0, height: 0, getContext: () => context }) };
  const video = new Video();
  const sourceReady = deferred();
  const engine = { send() {}, admitMedia: async (metadata) => {
    ok(metadata.byteLength > 16, 'actual source metadata reaches the fake ABI; Rust admission is tested separately');
    return { ok: true, mimeType: 'video/mp4', start: 0, end: sourceBytes.byteLength, prefix: [] };
  }, media: async (id, lease, width, height, pixels) => {
    jobs.push({ id, lease, width, height, pixels: [...pixels] });
    return { type: 'media', frame: admitted ? frame() : null };
  } };
  const f = shell(engine, { mediaElement: () => video,
    createObjectURL: () => { sourceReady.resolve(); return 'blob:actual-test-body'; }, revokeObjectURL() {} });
  const replies = []; f.value.mediaData = (id, part, current) => { if (current()) replies.push({ id, part }); };
  f.value.planTick = () => {};
  const q = { ...open(7n), mediaLease: 1n };
  try {
    f.value.request(q);
    strictEqual(replies[0]?.part.type, 'update', 'BASE returns unsupported instead of beginning the real lifecycle');
    await sourceReady.promise;
    video.emit('loadeddata');
    const old = { width: 1, height: 1, close() { this.closed = (this.closed ?? 0) + 1; } }; bitmaps.push(old);
    f.value.request({ type: 'media-update', id: 7n, mediaLease: 2n, settings: { ...settings, volume: 0.5 } });
    nextBitmap = async () => { const b = { width: 1, height: 1, close() { this.closed = (this.closed ?? 0) + 1; } }; bitmaps.push(b); return b; };
    gate.resolve(old); await flush();
    strictEqual(old.closed, 1); ok(jobs.every((job) => job.lease === 2n), 'only a fresh capture can follow the retired revision');
    video.emit('loadeddata'); await flush();
    strictEqual(jobs.at(-1).lease, 2n); deepStrictEqual(jobs.at(-1).pixels, [100, 50, 10, 128]);
    strictEqual(f.painted.length, 0, 'decoder readiness is not a successful resource admission');
    admitted = true;
    f.value.handleOutput({ ...tick(), frame: frame() }, 2); await flush();
    strictEqual(f.painted.length, 2, 'the genuine Core frame is followed by one paused decoder repaint');
    const count = jobs.length;
    f.value.request({ type: 'media-close', id: 7n }); video.emit('loadeddata'); await flush();
    strictEqual(jobs.length, count); ok(bitmaps.every((bitmap) => bitmap.closed === 1));
  } finally {
    f.value.media?.reset(); f.value.mediaFrames?.reset();
    globalThis.document = oldDocument; globalThis.createImageBitmap = oldBitmap;
  }
});
