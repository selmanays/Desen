// Prepared platform drag data. The caller must separately establish the real
// Core pre-DOWN eligibility before enabling native browser drag initiation.
export class OutgoingDrag {
  constructor({ files, respond, image = drawImage }) {
    this.files = files;
    this.respond = respond;
    this.image = image;
    this.epoch = 0;
    this.press = null;
    this.prepared = null;
    this.refreshing = null;
    this.active = null;
    this.retired = 0n;
  }

  pointer(event, input, id) {
    if (event.isTrusted !== true) return;
    if (input.phase === 'down' && input.button === 'primary'
        && (input.pointerType === 'mouse' || input.pointerType === 'pen')) {
      this.refusePrepared('the native drag press was replaced');
      this.press = { input: BigInt(id), pointer: input.pointer, epoch: this.epoch };
    } else if (input.phase === 'cancel' || input.phase === 'up' && input.button === 'primary') {
      this.press = null;
      if (!this.active) this.refusePrepared('the native drag press ended');
    }
  }

  prepare(offer, scale) {
    const id = BigInt(offer.id);
    if (id <= this.retired || this.active?.id === id) return false;
    const press = this.press;
    if (!press || press.epoch !== this.epoch || BigInt(offer.input) !== press.input
        || BigInt(offer.pointer) !== press.pointer || this.active) {
      // A stale output must not retire or answer a fresh Core's request ids.
      return false;
    }
    try {
      if (!['move', 'copy', 'link'].includes(offer.effect)) throw Error('invalid native drag effect');
      if (offer.imageRequired && !offer.image) throw Error('the actual drag preview layer is unavailable');
      if (!(scale > 0) || !Number.isFinite(scale)) throw Error('current drag raster scale is unavailable');
      const files = offer.files.map((file) => this.file(file));
      const text = offer.text === null ? null : offer.text;
      if (text !== null && typeof text !== 'string') throw Error('native drag text is not text');
      if (text === null && files.length === 0) throw Error('no native-exportable drag data');
      const image = this.image(offer.image, scale);
      const prepared = { id, effect: offer.effect, files, text, image, press };
      if (this.prepared?.id !== id) this.refusePrepared('native drag offer was superseded');
      else this.prepared.image.element.remove?.();
      this.prepared = prepared;
      return true;
    } catch (error) {
      if (this.prepared?.id === id) {
        this.prepared.image.element.remove?.();
        this.prepared = null;
      }
      this.fail(id, String(error));
      return false;
    }
  }

  file(file) {
    const size = BigInt(file.size);
    if (size < 0n) throw Error('negative native drag file size');
    if (!file.name || /[\\/\0]/.test(file.name) || file.name === '.' || file.name === '..') {
      throw Error('native drag file needs its actual base name');
    }
    if (file.source.type === 'bytes') {
      const bytes = file.source.bytes;
      if (!(bytes instanceof Uint8Array) || BigInt(bytes.byteLength) !== size) {
        throw Error('native drag file bytes do not match their size');
      }
      return new File([bytes], file.name, { type: file.mimeType });
    }
    if (file.source.type === 'file') {
      const grant = file.source.file;
      const actual = this.files.get(grant.reference);
      if (!actual || grant.name !== file.name || grant.mimeType !== file.mimeType
          || BigInt(grant.size) !== size || actual.name !== file.name
          || (actual.type || 'application/octet-stream') !== file.mimeType || BigInt(actual.size) !== size) {
        throw Error('native drag file reference is not the matching actual browser grant');
      }
      return actual;
    }
    throw Error('native drag file source is unavailable');
  }

  // Called synchronously INSIDE a genuine trusted dragstart, never after await.
  start(event, refresh) {
    const previous = this.prepared;
    if (event.isTrusted !== true || !event.dataTransfer || this.active || this.refreshing || !previous
        || previous.id <= this.retired
        || previous.press !== this.press || previous.press.epoch !== this.epoch) {
      event.preventDefault();
      return false;
    }
    const request = { id: previous.id, press: previous.press };
    this.prepared = null;
    previous.image.element.remove?.();
    this.refreshing = request;
    try {
      this.respond(request.id, { type: 'update', value: false });
      const ready = typeof refresh === 'function' && refresh() === true;
      const prepared = this.prepared;
      if (!ready || this.refreshing !== request || !prepared || prepared.id !== request.id
          || prepared.press !== request.press || this.press !== request.press
          || request.press.epoch !== this.epoch || prepared.id <= this.retired || this.active) {
        throw Error('the current drag preview did not refresh synchronously');
      }
      this.refreshing = null;
      const transfer = event.dataTransfer;
      transfer.effectAllowed = prepared.effect;
      if (prepared.text !== null) transfer.setData('text/plain', prepared.text);
      for (const file of prepared.files) {
        if (!transfer.items?.add(file)) throw Error('browser cannot offer the actual native file');
      }
      // Only this callback's real refreshed image, or authored hidden, is used.
      prepared.image.mount();
      transfer.setDragImage(prepared.image.element, prepared.image.x, prepared.image.y);
      this.prepared = null;
      this.active = prepared;
      this.respond(prepared.id, { type: 'update', value: true });
      return true;
    } catch (error) {
      event.preventDefault();
      try { event.dataTransfer.items?.clear(); event.dataTransfer.clearData(); } catch { /* event is cancelled */ }
      if (this.refreshing === request) this.refreshing = null;
      if (this.prepared?.id === request.id && this.prepared.press === request.press) {
        this.prepared.image.element.remove?.();
        this.prepared = null;
      }
      // A callback that reloaded Core must not retire the new request sequence.
      if (this.epoch === request.press.epoch) this.fail(request.id, String(error));
      return false;
    }
  }

  end(event) {
    if (event.isTrusted !== true || !this.active) return false;
    const active = this.active;
    this.active = null;
    this.press = null;
    active.image.element.remove?.();
    const accepted = event.dataTransfer?.dropEffect === active.effect;
    this.retired = active.id > this.retired ? active.id : this.retired;
    this.respond(active.id, { type: 'end', value: accepted });
    return true;
  }

  fail(id, message) {
    if (id <= this.retired) return;
    this.retired = id;
    this.respond(id, { type: 'error', kind: 'unsupported', message });
  }
  refusePrepared(message) {
    const prepared = this.prepared;
    if (!prepared) return;
    this.prepared = null;
    prepared.image.element.remove?.();
    this.fail(prepared.id, message);
  }
  cancel(id) {
    id = BigInt(id);
    if (this.refreshing?.id === id) {
      this.refreshing = null;
      this.retired = id > this.retired ? id : this.retired;
    }
    for (const key of ['prepared', 'active']) {
      const entry = this[key];
      if (entry?.id !== id) continue;
      this[key] = null;
      entry.image.element.remove?.();
      this.retired = id > this.retired ? id : this.retired;
    }
  }
  reset() {
    this.epoch++;
    this.refreshing = null;
    this.press = null;
    for (const key of ['prepared', 'active']) {
      const entry = this[key];
      this[key] = null;
      if (!entry) continue;
      entry.image.element.remove?.();
      this.retired = entry.id > this.retired ? entry.id : this.retired;
      this.respond(entry.id, { type: 'cancelled' });
    }
    // The new Core instance may restart its request sequence; gesture epoch
    // and the host's monotonic input ids reject old prepared outputs.
    this.retired = 0n;
  }
}

function drawImage(image, scale) {
  const canvas = document.createElement('canvas');
  let x = 0, y = 0;
  if (image) {
    const { width, height, hotspot, pixels } = image;
    if (!Number.isSafeInteger(width) || !Number.isSafeInteger(height) || width <= 0 || height <= 0
        || !Number.isSafeInteger(width * height * 4) || pixels.length !== width * height * 4
        || !Number.isFinite(hotspot.x) || !Number.isFinite(hotspot.y)) {
      throw Error('actual drag bitmap dimensions/hotspot are invalid');
    }
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext('2d');
    if (!context) throw Error('browser cannot hold the actual drag image');
    // The Rust web wire straightens premultiplied pixels, as for CursorBitmap.
    context.putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height), 0, 0);
    x = Math.round(hotspot.x / scale);
    y = Math.round(hotspot.y / scale);
  } else {
    // Explicit authored hidden; this is never a raster-failure fallback.
    canvas.width = 0;
    canvas.height = 0;
  }
  canvas.style.position = 'fixed';
  canvas.style.left = `${-(canvas.width / scale + 1)}px`;
  canvas.style.top = '0';
  canvas.style.width = `${canvas.width / scale}px`;
  canvas.style.height = `${canvas.height / scale}px`;
  return { element: canvas, x, y, mount: () => document.body.appendChild(canvas) };
}
