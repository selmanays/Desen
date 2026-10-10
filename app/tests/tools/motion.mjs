// Run: node app/tests/tools/motion.mjs [x,y]
// x,y selects the Layers root in the 1280×800 fixture; the default is 100,660.
// Measures engine, CPU raster and alpha conversion in the release WASM module.
// Browser presentation and worker transfer are outside this diagnostic benchmark.

import fs from 'node:fs';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';

import { Engine } from '../../../crates/desen-shell-web/web/engine.js';
import { decodeMessage } from '../../../crates/desen-shell-web/web/wire.js';

const USAGE = 'Usage: node app/tests/tools/motion.mjs [x,y] (default: 100,660)';
if (process.argv[2] === '--help' || process.argv[2] === '-h') {
  console.log(USAGE);
  process.exit(0);
}
const coordinates = (process.argv[2] ?? '100,660').split(',');
const selection = coordinates.map(Number);
if (process.argv.length > 3 || coordinates.length !== 2 ||
    coordinates.some((value) => !value.trim()) || selection.some((value) => !Number.isFinite(value))) {
  throw new Error(USAGE);
}

const ROOT = fileURLToPath(new URL('../../../', import.meta.url));
const WIDTH = 1280;
const HEIGHT = 800;
const FRAMES = 96;
const NONE = { shift: false, alt: false, ctrl: false, cmd: false };
const fixtures = JSON.parse(fs.readFileSync(path.join(ROOT, 'crates/desen-shell-web/web/tests/fixtures.json')));
const launch = decodeMessage(Buffer.from(fixtures.messages.find((entry) => entry.name === 'launch').hex, 'hex'));

function archiveFolder(folder) {
  const files = [];
  const walk = (directory) => {
    for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
      if (entry.name.startsWith('.')) continue;
      const full = path.join(directory, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (entry.isFile()) files.push(path.relative(folder, full));
    }
  };
  walk(folder);
  const pieces = [Buffer.from('DSNPKG1\n')];
  for (const file of files.sort()) {
    const bytes = fs.readFileSync(path.join(folder, file));
    const length = Buffer.alloc(8);
    length.writeBigUInt64BE(BigInt(bytes.length));
    pieces.push(Buffer.from(`${file}\0`), length, bytes);
  }
  return Buffer.concat(pieces);
}

function projectFiles(folder) {
  const files = [];
  const walk = (directory) => {
    for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
      if (entry.name.startsWith('.')) continue;
      const full = path.join(directory, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (entry.isFile()) {
        const bytes = fs.readFileSync(full);
        files.push([path.relative(folder, full), { file: {
          reference: BigInt(files.length + 1), name: entry.name, mimeType: '',
          size: BigInt(bytes.length), bytes,
        } }]);
      }
    }
  };
  walk(folder);
  return { record: [['files', { record: files }]] };
}

function environment(density) {
  return {
    ...structuredClone(launch.environment),
    viewport: { width: WIDTH, height: HEIGHT, safeArea: { top: 0, right: 0, bottom: 0, left: 0 } },
    density,
    colorScheme: 'light', contrast: 'standard', textScale: 1,
    reducedMotion: false, reducedTransparency: false,
    multiClick: null, keyRepeat: null, caretBlink: null, scrollLine: null, clipboardFormats: null,
  };
}

function pointer(phase, position) {
  return {
    type: 'pointer', phase, pointer: 1n, pointerType: 'mouse',
    button: phase === 'move' ? null : 'primary',
    buttons: phase === 'down' ? ['primary'] : [],
    position, pressure: phase === 'down' ? 0.5 : 0, modifiers: NONE,
  };
}

function motion(mode, step) {
  const angle = step * 0.4;
  const position = { x: 720 + Math.cos(angle) * 120, y: 350 + Math.sin(angle) * 120 };
  if (mode === 'move') return pointer('move', position);
  return {
    type: 'wheel', position,
    delta: mode === 'pan'
      ? { x: Math.cos(angle) * 12, y: Math.sin(angle) * 12 }
      : { x: 0, y: step % 24 < 12 ? 3 : -3 },
    unit: 'px', modifiers: { ...NONE, ctrl: mode === 'zoom' },
    source: 'mouse', phase: null, momentum: false,
  };
}

async function measure(module, archive, density, selected) {
  const engine = new Engine(await WebAssembly.instantiate(module));
  let time = 1000;
  let inputId = 1n;
  const input = (value) => engine.send({ t: ++time, type: 'input', id: inputId++, input: value });
  const tick = () => {
    const output = engine.tick(time += 16);
    if (output.diagnostics.length) throw new Error(JSON.stringify(output.diagnostics));
    return output;
  };
  try {
    const loaded = engine.load(time, archive);
    if (!loaded.ok) throw new Error(JSON.stringify(loaded));
    engine.send({
      t: ++time, type: 'launch', seed: 0x5eedn, environment: environment(density),
      storage: [], deepLink: null, cursors: ['default', 'pointer', 'i-beam', 'hidden'],
    });
    tick();
    for (let step = 0; step < 20; step++) tick();
    // The running App starts empty. Open its source through the actual
    // designed action, supplying the fixture folder as a picker reply.
    for (const phase of ['move', 'down', 'up']) input(pointer(phase, { x: 70, y: 60 }));
    const opening = tick().requests.find((request) => request.type === 'store' && request.operation === 'open');
    if (!opening) throw new Error('The Open project action did not request a folder');
    engine.send({ t: ++time, type: 'data', request: opening.id,
      part: { type: 'end', value: projectFiles(path.join(ROOT, 'app/project/desen.package')) } });
    for (let step = 0; step < 20; step++) tick();
    if (selected) {
      const position = { x: selection[0], y: selection[1] };
      for (const phase of ['move', 'down', 'up']) input(pointer(phase, position));
      tick();
      for (let step = 0; step < 20; step++) tick();
    }
    const pixels = engine.pixels(WIDTH * density, HEIGHT * density);
    const probe = (400 * density * WIDTH * density + 1250 * density) * 4;
    if (selected && !(pixels[probe] >= 245 && pixels[probe] === pixels[probe + 1] && pixels[probe] === pixels[probe + 2])) {
      throw new Error('Selection did not open Properties; supply the current Layers row coordinates');
    }
    console.log(JSON.stringify({
      density, selected, probe: Array.from(pixels.subarray(probe, probe + 4)), bufferMiB: pixels.length / 1048576,
    }));
    for (const mode of ['move', 'pan', 'zoom']) {
      const rows = [];
      for (let step = 0; step < FRAMES; step++) {
        const value = motion(mode, step);
        const start = performance.now();
        input(value);
        const sent = performance.now();
        const output = tick();
        const finished = performance.now();
        const damage = output.frame?.damage.reduce((sum, rect) => sum + rect.width * rect.height, 0) ?? 0;
        rows.push({
          start, finished, send: sent - start, tick: finished - sent,
          damage: damage / (WIDTH * HEIGHT * density * density), rects: output.frame?.damage.length ?? 0,
        });
      }
      const times = rows.map((row) => row.tick).sort((a, b) => a - b);
      const sends = rows.map((row) => row.send).sort((a, b) => a - b);
      console.log(JSON.stringify({
        density, selected, mode,
        tickMedian: times[FRAMES / 2].toFixed(2),
        tickP95: times[Math.floor(FRAMES * 0.95)].toFixed(2), tickMax: times.at(-1).toFixed(2),
        sendMedian: sends[FRAMES / 2].toFixed(3),
        damageMean: (rows.reduce((sum, row) => sum + row.damage, 0) / FRAMES).toFixed(3),
        rectsMax: Math.max(...rows.map((row) => row.rects)),
      }));
      if (process.env.DESEN_MOTION_TRACE) console.log(JSON.stringify({ density, selected, mode, frames: rows }));
    }
  } finally {
    engine.x.desen_destroy(engine.handle);
  }
}

const archive = archiveFolder(path.join(ROOT, 'app/project/desen.package'));
const wasmPath = process.env.DESEN_MOTION_WASM ?? path.join(ROOT, 'target/wasm32-unknown-unknown/release/desen_shell_web.wasm');
const module = await WebAssembly.compile(fs.readFileSync(wasmPath));
console.log('WASM motion benchmark: 96 frames per mode; tick times are milliseconds.');
for (const density of [1, 2]) {
  for (const selected of [false, true]) await measure(module, archive, density, selected);
}
