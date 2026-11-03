// Decoder-owned pixels stay in the shell/renderer, never in Core's messages.
// These mirror the existing renderer MAX_SIDE and shell MAX_BUFFER_BYTES.
const MAX_SIDE = 1 << 15;
const MAX_BUFFER_BYTES = 1 << 30;

export class MediaFrames {
  constructor({ engine, deliver, ordered = (work) => work(), document = globalThis.document,
    createImageBitmap = globalThis.createImageBitmap?.bind(globalThis) }) {
    this.engine = engine;
    this.deliver = deliver;
    this.ordered = ordered;
    this.document = document;
    this.createBitmap = createImageBitmap;
    this.epoch = 0;
    this.canvas = null;
    this.context = null;
  }

  async present(id, source, { width, height, lease, isCurrent }) {
    const epoch = this.epoch;
    const current = () => epoch === this.epoch && isCurrent();
    if (!current()) return false;
    if (!Number.isInteger(width) || !Number.isInteger(height) || width <= 0 || height <= 0
        || width > MAX_SIDE || height > MAX_SIDE || width * height * 4 > MAX_BUFFER_BYTES) {
      throw Error('decoded media frame exceeds the existing renderer capacity');
    }
    if (typeof lease !== 'bigint' || typeof this.engine.media !== 'function') {
      throw Error('media renderer admission is unavailable');
    }
    let bitmap = null;
    try {
      // A browser that supports ImageBitmap gives this operation an owned
      // snapshot. Older browsers synchronously read the actual video element.
      if (this.createBitmap) bitmap = await this.createBitmap(source);
      if (!current()) return false;
      if (bitmap && (bitmap.width !== width || bitmap.height !== height)) {
        throw Error('decoded media dimensions changed during capture');
      }
      if (!this.canvas) {
        this.canvas = this.document.createElement('canvas');
        this.context = this.canvas.getContext('2d', { alpha: true, colorSpace: 'srgb', willReadFrequently: true });
        if (!this.context) throw Error('media pixel capture has no 2D context');
      }
      if (this.canvas.width !== width || this.canvas.height !== height) {
        this.canvas.width = width; this.canvas.height = height;
      }
      this.context.clearRect(0, 0, width, height);
      this.context.drawImage(bitmap ?? source, 0, 0, width, height);
      // drawImage has synchronously copied the snapshot. Do not retain a
      // decoder/GPU handle while an unrelated ordered file read is pending.
      if (bitmap) { bitmap.close(); bitmap = null; }
      const image = this.context.getImageData(0, 0, width, height, { colorSpace: 'srgb' });
      if (!(image.data instanceof Uint8ClampedArray) || image.data.length !== width * height * 4) {
        throw Error('media capture did not return actual RGBA8 pixels');
      }
      // ImageData is straight-alpha. The general renderer resource is
      // premultiplied sRGB RGBA8; retain only that owned pixel buffer.
      const pixels = new Uint8Array(image.data.buffer, image.data.byteOffset, image.data.byteLength);
      for (let i = 0; i < pixels.length; i += 4) {
        const alpha = pixels[i + 3];
        for (let c = 0; c < 3; c++) pixels[i + c] = Math.floor((pixels[i + c] * alpha + 127) / 255);
      }
      if (!current()) return false;
      return await this.ordered(async () => {
        if (!current()) return false;
        const output = await this.engine.media(id, lease, width, height, pixels);
        if (!current()) return false;
        if (!output || output.type !== 'media') throw Error('invalid media-only renderer reply');
        if (output.frame) this.deliver(output);
        return output.frame !== null;
      });
    } finally {
      // Every successful bitmap construction has one release, including
      // cancellation, stale revision, renderer refusal and worker failure.
      bitmap?.close();
    }
  }

  reset() {
    this.epoch++;
    if (this.canvas) { this.canvas.width = 0; this.canvas.height = 0; }
    this.canvas = null;
    this.context = null;
  }
}
