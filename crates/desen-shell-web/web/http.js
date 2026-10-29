import { CredentialStore } from './credentials.js';

// The web shell's HTTP transport (spec 09 §5.4, §4.6): it sends the core's
// `http` requests and answers each with `response` parts. A request goes
// out with fetch, or as a WebSocket when its stream is `websocket`.
//
// The shell never retries and never uses the HTTP cache; the browser
// follows redirects (09 §5.4 item 8). fetch reports no upload progress, so
// no `progress` part is sent.

// setTimeout's largest delay; a longer timeout is waited out in steps.
const MAX_DELAY = 2 ** 31 - 1;

const utf8 = new TextEncoder();

// Plain http only reaches the loopback hosts (09 §5.4 item 7).
const LOOPBACK = new Set(['localhost', '127.0.0.1', '[::1]']);

// Whether the shell may send to `url`: https, or http on a loopback host.
// A request to any other address is never sent (09 §12.2 item 1).
export function sendable(url) {
  try {
    const { protocol, hostname } = new URL(url);
    return protocol === 'https:' || (protocol === 'http:' && LOOPBACK.has(hostname));
  } catch {
    return false;
  }
}

// A name or filename in a multipart Content-Disposition, escaped as the
// HTML standard escapes form data: CR, LF and '"'.
function escapeField(text) {
  return text.replace(/\r/g, '%0D').replace(/\n/g, '%0A').replace(/"/g, '%22');
}

export class HttpTransport {
  /**
   * `respond(id, part)` delivers one response part. `files` maps File
   * references to the files the user gave the shell (09 §5.6).
   * `credentials` maps slots to their values, the shell's store (09 §5.4
   * item 3). `fetch`, `WebSocket`, `setTimeout`, `clearTimeout` and
   * `random` (fills a byte array) default to the page's.
   */
  constructor({
    respond,
    files = new Map(),
    credentials = new CredentialStore(),
    fetch = (url, init) => globalThis.fetch(url, init),
    WebSocket = globalThis.WebSocket,
    setTimeout = (callback, ms) => globalThis.setTimeout(callback, ms),
    clearTimeout = (handle) => globalThis.clearTimeout(handle),
    random = (bytes) => globalThis.crypto.getRandomValues(bytes),
  }) {
    this.respond = respond;
    this.files = files;
    this.credentials = credentials;
    this.fetch = fetch;
    this.WebSocket = WebSocket;
    this.setTimeout = setTimeout;
    this.clearTimeout = clearTimeout;
    this.random = random;
    // Request id → its entry while the request can still answer.
    this.active = new Map();
  }

  storeCredential(slot, value, persist) {
    if (typeof this.credentials.store === 'function') this.credentials.store(slot, value, persist);
    else this.credentials.set(slot, value);
  }

  clearCredentials(slots) {
    if (typeof this.credentials.clearSlots === 'function') this.credentials.clearSlots(slots);
    else for (const slot of slots) this.credentials.delete(slot);
  }

  /** Sends an `http` request (its wire shape, web/wire.js). */
  send(q) {
    const entry = { stop: () => {} };
    this.active.set(q.id, entry);
    const live = () => this.active.get(q.id) === entry;
    const part = (value) => {
      if (live()) this.respond(q.id, value);
    };
    // The last part: the request answers nothing after it.
    const last = (value) => {
      if (!live()) return;
      this.active.delete(q.id);
      entry.stop();
      this.respond(q.id, value);
    };
    if (!sendable(q.url)) {
      last({ type: 'error', reason: 'network' });
    } else if (q.stream === 'websocket') {
      this.openSocket(q, entry, live, part, last);
    } else {
      this.fetchRequest(q, entry, live, part, last);
    }
  }

  /**
   * `http-cancel` (09 §4.6 item 2): the request stops and answers nothing
   * more. Ids of finished or unknown requests are ignored.
   */
  cancel(id) {
    const entry = this.active.get(id);
    if (!entry) return;
    this.active.delete(id);
    entry.stop();
  }

  // Calls `fire` after `ms`; returns the function that disarms it.
  arm(ms, fire) {
    let handle;
    const wait = (left) => {
      const next = () => (left > MAX_DELAY ? wait(left - MAX_DELAY) : fire());
      handle = this.setTimeout(next, Math.min(left, MAX_DELAY));
    };
    wait(ms);
    return () => this.clearTimeout(handle);
  }

  async fetchRequest(q, entry, live, part, last) {
    const controller = new AbortController();
    // `timeout` runs until the head arrives (09 §5.4 item 6).
    const disarm = this.arm(q.timeout, () => last({ type: 'error', reason: 'timeout' }));
    entry.stop = () => {
      disarm();
      controller.abort();
    };
    let response;
    try {
      const headers = this.headersOf(q);
      const body = this.bodyOf(q.body, headers);
      response = await this.fetch(q.url, {
        method: q.method.toUpperCase(),
        headers,
        body,
        credentials: q.cookies ? 'include' : 'omit',
        cache: 'no-store',
        redirect: 'follow',
        signal: controller.signal,
      });
    } catch {
      last({ type: 'error', reason: 'network' });
      return;
    }
    if (!live()) return;
    disarm();
    entry.stop = () => controller.abort();
    const headers = [];
    response.headers.forEach((value, name) => headers.push({ name, value }));
    part({ type: 'head', status: response.status, headers });
    try {
      const reader = response.body?.getReader();
      while (reader) {
        const { done, value } = await reader.read();
        if (!live()) return;
        if (done) break;
        if (value.length > 0) part({ type: 'chunk', bytes: value });
      }
      last({ type: 'end' });
    } catch {
      last({ type: 'error', reason: 'network' });
    }
  }

  // The request's headers, then a header for each credential slot the
  // store has a value for.
  headersOf(q) {
    const headers = q.headers.map((h) => [h.name, h.value]);
    for (const { slot, header, format } of q.credentials) {
      const value = this.credentials.get(slot);
      // split and join: a value is never read as a replacement pattern.
      if (value !== undefined) headers.push([header, format.split('{value}').join(value)]);
    }
    return headers;
  }

  // A multipart body sets its own Content-Type, which carries the
  // boundary; any other Content-Type header gives way to it.
  bodyOf(body, headers) {
    if (body === null) return undefined;
    if (body.type === 'bytes') return body.bytes;
    const nonce = Array.from(this.random(new Uint8Array(16)), (b) => b.toString(16).padStart(2, '0'));
    const boundary = `desen-${nonce.join('')}`;
    const chunks = [];
    for (const p of body.parts) {
      let disposition = `form-data; name="${escapeField(p.name)}"`;
      if (p.filename !== null) disposition += `; filename="${escapeField(p.filename)}"`;
      if (/[\r\n]/.test(p.mimeType)) throw new Error('a part type cannot hold a line break');
      const head = `--${boundary}\r\nContent-Disposition: ${disposition}\r\nContent-Type: ${p.mimeType}\r\n\r\n`;
      chunks.push(utf8.encode(head));
      chunks.push(this.contentOf(p.content));
      chunks.push(utf8.encode('\r\n'));
    }
    chunks.push(utf8.encode(`--${boundary}--\r\n`));
    for (let i = headers.length - 1; i >= 0; i--) {
      if (headers[i][0].toLowerCase() === 'content-type') headers.splice(i, 1);
    }
    headers.push(['Content-Type', `multipart/form-data; boundary=${boundary}`]);
    return new Blob(chunks);
  }

  // A file part streams from the file the shell holds (09 §5.4 item 2); a
  // file the shell does not hold goes with its bytes, if it has them.
  contentOf(content) {
    if (content.type === 'bytes') return content.bytes;
    const held = this.files.get(content.file.reference);
    if (held) return held;
    if (content.file.bytes !== null) return content.file.bytes;
    throw new Error(`no file ${content.file.reference} to send`);
  }

  // A WebSocket (09 §4.6 item 3): the handshake is the head, each message
  // received is a chunk, a normal close is the end and any other close an
  // error. The body is the one message the shell sends, after the
  // handshake (04 §12.3 item 3).
  openSocket(q, entry, live, part, last) {
    let socket;
    try {
      if (q.body !== null && q.body.type !== 'bytes') throw new Error('a WebSocket takes no multipart body');
      socket = new this.WebSocket(q.url.replace(/^https:/i, 'wss:').replace(/^http:/i, 'ws:'));
      socket.binaryType = 'arraybuffer';
    } catch {
      last({ type: 'error', reason: 'network' });
      return;
    }
    const disarm = this.arm(q.timeout, () => last({ type: 'error', reason: 'timeout' }));
    entry.stop = () => {
      disarm();
      socket.close(1000);
    };
    socket.onopen = () => {
      if (!live()) return;
      disarm();
      // Browsers show neither the handshake's status nor its headers; a
      // completed handshake is 101 Switching Protocols.
      part({ type: 'head', status: 101, headers: [] });
      if (q.body !== null) socket.send(new TextDecoder().decode(q.body.bytes));
    };
    socket.onmessage = (event) => {
      const bytes = typeof event.data === 'string' ? utf8.encode(event.data) : new Uint8Array(event.data);
      part({ type: 'chunk', bytes });
    };
    socket.onclose = (event) => {
      last(event.wasClean && event.code === 1000 ? { type: 'end' } : { type: 'error', reason: 'network' });
    };
  }
}
