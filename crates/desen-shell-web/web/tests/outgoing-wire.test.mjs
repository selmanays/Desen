import { deepStrictEqual, doesNotThrow } from 'node:assert/strict';
import test from 'node:test';
import { decodeOutput, encodeOutput } from '../wire.js';

test('a native drag offer preserves its typed data and actual portable image', () => {
  const common = { type: 'drag-offer', id: 41n, input: 7n, pointer: 3n,
    effect: 'move', text: 'Actual text', files: [], imageRequired: false, image: null };
  const offers = [common, {
    ...common, effect: 'copy', text: null,
    files: [{ name: 'actual.bin', mimeType: 'application/octet-stream', size: 2n,
      source: { type: 'bytes', bytes: Uint8Array.of(0, 255) } }],
  }, {
    ...common, effect: 'link', text: null, imageRequired: true,
    files: [{ name: 'granted.bin', mimeType: 'application/octet-stream', size: 3n,
      source: { type: 'file', file: { reference: 17n, name: 'granted.bin',
        mimeType: 'application/octet-stream', size: 3n, bytes: null } } }],
    image: { width: 2, height: 1, hotspot: { x: -3.5, y: 4.25 },
      pixels: Uint8Array.of(0, 0, 255, 153, 255, 0, 0, 255) },
  }];
  for (const offer of offers) {
    const output = { type: 'tick', frame: null, requests: [offer], inputs: [],
      schedule: { due: null, vsync: false }, diagnostics: [] };
    doesNotThrow(() => deepStrictEqual(decodeOutput(encodeOutput(output)), output));
  }
});
