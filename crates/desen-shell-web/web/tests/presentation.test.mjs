// Run: node crates/desen-shell-web/web/tests/presentation.test.mjs
import { deepStrictEqual, strictEqual } from 'node:assert/strict';

globalThis.window = globalThis;
globalThis.innerWidth = 640;
globalThis.innerHeight = 480;
globalThis.devicePixelRatio = 2;
globalThis.document = {
  visibilityState: 'visible',
  documentElement: { getBoundingClientRect: () => ({ width: 800.25, height: 600.25 }) },
};
const ratioChanges = [];
globalThis.matchMedia = () => ({ addEventListener(type, callback) { ratioChanges.push(callback); } });
const callbacks = [];
globalThis.requestAnimationFrame = (callback) => callbacks.push(callback);
let sizeObserver;
globalThis.ResizeObserver = class {
  constructor(callback) { this.callback = callback; sizeObserver = this; }
  observe(target, options) { this.target = target; this.options = options; }
};
globalThis.ImageData = class {
  constructor(pixels, width, height) { Object.assign(this, { pixels, width, height }); }
};
const { WebShell } = await import('../desen.js');
const settle = async () => { for (let i = 0; i < 12; i++) await Promise.resolve(); };
const frame = (width, height) => ({
  width, height, damage: [], tiles: [{ x: 0, y: 0, width: 1, height: 1, pixels: Uint8ClampedArray.of(7, 8, 9, 127) }],
});
const output = (value) => ({
  type: 'tick', frame: value, requests: [], inputs: [], diagnostics: [], schedule: { due: null, vsync: false },
});
const painted = [];
const canvas = {
  width: 0, height: 0, style: {},
  getContext: () => ({ putImageData: (...args) => painted.push(args) }),
};
let complete;
const engine = {
  tick() { return new Promise((resolve) => { complete = resolve; }); },
  send() { return { type: 'none' }; },
};
const shell = new WebShell({ engine, canvas, panel: { add() {}, note() {} } });
shell.launched = true;
shell.environment = { density: 2 };
let refreshes = 0;
shell.refreshEnvironment = () => { refreshes++; };

// The viewport and the last presented bitmap are different observations.
// Resizing a window must not stretch an old bitmap while its new frame runs.
shell.observeSize();
strictEqual(sizeObserver.target, document.documentElement, 'observe the viewport, not the old bitmap');
shell.present(frame(1280, 960), 2);
deepStrictEqual([canvas.style.width, canvas.style.height], ['640px', '480px']);
strictEqual(canvas.style.transform, 'none', 'main-thread pixels already use their explicit CSS dimensions');
sizeObserver.callback([{ contentRect: { width: 800, height: 600 },
  devicePixelContentBoxSize: [{ inlineSize: 1600, blockSize: 1200 }] }]);
deepStrictEqual(shell.deviceSize, { width: 1600, height: 1200 });
strictEqual(refreshes, 1);
deepStrictEqual([canvas.style.width, canvas.style.height], ['640px', '480px'], 'keep the old raster scale until presentation');
shell.present(frame(1600, 1200), 2);
deepStrictEqual([canvas.width, canvas.height, canvas.style.width, canvas.style.height], [1600, 1200, '800px', '600px']);

// The fallback observer reports CSS pixels, including fractional dimensions.
sizeObserver.callback([{ contentRect: { width: 800.25, height: 600.25 } }]);
deepStrictEqual(shell.deviceSize, { width: 1601, height: 1201 });
deepStrictEqual([canvas.style.width, canvas.style.height], ['800px', '600px']);

// Browser viewport emulation can expose a physical box from the display
// while devicePixelRatio describes the emulated CSS-to-raster mapping.
globalThis.devicePixelRatio = 1;
sizeObserver.callback([{ contentRect: { width: 940, height: 640 },
  devicePixelContentBoxSize: [{ inlineSize: 1880, blockSize: 1280 }] }]);
deepStrictEqual(shell.deviceSize, { width: 940, height: 640 }, 'viewport size and presentation must use the same reported pixel ratio');
globalThis.devicePixelRatio = 2;

// A screen-density change can precede an old worker reply. Presentation uses
// the ratio captured for that frame, so its text still has the authored scale.
shell.dirty = true;
shell.requestTick();
callbacks.shift()();
globalThis.devicePixelRatio = 1;
shell.environment = { density: 1 };
complete(output(frame(1600, 1200)));
await settle();
deepStrictEqual([canvas.style.width, canvas.style.height], ['800px', '600px'], 'a late frame retains its own density');
strictEqual(callbacks.length, 0, 'a settled presentation leaves no continuous RAF');

// Shell zoom changes logical layout density, not the physical raster scale.
globalThis.devicePixelRatio = 2;
shell.zoom = 1.5;
shell.environment = { density: 3 };
shell.dirty = true;
shell.requestTick();
callbacks.shift()();
complete(output(frame(1600, 1200)));
await settle();
deepStrictEqual([canvas.style.width, canvas.style.height], ['800px', '600px']);
deepStrictEqual([...painted.at(-1)[0].pixels], [7, 8, 9, 127], 'pixel colors and alpha cross unchanged');
strictEqual(callbacks.length, 0);

// An environment message held behind an asynchronous file read is not the
// worker's environment yet. Both message order and frame density must agree.
let finishFile;
shell.postAsync(() => new Promise((resolve) => { finishFile = resolve; }));
await settle();
shell.zoom = 1;
globalThis.devicePixelRatio = 1;
shell.post({ type: 'environment', update: { density: 1 } });
shell.dirty = true;
shell.requestTick();
callbacks.shift()();
complete(output(frame(1600, 1200)));
await settle();
deepStrictEqual([canvas.style.width, canvas.style.height], ['800px', '600px'], 'queued environment cannot rescale an earlier frame');
finishFile({ type: 'data', request: 1n, part: { type: 'end', value: [] } });
await settle();
callbacks.shift()();
complete(output(frame(800, 600)));
await settle();
deepStrictEqual([canvas.style.width, canvas.style.height], ['800px', '600px'], 'the delivered environment changes its own frame ratio');
strictEqual(callbacks.length, 0);

// CSS-only observer implementations need a fresh physical size when the
// pixel ratio changes without a CSS viewport resize.
globalThis.devicePixelRatio = 1;
ratioChanges.shift()();
deepStrictEqual(shell.deviceSize, { width: 800, height: 600 }, 'DPR-only changes refresh the real viewport size');
strictEqual(ratioChanges.length, 1, 'watch the new device ratio');
console.log('presentation: viewport observation, raster scale, density, zoom and idle passed');
