/** The page's endpoint of the ordered engine stream. */
export class WorkerEngine {
  constructor(worker) {
    this.worker = worker;
    this.pending = new Map();
    this.nextId = 1;
    this.ownsCanvas = false;
    this.failure = null;
    this.closed = new Promise((resolve) => { this.onClosed = resolve; });
    worker.onmessage = ({ data }) => {
      if (data.error) {
        this.close(new Error(data.error));
        return;
      }
      const reply = this.pending.get(data.id);
      if (!reply) return;
      this.pending.delete(data.id);
      reply.resolve(data.output);
    };
    worker.onerror = (event) => {
      event.preventDefault?.();
      this.close(new Error(event.message || 'engine worker failed'));
    };
    worker.onmessageerror = () => this.close(new Error('engine worker reply could not be read'));
  }

  static async create(wasm, canvas = null) {
    const worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    const engine = new WorkerEngine(worker);
    try {
      const capability = typeof canvas?.transferControlToOffscreen === 'function'
        ? engine.command({ type: 'capabilities' }) : Promise.resolve({ canvas: false });
      const [source, supported] = await Promise.race([
        Promise.all([Promise.resolve(wasm), capability]),
        engine.closed.then((error) => { throw error; }),
      ]);
      const init = { type: 'init', wasm: source };
      const transfer = [];
      if (supported.canvas) {
        // The actual worker probes support before ownership is irreversible.
        // A caller's already-used canvas keeps the main-thread transport.
        try {
          init.canvas = canvas.transferControlToOffscreen();
          transfer.push(init.canvas);
          engine.ownsCanvas = true;
        } catch { /* Keep tiles when this surface cannot be transferred. */ }
      }
      await engine.command(init, transfer);
      return engine;
    } catch (error) {
      engine.close(error);
      throw error;
    }
  }

  command(message, transfer = []) {
    if (this.failure) return Promise.reject(this.failure);
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      try {
        this.worker.postMessage({ ...message, id }, transfer);
      } catch (error) {
        this.close(error);
      }
    });
  }

  load(t, archive, bindings = null, hash = null) {
    return this.command({ type: 'load', t, archive, bindings, hash });
  }

  update(request, bytes = new Uint8Array(0)) {
    return this.command({ type: 'update', request, bytes });
  }

  send(message) {
    return this.command({ type: 'send', message });
  }

  media(id, lease, width, height, pixels) {
    if (!(pixels instanceof Uint8Array)) throw Error('invalid media pixels');
    if (!(pixels.buffer instanceof ArrayBuffer) || pixels.byteOffset !== 0 || pixels.byteLength !== pixels.buffer.byteLength) {
      pixels = Uint8Array.from(pixels);
    }
    return this.command({ type: 'media-frame', resource: id, lease, width, height, pixels }, [pixels.buffer]);
  }

  admitMedia(snapshot) {
    if (!(snapshot instanceof Uint8Array)) throw Error('invalid media metadata');
    if (!(snapshot.buffer instanceof ArrayBuffer) || snapshot.byteOffset !== 0 || snapshot.byteLength !== snapshot.buffer.byteLength) {
      snapshot = Uint8Array.from(snapshot);
    }
    return this.command({ type: 'media-admit', snapshot }, [snapshot.buffer]);
  }

  tick(t) {
    return this.command({ type: 'tick', t });
  }

  close(error = new Error('engine worker closed')) {
    if (this.failure) return;
    this.failure = error;
    this.onClosed(error);
    this.worker.terminate();
    for (const reply of this.pending.values()) reply.reject(error);
    this.pending.clear();
  }
}
