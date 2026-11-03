import { Engine, instantiate } from './engine.js';

let engine = null;
let presentation = null;

function canvasSupported() {
  if (typeof OffscreenCanvas !== 'function' || typeof ImageData !== 'function') return false;
  try {
    return new OffscreenCanvas(1, 1).getContext('2d') !== null;
  } catch {
    return false;
  }
}

function createPresentation(canvas) {
  if (!canvas) return null;
  const context = canvas.getContext('2d');
  if (!context || typeof ImageData !== 'function') throw new Error('worker canvas has no 2D context');
  return { canvas, context };
}

function present(frame) {
  if (!frame.width || !frame.height) return;
  const pixels = engine.pixels(frame.width, frame.height);
  if (!pixels) throw new Error('frame pixel buffer does not match its dimensions');
  const { canvas, context } = presentation;
  if (canvas.width !== frame.width || canvas.height !== frame.height) {
    canvas.width = frame.width;
    canvas.height = frame.height;
  }
  const image = new ImageData(pixels, frame.width, frame.height);
  for (const r of frame.damage) context.putImageData(image, 0, 0, r.x, r.y, r.width, r.height);
}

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
      case 'capabilities':
        output = { canvas: canvasSupported() };
        break;
      case 'init':
        engine = new Engine(await instantiate(data.wasm));
        presentation = createPresentation(data.canvas);
        output = null;
        break;
      case 'load':
        output = engine.load(data.t, data.archive, data.bindings, data.hash ?? null);
        break;
      case 'update':
        output = engine.update(data.request, data.bytes);
        break;
      case 'send':
        output = engine.send(data.message);
        break;
      case 'media-frame':
        output = engine.media(data.resource, data.lease, data.width, data.height, data.pixels);
        break;
      case 'media-admit':
        output = engine.admitMedia(data.snapshot);
        break;
      case 'tick':
        output = engine.tick(data.t);
        break;
    }
    const transfer = [];
    if ((output?.type === 'tick' || output?.type === 'media') && output.frame) {
      if (presentation) {
        if (output.type === 'tick' && output.requests.some((request) => request.type === 'drag-prepare')) {
          // Preparation is one completed real window/capture use. Publish its
          // lease after this same frame, not before its offscreen upload.
          present(output.frame);
          self.postMessage({ id: data.id, output }, transfer);
        } else {
          self.postMessage({ id: data.id, output }, transfer);
          present(output.frame);
        }
        return;
      } else {
        output.frame.tiles = tiles(output.frame);
        for (const tile of output.frame.tiles) transfer.push(tile.pixels.buffer);
      }
    }
    self.postMessage({ id: data.id, output }, transfer);
  } catch (error) {
    self.postMessage({ id: data.id, error: String(error) });
  }
};
