// Completed Core transport authority is consumed only by a genuine native
// callback. The browser listener itself is never a semantic transfer grant.
export class OutgoingDrag {
  constructor({ files, respond, image = drawImage, backing = new BrowserDragFiles() }) {
    this.files = files;
    this.respond = respond;
    this.image = image;
    this.backing = backing;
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
    if (offer.type === 'drag-prepare' && this.prepared?.id === id && this.prepared.reservation) {
      return false; // a completed press's actual pixels cannot be replaced
    }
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
      // Validate the whole offer before any asynchronous file is allocated.
      for (const descriptor of offer.files) this.file(descriptor, false);
      const text = offer.text === null ? null : offer.text;
      if (text !== null && typeof text !== 'string') throw Error('native drag text is not text');
      if (text === null && offer.files.length === 0) throw Error('no native-exportable drag data');
      const image = this.image(offer.image, scale);
      let reservation = null;
      if (offer.type === 'drag-prepare') {
        if (!Array.isArray(offer.toLocal) || offer.toLocal.length !== 9
            || !offer.toLocal.every(Number.isFinite) || !Number.isFinite(offer.slop) || offer.slop < 0
            || !Number.isFinite(offer.press?.x) || !Number.isFinite(offer.press?.y)) {
          throw Error('the completed Core drag constraint is unavailable');
        }
        reservation = { sourceEpoch: BigInt(offer.sourceEpoch),
          press: Object.freeze({ ...offer.press }), slop: offer.slop,
          toLocal: Object.freeze([...offer.toLocal]), crossed: false };
      }
      const files = offer.files.map((file) => this.file(file));
      const asynchronous = files.some((file) => typeof file?.then === 'function');
      const prepared = { id, effect: offer.effect, files: asynchronous ? null : files,
        descriptors: offer.files, leases: [], text, image, press, reservation };
      if (this.prepared?.id !== id) this.refusePrepared('native drag offer was superseded');
      else this.release(this.prepared);
      this.prepared = prepared;
      if (asynchronous) {
        Promise.allSettled(files).then((results) => {
          prepared.leases = results.filter((r) => r.status === 'fulfilled' && r.value?.release)
            .map((r) => r.value);
          const error = results.find((r) => r.status === 'rejected');
          if (this.prepared !== prepared || this.press !== press || press.epoch !== this.epoch
              || id <= this.retired || error) {
            this.release(prepared);
            if (this.prepared === prepared) {
              this.prepared = null;
              this.fail(id, String(error?.reason || 'the byte file preparation was retired'));
            }
            return;
          }
          prepared.files = results.map((r) => r.value.file || r.value);
        });
      }
      return true;
    } catch (error) {
      if (this.prepared?.id === id) {
        this.release(this.prepared);
        this.prepared = null;
      }
      this.fail(id, String(error));
      return false;
    }
  }

  file(file, stage = true) {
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
      return stage ? this.backing.stage(file) : null;
    }
    if (file.source.type === 'file') {
      const grant = file.source.file;
      const actual = this.files.get(grant.reference);
      if (!actual || grant.name !== file.name || grant.mimeType !== file.mimeType
          || BigInt(grant.size) !== size || actual.name.normalize('NFC') !== file.name
          || (actual.type || 'application/octet-stream').normalize('NFC') !== file.mimeType || BigInt(actual.size) !== size) {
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
    this.release(previous);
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
      return this.commit(event, prepared, true);
    } catch (error) {
      event.preventDefault();
      try { event.dataTransfer.items?.clear(); event.dataTransfer.clearData(); } catch { /* event is cancelled */ }
      if (this.refreshing === request) this.refreshing = null;
      if (this.prepared?.id === request.id && this.prepared.press === request.press) {
        this.release(this.prepared);
        this.prepared = null;
      }
      // A callback that reloaded Core must not retire the new request sequence.
      if (this.epoch === request.press.epoch) this.fail(request.id, String(error));
      return false;
    }
  }

  // Only real platform points are observed. This applies the Core-issued
  // inverse/threshold; it does not repeat hit testing or choose a source.
  observeDevicePoint(point) {
    const reservation = this.prepared?.reservation;
    const local = reservation && pointerInOwner(reservation, point);
    if (!local) return null;
    const x = local.x - reservation.press.x, y = local.y - reservation.press.y;
    reservation.crossed ||= x * x + y * y > reservation.slop * reservation.slop;
    return local;
  }

  // This is completed Core preparation authority, consumed inside the one
  // trusted native callback. There is no late Promise/refresh permission.
  startReserved(event, devicePoint) {
    const prepared = this.prepared;
    if (event.isTrusted !== true || !event.dataTransfer || this.active || this.refreshing
        || !prepared?.reservation || prepared.id <= this.retired
        || prepared.press !== this.press || prepared.press.epoch !== this.epoch) {
      event.preventDefault(); return false;
    }
    if (prepared.files === null) {
      this.refusePrepared('the native callback preceded actual file preparation');
      event.preventDefault(); return false;
    }
    const position = this.observeDevicePoint(devicePoint);
    if (!position || !prepared.reservation.crossed) {
      event.preventDefault(); return false;
    }
    try {
      return this.commit(event, prepared, { record: [
        ['kind', 'native-drag-begin'], ['input', prepared.press.input.toString()],
        ['pointer', prepared.press.pointer.toString()],
        ['source-epoch', prepared.reservation.sourceEpoch.toString()],
        ['position', { record: [['x', position.x], ['y', position.y]] }],
      ] });
    } catch (error) {
      event.preventDefault();
      try { event.dataTransfer.items?.clear(); event.dataTransfer.clearData(); } catch { /* cancelled callback */ }
      if (this.prepared === prepared) this.prepared = null;
      if (this.active === prepared) this.active = null;
      this.release(prepared);
      if (prepared.press.epoch === this.epoch) this.fail(prepared.id, String(error));
      return false;
    }
  }

  commit(event, prepared, begin) {
    if (prepared.files === null) throw Error('native files are not prepared');
    for (let i = 0; i < prepared.descriptors.length; i++) {
      const descriptor = prepared.descriptors[i];
      if (descriptor.source.type === 'file' && this.file(descriptor) !== prepared.files[i]) {
        throw Error('the original browser file grant was retired');
      }
    }
    const transfer = event.dataTransfer;
    transfer.effectAllowed = prepared.effect;
    if (prepared.text !== null) transfer.setData('text/plain', prepared.text);
    for (const file of prepared.files) {
      if (!transfer.items?.add(file)) throw Error('browser cannot offer the actual native file');
    }
    prepared.image.mount();
    transfer.setDragImage(prepared.image.element, prepared.image.x, prepared.image.y);
    this.prepared = null;
    this.active = prepared;
    prepared.handed = true;
    this.respond(prepared.id, { type: 'update', value: begin });
    return true;
  }

  end(event) {
    if (event.isTrusted !== true || !this.active) return false;
    const active = this.active;
    this.active = null;
    this.press = null;
    this.release(active);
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
  release(entry) {
    entry.image.element.remove?.();
    for (const lease of entry.leases.splice(0)) lease.release(entry.handed === true);
  }
  refusePrepared(message) {
    const prepared = this.prepared;
    if (!prepared) return;
    this.prepared = null;
    this.release(prepared);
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
      this.release(entry);
      this.retired = id > this.retired ? id : this.retired;
    }
  }
  reset(notify = true) {
    this.epoch++;
    this.refreshing = null;
    this.press = null;
    for (const key of ['prepared', 'active']) {
      const entry = this[key];
      this[key] = null;
      if (!entry) continue;
      this.release(entry);
      this.retired = entry.id > this.retired ? entry.id : this.retired;
      if (notify) this.respond(entry.id, { type: 'cancelled' });
    }
    // The new Core instance may restart its request sequence; gesture epoch
    // and the host's monotonic input ids reject old prepared outputs.
    this.retired = 0n;
    this.backing.reset();
  }
}

// Chromium's native transfer serializes backed Files, not arbitrary Blob-backed
// File wrappers. Temporary browser storage supplies that platform custody.
// Completed exports remain readable until their package closes; repeated equal
// content shares one snapshot. Failed/cancelled preparations release their copy.
class BrowserDragFiles {
  constructor() { this.cache = new Map(); }

  async stage(descriptor) {
    const cache = this.cache;
    const digest = async (bytes) => [...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))]
      .map((byte) => byte.toString(16).padStart(2, '0')).join('');
    const hash = await digest(descriptor.source.bytes);
    if (cache !== this.cache) throw Error('the byte-file owner closed during preparation');
    const key = JSON.stringify([descriptor.name, descriptor.mimeType, hash]);
    let pending = cache.get(key);
    if (!pending) {
      pending = this.create(descriptor, hash, digest);
      cache.set(key, pending);
      pending.catch(() => { if (cache.get(key) === pending) cache.delete(key); });
    }
    const held = await pending;
    if (cache !== this.cache) throw Error('the byte-file owner closed during preparation');
    held.references++;
    let released = false;
    return { file: held.file, release: (handed) => {
      if (released) return;
      released = true;
      held.handed ||= handed;
      if (--held.references === 0 && !held.handed) {
        if (cache.get(key) === pending) cache.delete(key);
        held.remove();
      }
    } };
  }

  async create(descriptor, hash, digest) {
    const request = globalThis.webkitRequestFileSystem;
    if (!request) throw Error('the browser has no native byte-file backing capability');
    const call = (body) => new Promise((resolve, reject) => body(resolve, reject));
    const fs = await call((yes, no) => request.call(globalThis, 0, Number(descriptor.size), yes, no));
    const directory = await call((yes, no) => fs.root.getDirectory(`desen-drag-${crypto.randomUUID()}`,
      { create: true, exclusive: true }, yes, no));
    const remove = () => directory.removeRecursively(() => {}, () => {});
    try {
      const entry = await call((yes, no) => directory.getFile(descriptor.name, { create: true, exclusive: true }, yes, no));
      const writer = await call((yes, no) => entry.createWriter(yes, no));
      await call((yes, no) => {
        writer.onwriteend = yes;
        writer.onerror = () => no(writer.error || Error('native byte-file write failed'));
        writer.write(new Blob([descriptor.source.bytes], { type: descriptor.mimeType }));
      });
      const file = await call((yes, no) => entry.file(yes, no));
      if (file.name !== descriptor.name || BigInt(file.size) !== BigInt(descriptor.size)
          || (file.type || 'application/octet-stream') !== descriptor.mimeType
          || await digest(await file.arrayBuffer()) !== hash) {
        throw Error('the browser could not preserve the actual native file metadata and bytes');
      }
      return { file, references: 0, handed: false, remove };
    } catch (error) { remove(); throw error; }
  }

  reset() {
    const retired = this.cache;
    this.cache = new Map();
    for (const entry of retired.values()) entry.then((held) => held.remove(), () => {});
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

function pointerInOwner(reservation, point) {
  if (!point || !Number.isFinite(point.x) || !Number.isFinite(point.y)) return null;
  const m = reservation.toLocal, x = point.x, y = point.y;
  const w = m[6] * x + m[7] * y + m[8];
  if (!Number.isFinite(w) || w === 0) return null;
  const local = { x: (m[0] * x + m[1] * y + m[2]) / w,
    y: (m[3] * x + m[4] * y + m[5]) / w };
  return Number.isFinite(local.x) && Number.isFinite(local.y) ? local : null;
}
