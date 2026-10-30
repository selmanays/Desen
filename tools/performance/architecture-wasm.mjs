// Actual final-Wasm replay of the six native architecture fixtures.
// node tools/performance/architecture-wasm.mjs <wasm> <native-trace.json> <new-result.json>
import { readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { performance } from 'node:perf_hooks';
import { strict as assert } from 'node:assert';
import { Engine } from '../../crates/desen-shell-web/web/engine.js';
import { WIRE_VERSION, decodeMessage, decodeOutput, encodeMessage } from '../../crates/desen-shell-web/web/wire.js';

const [wasmPath, tracePath, outputPath] = process.argv.slice(2);
if (!wasmPath || !tracePath || !outputPath) {
  throw new Error('usage: architecture-wasm.mjs <wasm> <native-trace.json> <new-result.json>');
}
const [wasm, traceBytes] = await Promise.all([readFile(wasmPath), readFile(tracePath)]);
const trace = JSON.parse(traceBytes);
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex');
const expectedCases = ['list:1000', 'list:10000', 'rich-list:1000', 'rich-list:10000', 'derived:10000', 'derived:100000'];
assert.equal(trace.format, 1, 'known developer trace format');
assert.equal(trace.wireVersion, WIRE_VERSION, 'same real native/wire source');
assert.equal(trace.seed, 7, 'same native architecture seed');
assert.deepEqual(trace.viewport, [800, 600], 'same native architecture viewport');
assert.deepEqual(trace.cases.map((c) => c.design + ':' + c.n), expectedCases, 'all six cases, unchanged scales/order');
for (const c of trace.cases) {
  assert.equal(c.nativeStateAssertions, 10, 'native exporter checked all ten real writes');
  const stages = [...new Set(c.steps.map((s) => s.stage))];
  assert.deepEqual(stages, ['load', 'launch', ...Array.from({ length: 10 }, (_, i) => 'change-' + i), 'quiet']);
}
const spread = (values) => {
  const sorted = values.toSorted((a, b) => a - b);
  const at = (q) => sorted[Math.round((sorted.length - 1) * q)];
  return { count: sorted.length, median: at(.5), p90: at(.9), max: at(1) };
};
const result = {
  success: false,
  node: process.version,
  wasmSha256: hash(wasm),
  nativeTraceSha256: hash(traceBytes),
  wireVersion: WIRE_VERSION,
  scope: 'Actual shipping Wasm C ABI: decode/core/CPU render/wire encode; JavaScript pixel hash and validation are outside measured calls.',
  memoryScope: 'Wasm linear memory byteLength, not private requested allocator bytes, retained Engine heap or RSS.',
  comparisonScope: 'Same authored source/archive/seed/messages; exact native public WebShell wire and complete current straight-alpha pixel SHA. Native exporter checks private state writes; Wasm private state/work/allocator are not exposed.',
  runs: [],
};
const module = await WebAssembly.compile(wasm);
const instance = await WebAssembly.instantiate(module, {});
try {
  for (const c of trace.cases) {
    const repeats = [];
    for (let repeat = 0; repeat < 3; repeat++) {
      const engine = new Engine(instance);
      const times = new Map();
      const wireDigest = createHash('sha256');
      const memory = { before: instance.exports.memory.buffer.byteLength };
      let painted = 0;
      let damage = 0;
      try {
        for (let index = 0; index < c.steps.length; index++) {
          const step = c.steps[index];
          const context = c.design + ':' + c.n + ' repeat=' + repeat + ' step=' + index + ' ' + step.stage;
          result.active = { design: c.design, n: c.n, repeat, step: index, stage: step.stage };
          const input = Buffer.from(step.input, 'hex');
          const message = decodeMessage(input);
          assert.deepEqual(Buffer.from(encodeMessage(message)), input, context + ' actual codec roundtrip');
          if (step.stage === 'load') {
            assert.equal(hash(message.archive), c.archiveSha256, context + ' exact authored archive');
          }
          // The C ABI consumes this genuine encoded message, like Engine.send.
          const ptr = engine.write(input);
          const before = performance.now();
          const len = engine.x.desen_send(engine.handle, ptr, input.length);
          const elapsed = performance.now() - before;
          times.set(step.stage, (times.get(step.stage) ?? 0) + elapsed);
          const bytes = engine.bytesAt(engine.x.desen_output_ptr(engine.handle), len).slice();
          assert.equal(Buffer.from(bytes).toString('hex'), step.output, context + ' exact native output wire');
          const output = decodeOutput(bytes);
          if (output.type === 'rejected') throw new Error(context + ' rejected wire');
          if (output.type === 'load') {
            assert.equal(output.ok, true, context + ' successful load');
            assert.equal(output.diagnostics.length, 0, context + ' no load diagnostics');
            memory.loaded = instance.exports.memory.buffer.byteLength;
          }
          if (output.type === 'tick') {
            assert.equal(output.diagnostics.length, 0, context + ' no runtime diagnostics');
            if (output.frame) {
              painted++;
              damage += output.frame.damage.length;
            }
            if (step.stage === 'quiet') assert.equal(output.frame, null, context + ' quiet paints nothing');
          }
          if (step.pixels !== null) {
            const pixels = engine.pixels(step.pixels.width, step.pixels.height);
            assert.ok(pixels, context + ' actual complete pixel buffer');
            assert.equal(hash(pixels), step.pixels.sha256, context + ' exact native actual pixels');
          }
          wireDigest.update(bytes);
          wireDigest.update(step.pixels?.sha256 ?? 'no-pixels');
          if (step.stage === 'launch') memory.launched = instance.exports.memory.buffer.byteLength;
          if (step.stage.startsWith('change-')) memory.changed = instance.exports.memory.buffer.byteLength;
        }
      } finally {
        engine.x.desen_destroy(engine.handle);
        memory.afterDestroy = instance.exports.memory.buffer.byteLength;
      }
      const row = {
        repeat,
        stages: Object.fromEntries(times),
        painted,
        damage,
        digest: wireDigest.digest('hex'),
        linearMemoryBytes: memory,
      };
      if (repeats.length) {
        assert.equal(row.digest, repeats[0].digest, 'same actual Wasm outputs across three repeats');
        assert.equal(row.painted, repeats[0].painted, 'same actual frame count across repeats');
        assert.equal(row.damage, repeats[0].damage, 'same actual damage count across repeats');
      }
      repeats.push(row);
    }
    result.runs.push({
      design: c.design,
      n: c.n,
      archiveSha256: c.archiveSha256,
      repeats,
      milliseconds: {
        load: spread(repeats.map((r) => r.stages.load)),
        launch: spread(repeats.map((r) => r.stages.launch)),
        changes: spread(repeats.flatMap((r) => Array.from({ length: 10 }, (_, i) => r.stages['change-' + i]))),
        quiet: spread(repeats.map((r) => r.stages.quiet)),
      },
    });
  }
  delete result.active;
  result.success = true;
} catch (error) {
  result.failure = { name: error.name, message: error.message };
  await writeFile(outputPath, JSON.stringify(result, null, 2) + '\n', { flag: 'wx' });
  throw error;
}
await writeFile(outputPath, JSON.stringify(result, null, 2) + '\n', { flag: 'wx' });
