// Finite, deterministic WebAssembly scroll measurement. Uses the same wire
// and damage-tile copy as the web worker, without browser or network noise.
// node tools/performance/web-scroll.mjs <wasm> <archive> <bindings> [frames]
import { readFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { performance } from 'node:perf_hooks';
import { Engine } from '../../crates/desen-shell-web/web/engine.js';
import { decodeMessage } from '../../crates/desen-shell-web/web/wire.js';

const [wasmPath, archivePath, bindingsPath, requestedFrames = '80'] = process.argv.slice(2);
if (!wasmPath || !archivePath || !bindingsPath) {
  throw new Error('usage: web-scroll.mjs <wasm> <archive> <bindings> [frames]');
}
const frames = Number(requestedFrames);
if (!Number.isInteger(frames) || frames < 8 || frames > 1000) {
  throw new Error('frames must be an integer from 8 to 1000');
}
const [wasm, archive, bindings, fixtureText] = await Promise.all([
  readFile(wasmPath), readFile(archivePath), readFile(bindingsPath),
  readFile(new URL('../../crates/desen-shell-web/web/tests/fixtures.json', import.meta.url), 'utf8'),
]);
const fixture = JSON.parse(fixtureText).messages.find(({ name }) => name === 'launch');
const launchBytes = Uint8Array.from(fixture.hex.match(/../g), (byte) => parseInt(byte, 16));
const digest = (bytes) => createHash('sha256').update(bytes).digest('hex');
const timed = (run) => {
  const start = performance.now();
  const value = run();
  return [value, performance.now() - start];
};
const distribution = (values) => {
  if (!values.length) return null;
  const ordered = [...values].sort((a, b) => a - b);
  const percentile = (p) => ordered[Math.min(ordered.length - 1, Math.ceil(p * ordered.length) - 1)];
  return { count: values.length, median: percentile(.5), p90: percentile(.9), max: ordered.at(-1), total: values.reduce((a, b) => a + b, 0) };
};
function pack(engine, frame) {
  const pixels = engine.pixels(frame.width, frame.height);
  if (!pixels) throw new Error('missing rendered pixel buffer');
  return frame.damage.map((r) => {
    const bytes = new Uint8ClampedArray(r.width * r.height * 4);
    const row = r.width * 4;
    for (let y = 0; y < r.height; y++) {
      const offset = ((r.y + y) * frame.width + r.x) * 4;
      bytes.set(pixels.subarray(offset, offset + row), y * row);
    }
    return { ...r, pixels: bytes };
  });
}
const diagnostic = (out) => {
  if (out.diagnostics?.length) throw new Error(`runtime diagnostics: ${JSON.stringify(out.diagnostics)}`);
};
const result = { node: process.version, wasmSha256: digest(wasm), archiveSha256: digest(archive), viewport: { width: 1440, height: 900 }, frames, runs: [] };
const compileStart = performance.now();
const module = await WebAssembly.compile(wasm);
result.compileMs = performance.now() - compileStart;
for (const density of [1, 2]) {
  const instantiateStart = performance.now();
  const instance = await WebAssembly.instantiate(module, {});
  const instantiateMs = performance.now() - instantiateStart;
  const [engine, createMs] = timed(() => new Engine(instance));
  try {
    const [loaded, loadMs] = timed(() => engine.load(1000, archive, bindings));
    if (!loaded.ok) throw new Error(`load failed: ${JSON.stringify(loaded)}`);
    const launch = decodeMessage(launchBytes);
    launch.t = 1001;
    launch.deepLink = null;
    Object.assign(launch.environment, {
      viewport: { ...result.viewport, safeArea: { top: 0, right: 0, bottom: 0, left: 0 } },
      density, os: 'macos', shell: 'web', pointer: 'fine', touch: false, hover: true,
      keyboard: true, modality: 'pointer', colorScheme: 'light', textScale: 1,
      windowFocused: true, suspended: false,
    });
    engine.send(launch);
    let t = 1002;
    let id = 1n;
    const [first, firstTickMs] = timed(() => engine.tick(t));
    diagnostic(first);
    const [firstTiles, firstPackMs] = timed(() => first.frame ? pack(engine, first.frame) : []);
    if (!first.frame) throw new Error('launch produced no first frame');
    const initial = { instantiateMs, createMs, loadMs, firstTickMs, firstPackMs, firstPixels: firstTiles.reduce((n, tile) => n + tile.width * tile.height, 0), schedule: first.schedule };
    const sendWheel = (delta) => {
      t += 1000 / 60;
      const message = { t, type: 'input', id: id++, input: {
        type: 'wheel', position: { x: 700, y: 500 }, delta: { x: 0, y: delta },
        unit: 'px', modifiers: { shift: false, alt: false, ctrl: false, cmd: false },
        source: 'trackpad', phase: null, momentum: false,
      } };
      const [, sendMs] = timed(() => engine.send(message));
      const [out, tickMs] = timed(() => engine.tick(t + 1));
      diagnostic(out);
      const [tiles, packMs] = timed(() => out.frame ? pack(engine, out.frame) : []);
      return { sendMs, tickMs, packMs, produced: !!out.frame, damagePixels: tiles.reduce((n, tile) => n + tile.width * tile.height, 0), schedule: out.schedule, inputs: out.inputs };
    };
    // Warm up native Wasm and JavaScript loops; return to the start.
    for (let i = 0; i < 16; i++) sendWheel(i < 8 ? 20 : -20);
    const samples = [];
    for (let i = 0; i < frames; i++) {
      const segment = Math.floor(i / 20) % 2;
      samples.push(sendWheel(segment === 0 ? 28.25 : -28.25));
    }
    const idle = [];
    // The final gap expires wheel activity and scrollbar fading. Explicit
    // ticks show whether the core still asks for any continuous work.
    t += 5000;
    for (let i = 0; i < 8; i++) {
      const [out, ms] = timed(() => engine.tick(t + i * 1000 / 60));
      diagnostic(out);
      idle.push({ tickMs: ms, produced: !!out.frame, schedule: out.schedule });
    }
    result.runs.push({ density, initial,
      sendMs: distribution(samples.map((s) => s.sendMs)),
      tickMs: distribution(samples.map((s) => s.tickMs)),
      packMs: distribution(samples.map((s) => s.packMs)),
      damagePixels: distribution(samples.map((s) => s.damagePixels)),
      changedFrames: samples.filter((s) => s.produced).length,
      acknowledgedInputs: samples.flatMap((s) => s.inputs).length,
      samples, idle,
    });
  } finally {
    engine.x.desen_destroy(engine.handle);
  }
}
console.log(JSON.stringify(result, (_, value) => typeof value === 'bigint' ? value.toString() : value, 2));
