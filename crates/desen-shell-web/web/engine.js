import { decodeOutput, encodeMessage } from './wire.js';

/** One engine instance and its C ABI, owned by the worker. */
export class Engine {
  constructor(instance) {
    this.x = instance.exports;
    this.handle = this.x.desen_create();
    this.mediaLeases = new Map();
    this.nextMediaLease = 1n;
  }

  bytesAt(ptr, len) {
    return new Uint8Array(this.x.memory.buffer, ptr >>> 0, len >>> 0);
  }

  write(bytes) {
    const ptr = this.x.desen_alloc(bytes.length);
    this.bytesAt(ptr, bytes.length).set(bytes);
    return ptr;
  }

  output(len) {
    const output = decodeOutput(this.bytesAt(this.x.desen_output_ptr(this.handle), len));
    if (output.type === 'tick') {
      for (const request of output.requests) {
        if (request.type === 'media-open' || request.type === 'media-update') {
          const lease = this.nextMediaLease++;
          this.mediaLeases.set(BigInt(request.id), lease);
          request.mediaLease = lease;
        } else if (request.type === 'media-close' || request.type === 'request-cancel') {
          this.mediaLeases.delete(BigInt(request.id));
        }
      }
    }
    return output;
  }

  send(message) {
    if (message.type === 'load') this.mediaLeases.clear();
    const bytes = encodeMessage(message);
    return this.output(this.x.desen_send(this.handle, this.write(bytes), bytes.length));
  }

  /**
   * `load` (spec 09 §4.2). Without bindings or hash it goes through
   * `desen_load`; with the app's `bindings.json` bytes or the 32 bytes of
   * the hash the archive must have, it is the wire's load message.
   */
  load(t, archive, bindings = null, hash = null) {
    this.mediaLeases.clear();
    if (bindings !== null || hash !== null) return this.send({ t, type: 'load', archive, hash, bindings });
    return this.output(this.x.desen_load(this.handle, t, this.write(archive), archive.length));
  }

  /**
   * One request to the release check's shared decisions (`desen_update`):
   * a JSON object and the bytes it is about; answers the JSON object.
   */
  update(request, bytes = new Uint8Array(0)) {
    const text = new TextEncoder().encode(JSON.stringify(request));
    const len = this.x.desen_update(this.handle, this.write(text), text.length, this.write(bytes), bytes.length);
    const answer = this.bytesAt(this.x.desen_output_ptr(this.handle), len);
    return JSON.parse(new TextDecoder().decode(answer));
  }

  tick(t) {
    return this.output(this.x.desen_tick(this.handle, t));
  }

  // A renderer-only admission. These bytes never enter encodeMessage/Core.
  media(id, lease, width, height, pixels) {
    id = BigInt(id);
    if (id < 0n || id > 0xffffffffffffffffn) throw Error('invalid media resource identity');
    if (typeof lease !== 'bigint' || this.mediaLeases.get(id) !== lease) return { type: 'media', frame: null };
    if (!Number.isInteger(width) || !Number.isInteger(height) || width <= 0 || height <= 0
        || width > 0xffffffff || height > 0xffffffff || width * height * 4 > 2 ** 30
        || !(pixels instanceof Uint8Array) || pixels.length !== width * height * 4) {
      throw Error('invalid media pixel buffer');
    }
    if (typeof this.x.desen_media !== 'function') throw Error('media renderer ABI is unavailable');
    const ptr = this.write(pixels);
    const len = this.x.desen_media(this.handle, Number(id & 0xffffffffn), Number(id >> 32n),
      width, height, ptr, pixels.length);
    return this.output(len);
  }

  admitMedia(snapshot) {
    if (!(snapshot instanceof Uint8Array) || snapshot.length > 16 * 1024 * 1024 + 65536 * 12 + 16
        || typeof this.x.desen_media_admit !== 'function') throw Error('media admission ABI unavailable');
    const ptr = this.write(snapshot);
    const len = this.x.desen_media_admit(this.handle, ptr, snapshot.length);
    return JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(
      this.bytesAt(this.x.desen_output_ptr(this.handle), len)));
  }

  pixels(width, height) {
    const len = this.x.desen_pixels_len(this.handle) >>> 0;
    if (len !== width * height * 4) return null;
    const ptr = this.x.desen_pixels_ptr(this.handle) >>> 0;
    return new Uint8ClampedArray(this.x.memory.buffer, ptr, len);
  }
}

export async function compileModule(url) {
  const response = await fetch(url, { credentials: 'same-origin' });
  if (!response.ok) throw new Error(`runtime download failed (${response.status})`);
  return wasmMime(response) && typeof WebAssembly.compileStreaming === 'function'
    ? WebAssembly.compileStreaming(response)
    : WebAssembly.compile(await response.arrayBuffer());
}

export async function instantiate(source) {
  if (source instanceof WebAssembly.Module) return WebAssembly.instantiate(source, {});
  const response = await fetch(source, { credentials: 'same-origin' });
  if (!response.ok) throw new Error(`runtime download failed (${response.status})`);
  // Consume the body once. Cloning a streaming body would buffer an
  // unused full runtime; fallback is only needed for MIME/API support.
  return wasmMime(response) && typeof WebAssembly.instantiateStreaming === 'function'
    ? (await WebAssembly.instantiateStreaming(response, {})).instance
    : (await WebAssembly.instantiate(await response.arrayBuffer(), {})).instance;
}

function wasmMime(response) {
  return response.headers.get('Content-Type')?.split(';')[0].trim().toLowerCase() === 'application/wasm';
}

