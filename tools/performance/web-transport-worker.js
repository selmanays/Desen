// Developer-only readback, performed after the comparison's timing loop.
import './worker.js';

const handle = self.onmessage;
let canvas;
self.onmessage = async (event) => {
  const { data } = event;
  if (data.type === 'init') canvas = data.canvas;
  if (data.type !== 'benchmark-pixels') return handle(event);
  try {
    const pixels = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
    self.postMessage({ id: data.id, output: { pixels } }, [pixels.buffer]);
  } catch (error) {
    self.postMessage({ id: data.id, error: String(error) });
  }
};
