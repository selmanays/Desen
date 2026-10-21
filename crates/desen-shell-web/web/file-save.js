// File saves (09 §5.3, §12.3–§12.4): binary contents or a credential-free
// secure download, committed to a chosen file where the browser supports it.

import { sendable } from './http.js';

function saveBlob(blob, name) {
  const link = document.createElement('a');
  const url = URL.createObjectURL(blob);
  link.download = name;
  link.href = url;
  try {
    link.click();
  } finally {
    setTimeout(() => URL.revokeObjectURL(url), 0);
  }
}

function downloadable(source) {
  try {
    const url = new URL(source);
    const authority = /^[a-z][a-z0-9+.-]*:\/\/([^/?#]*)/i.exec(source)?.[1];
    return authority !== undefined && !authority.includes('@')
      && sendable(source) && !url.username && !url.password;
  } catch {
    return false;
  }
}

export class FileSaver {
  constructor({
    respond,
    fetch = (url, options) => globalThis.fetch(url, options),
    pick = typeof globalThis.showSaveFilePicker === 'function'
      ? globalThis.showSaveFilePicker.bind(globalThis) : null,
  }) {
    this.respond = respond;
    this.fetch = fetch;
    this.pick = pick;
    this.active = new Map();
  }

  send(request) {
    const entry = { controller: new AbortController(), writer: null };
    this.active.set(request.id, entry);
    this.save(request, entry);
  }

  cancel(id) {
    const entry = this.active.get(id);
    if (!entry) return;
    this.active.delete(id);
    entry.controller.abort();
    entry.writer?.abort().catch(() => {});
  }

  async save(request, entry) {
    const live = () => this.active.get(request.id) === entry;
    const finish = (part) => {
      if (!live()) return;
      this.active.delete(request.id);
      entry.controller.abort();
      this.respond(request.id, part);
    };
    let closed = false;
    try {
      if ((request.content === null) === (request.url === null)) {
        throw new Error('file save needs exactly one content source');
      }
      if (request.url !== null && !downloadable(request.url)) {
        finish({ type: 'error', kind: 'denied', message: 'file downloads require HTTPS or loopback HTTP' });
        return;
      }
      // Open the platform picker in the gesture before awaiting network work.
      if (this.pick) {
        const file = await this.pick({ suggestedName: request.name });
        if (!live()) return;
        entry.writer = await file.createWritable();
        if (!live()) return;
      }
      const chunks = [];
      const write = async (bytes) => {
        if (entry.writer) await entry.writer.write(bytes);
        else chunks.push(bytes);
      };
      if (request.content !== null) {
        await write(request.content);
      } else {
        const response = await this.fetch(request.url, {
          method: 'GET', credentials: 'omit', referrerPolicy: 'no-referrer',
          redirect: 'error', signal: entry.controller.signal,
        });
        if (!live()) return;
        if (!response.ok) throw new Error(`file download returned HTTP ${response.status}`);
        const total = Number(response.headers.get('content-length'));
        let received = 0;
        const reader = response.body?.getReader();
        if (reader) {
          for (;;) {
            const { done, value } = await reader.read();
            if (!live()) return;
            if (done) break;
            await write(value);
            received += value.byteLength;
            if (live() && Number.isFinite(total) && total > 0) {
              this.respond(request.id, { type: 'update', value: { record: [['progress', Math.min(1, received / total)]] } });
            }
          }
        } else {
          const bytes = new Uint8Array(await response.arrayBuffer());
          if (!live()) return;
          await write(bytes);
        }
        if (live()) this.respond(request.id, { type: 'update', value: { record: [['progress', 1]] } });
      }
      if (!live()) return;
      if (entry.writer) await entry.writer.close();
      else saveBlob(new Blob(chunks), request.name);
      closed = true;
      finish({ type: 'end', value: null });
    } catch (error) {
      finish(error.name === 'AbortError' ? { type: 'cancelled' } : {
        type: 'error', kind: ['NotAllowedError', 'SecurityError'].includes(error.name) ? 'denied' : 'network',
        message: String(error),
      });
    } finally {
      if (entry.writer && !closed) await entry.writer.abort().catch(() => {});
    }
  }
}
