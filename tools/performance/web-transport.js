// Developer-only browser comparison. Copy beside the web modules and a
// baseline-worker.js snapshot and web-transport-worker.js readback wrapper;
// call runTransportComparison from devtools.
import { WorkerEngine } from './worker-engine.js';
import { WebShell } from './desen.js';
import { compileModule } from './engine.js';

const summarize = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const at = (p) => sorted[Math.min(sorted.length - 1, Math.ceil(sorted.length * p) - 1)];
  return { count: values.length, median: at(.5), p90: at(.9), max: sorted.at(-1), total: values.reduce((a, b) => a + b, 0) };
};
const stringify = (value) => JSON.stringify(value, (_, item) => {
  if (typeof item === 'bigint') return item.toString();
  if (ArrayBuffer.isView(item)) return Array.from(item);
  return item;
});
const digest = async (bytes) => Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)),
  (byte) => byte.toString(16).padStart(2, '0')).join('');
const read = async (url) => {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`benchmark input failed (${response.status}): ${url}`);
  return new Uint8Array(await response.arrayBuffer());
};
const cleanOutput = (out) => {
  const frame = out.frame ? { ...out.frame } : null;
  if (frame) delete frame.tiles;
  return { ...out, frame };
};

export async function runTransportComparison(options = {}) {
  const frames = options.frames ?? 80;
  if (!Number.isInteger(frames) || frames < 8 || frames > 240) throw new Error('frames must be from 8 to 240');
  const width = options.width ?? 1440;
  const height = options.height ?? 900;
  const density = options.density ?? 2;
  const [module, archive, bindings] = await Promise.all([
    options.module ?? compileModule(options.wasmUrl ?? './desen_shell_web.wasm'),
    options.archive ?? read(options.archiveUrl ?? './app.dsnpkg'),
    options.bindings ?? (options.bindingsUrl ? read(options.bindingsUrl) : null),
  ]);
  const result = { viewport: { width, height }, density, frames, archiveSha256: await digest(archive), runs: [] };
  for (const name of options.order ?? ['tiles', 'worker-canvas']) {
    if (!['tiles', 'worker-canvas'].includes(name)) throw new Error('unknown transport');
    const canvas = document.createElement('canvas');
    Object.assign(canvas.style, { position: 'fixed', left: '0', top: '0', zIndex: '10' });
    document.body.append(canvas);
    const worker = new Worker(new URL(name === 'tiles' ? './baseline-worker.js' : './web-transport-worker.js', import.meta.url), { type: 'module' });
    const engine = new WorkerEngine(worker);
    const initialStart = performance.now();
    try {
      const context = name === 'tiles' ? canvas.getContext('2d') : null;
      const init = { type: 'init', wasm: module };
      const transfer = [];
      if (name === 'worker-canvas') {
        init.canvas = canvas.transferControlToOffscreen();
        transfer.push(init.canvas);
        engine.ownsCanvas = true;
      }
      await engine.command(init, transfer);
      const loaded = await engine.load(1000, archive, bindings);
      if (!loaded.ok) throw new Error(`benchmark load failed: ${stringify(loaded)}`);
      const launch = options.launch ? structuredClone(options.launch) : {
        type: 'launch', seed: 1n, storage: [], deepLink: null,
        cursors: ['auto', 'default', 'pointer', 'i-beam', 'grab', 'grabbing'],
        environment: {
          viewport: { width, height, safeArea: { top: 0, right: 0, bottom: 0, left: 0 } }, density,
          pointer: 'fine', touch: false, hover: true, keyboard: true, modality: 'pointer', os: 'macos', shell: 'web',
          colorScheme: 'light', locale: 'en', direction: 'ltr', timeZone: 'UTC', reducedMotion: false,
          reducedTransparency: false, contrast: 'standard', textScale: 1, windowFocused: true, fullscreen: false,
          multiClick: null, keyRepeat: null, caretBlink: null, scrollLine: null, suspended: false,
          clipboardFormats: null, permissions: { camera: 'unsupported', microphone: 'unsupported', notifications: 'unsupported' },
        },
      };
      launch.t = 1001;
      launch.environment.viewport = { width, height, safeArea: { top: 0, right: 0, bottom: 0, left: 0 } };
      launch.environment.density = density;
      await engine.send(launch);
      const surface = { engine, canvas, context, presented: true };
      let t = 1002;
      let id = 1n;
      const first = await engine.tick(t);
      if (!first.frame) throw new Error('benchmark launch produced no frame');
      WebShell.prototype.present.call(surface, first.frame, density);
      const initialMs = performance.now() - initialStart;
      const sample = async (delta) => {
        t += 1000 / 60;
        const start = performance.now();
        await engine.send({ type: 'input', t, id: id++, input: {
          type: 'wheel', position: { x: width / 2, y: height / 2 }, delta: { x: 0, y: delta }, unit: 'px',
          modifiers: { shift: false, alt: false, ctrl: false, cmd: false }, source: 'mouse', phase: null, momentum: false,
        } });
        const sent = performance.now();
        const out = await engine.tick(t + 1);
        const received = performance.now();
        if (out.diagnostics.length) throw new Error(`benchmark diagnostics: ${stringify(out.diagnostics)}`);
        if (out.frame) WebShell.prototype.present.call(surface, out.frame, density);
        const presented = performance.now();
        return { sendMs: sent - start, tickMs: received - sent, presentMs: presented - received,
          totalMs: presented - start, output: cleanOutput(out), damagePixels: out.frame?.damage.reduce((n, r) => n + r.width * r.height, 0) ?? 0 };
      };
      for (let i = 0; i < 16; i++) await sample(i < 8 ? 20 : -20);
      const samples = [];
      for (let i = 0; i < frames; i++) samples.push(await sample(Math.floor(i / 20) % 2 ? -28.25 : 28.25));
      // Readback runs after the timing loop, so GPU synchronization cannot
      // turn presentation measurements into a pixel-verification workload.
      const pixels = engine.ownsCanvas
        ? (await engine.command({ type: 'benchmark-pixels' })).pixels
        : context.getImageData(0, 0, canvas.width, canvas.height).data;
      result.runs.push({ name, initialMs,
        sendMs: summarize(samples.map((s) => s.sendMs)), tickMs: summarize(samples.map((s) => s.tickMs)),
        presentMs: summarize(samples.map((s) => s.presentMs)), totalMs: summarize(samples.map((s) => s.totalMs)),
        changedFrames: samples.filter((s) => s.output.frame).length,
        acknowledgedInputs: samples.reduce((n, s) => n + s.output.inputs.length, 0),
        damagePixels: summarize(samples.map((s) => s.damagePixels)),
        outputsSha256: await digest(new TextEncoder().encode(stringify(samples.map((s) => s.output)))),
        pixelsSha256: await digest(pixels), samples: samples.map(({ output, ...s }) => s),
      });
    } finally {
      engine.close();
      canvas.remove();
    }
  }
  return result;
}
