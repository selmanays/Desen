/** The page's endpoint of the ordered engine stream. */
export class WorkerEngine {
  constructor(worker) {
    this.worker = worker;
    this.pending = new Map();
    this.nextId = 1;
    this.failure = null;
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

  static async create(wasm) {
    const worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    const engine = new WorkerEngine(worker);
    await engine.command({ type: 'init', wasm });
    return engine;
  }

  command(message) {
    if (this.failure) return Promise.reject(this.failure);
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      try {
        this.worker.postMessage({ ...message, id });
      } catch (error) {
        this.close(error);
      }
    });
  }

  load(t, archive, bindings = null) {
    return this.command({ type: 'load', t, archive, bindings });
  }

  send(message) {
    return this.command({ type: 'send', message });
  }

  tick(t) {
    return this.command({ type: 'tick', t });
  }

  close(error = new Error('engine worker closed')) {
    if (this.failure) return;
    this.failure = error;
    this.worker.terminate();
    for (const reply of this.pending.values()) reply.reject(error);
    this.pending.clear();
  }
}
