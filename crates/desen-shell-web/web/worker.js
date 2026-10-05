import { Engine, instantiate } from './engine.js';

let engine = null;

// Wasm memory stays in this thread. Only changed device-pixel rectangles
// cross to the page, in buffers that postMessage transfers without copying.
function tiles(frame) {
  const pixels = engine.pixels(frame.width, frame.height);
  if (!pixels) return [];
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

self.onmessage = async ({ data }) => {
  try {
    let output;
    switch (data.type) {
      case 'init':
        engine = new Engine(await instantiate(data.wasm));
        output = null;
        break;
      case 'load':
        output = engine.load(data.t, data.archive, data.bindings);
        break;
      case 'send':
        output = engine.send(data.message);
        break;
      case 'tick':
        output = engine.tick(data.t);
        break;
    }
    const transfer = [];
    if (output?.type === 'tick' && output.frame) {
      output.frame.tiles = tiles(output.frame);
      for (const tile of output.frame.tiles) transfer.push(tile.pixels.buffer);
    }
    self.postMessage({ id: data.id, output }, transfer);
  } catch (error) {
    self.postMessage({ id: data.id, error: String(error) });
  }
};
