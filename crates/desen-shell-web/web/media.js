// Browser-owned media decoding (schema02 ME1–ME6; spec09 §3.5/§5.7).
// Core validates the effective binding's media origins before issuing a
// request. The browser uses only real file grants or credential-free Blobs.
// Decoded frames go to the renderer sink, never to Core's data messages.

function settings(value) {
  if (!value || typeof value.playing !== 'boolean' || typeof value.loop !== 'boolean'
      || typeof value.muted !== 'boolean' || !Number.isFinite(value.volume)
      || value.volume < 0 || value.volume > 1 || !Number.isFinite(value.rate)
      || value.rate < 0.25 || value.rate > 4
      || value.time !== null && (!Number.isFinite(value.time) || value.time < 0)) {
    throw Error('invalid media settings');
  }
  return { ...value };
}

function secureURL(source) {
  const url = new URL(source);
  const authority = /^[a-z][a-z0-9+.-]*:\/\/([^/?#]*)/i.exec(source)?.[1];
  if (url.protocol !== 'https:' || url.username || url.password
      || authority === undefined || authority.includes('@')) throw Error('invalid media URL');
  return url;
}

function milliseconds(seconds) {
  return Number.isFinite(seconds) && seconds >= 0 ? seconds * 1000 : null;
}

export class MediaLifecycle {
  constructor({
    files, respond,
    fetch = (url, init) => globalThis.fetch(url, init),
    mediaElement = (kind) => document.createElement(kind),
    createObjectURL = (blob) => URL.createObjectURL(blob),
    revokeObjectURL = (url) => URL.revokeObjectURL(url),
    requestAnimationFrame = (callback) => globalThis.requestAnimationFrame(callback),
    cancelAnimationFrame = (id) => globalThis.cancelAnimationFrame(id),
    // Root must connect this to the actual Worker/Host media resource owner.
    // isCurrent() also expires after seek/settings updates during async copy.
    mediaFrame = null,
    admitSource = null,
  }) {
    this.files = files;
    this.respond = respond;
    this.fetch = fetch;
    this.mediaElement = mediaElement;
    this.createObjectURL = createObjectURL;
    this.revokeObjectURL = revokeObjectURL;
    this.requestFrame = requestAnimationFrame;
    this.cancelFrame = cancelAnimationFrame;
    this.mediaFrame = mediaFrame;
    this.admitSource = admitSource;
    this.entries = new Map();
  }

  current(entry) {
    return this.entries.get(entry.id) === entry && !entry.closed;
  }

  open(request) {
    this.close(request.id);
    const entry = {
      id: request.id, kind: request.kind, settings: null, element: null, url: null,
      renderLease: request.mediaLease, refreshPending: false, needsAdmission: true,
      controller: new AbortController(), listeners: [], closed: false, failed: false,
      revision: 0, playRevision: 0, pendingTime: null, seekGoal: null, seeking: false,
      waiting: false, blocked: false, ended: false, last: null,
      playPending: false, framePending: false, frameHandle: null,
    };
    this.entries.set(entry.id, entry);
    try {
      entry.settings = settings(request.settings);
      entry.pendingTime = entry.settings.time;
      if (!['audio', 'video'].includes(entry.kind)) throw Error('invalid media kind');
      if (entry.kind === 'video' && typeof this.mediaFrame !== 'function') {
        throw Error('media renderer bridge is unavailable');
      }
      const media = entry.element = this.mediaElement(entry.kind);
      media.preload = 'auto';
      media.controls = false;
      media.playsInline = true;
      this.listen(entry);
      this.snapshot(entry, 'loading');
      this.source(entry, request.source).catch(() => this.fail(entry));
    } catch {
      this.fail(entry);
    }
  }

  async source(entry, source) {
    let blob;
    if (source?.kind === 'file') {
      const descriptor = source.file;
      blob = descriptor && this.files.get(descriptor.reference);
      if (!(blob instanceof Blob) || BigInt(blob.size) !== descriptor.size
          || blob.name !== descriptor.name
          || (blob.type || 'application/octet-stream') !== descriptor.mimeType) {
        throw Error('media file grant is unavailable');
      }
    } else if (source?.kind === 'content') {
      if (!(source.bytes instanceof Uint8Array) || typeof source.mimeType !== 'string') {
        throw Error('invalid media content');
      }
      blob = new Blob([source.bytes], { type: source.mimeType });
    } else if (source?.kind === 'url') {
      const url = secureURL(source.url);
      const response = await this.fetch(url.href, {
        signal: entry.controller.signal, credentials: 'omit',
        referrerPolicy: 'no-referrer', redirect: 'error', cache: 'no-store',
      });
      if (!this.current(entry)) return;
      if (!response.ok || response.redirected || ['opaque', 'opaqueredirect'].includes(response.type)) {
        throw Error('media fetch failed');
      }
      if (response.url && secureURL(response.url).origin !== url.origin) throw Error('media redirect');
      // The browser owns this body/Blob. No decoded bytes cross this path.
      blob = await response.blob();
    } else {
      throw Error('invalid media source');
    }
    if (!this.current(entry) || entry.failed) return;
    if (typeof this.admitSource !== 'function') throw Error('media source admission is unavailable');
    const admitted = await this.admitSource(blob, { isCurrent: () => this.current(entry) && !entry.failed });
    if (!this.current(entry) || entry.failed) return;
    entry.url = this.createObjectURL(admitted);
    entry.element.src = entry.url;
    entry.element.load();
    this.apply(entry);
  }

  listen(entry) {
    const listen = (name, callback) => {
      const guarded = () => {
        if (!this.current(entry) || entry.failed) return;
        callback();
      };
      entry.listeners.push([name, guarded]);
      entry.element.addEventListener(name, guarded);
    };
    for (const name of ['loadedmetadata', 'loadeddata', 'canplay', 'durationchange', 'resize']) {
      listen(name, () => {
        entry.waiting = false;
        this.apply(entry);
        this.snapshot(entry);
        this.present(entry);
      });
    }
    listen('playing', () => {
      entry.waiting = false;
      entry.blocked = false;
      entry.ended = false;
      this.snapshot(entry);
      this.present(entry);
      this.scheduleFrame(entry);
    });
    listen('waiting', () => { entry.waiting = true; this.snapshot(entry); });
    listen('pause', () => { this.cancelScheduledFrame(entry); this.snapshot(entry); });
    listen('timeupdate', () => this.snapshot(entry));
    listen('seeking', () => {
      entry.seeking = true;
      entry.revision++;
      entry.last = null;
      this.snapshot(entry);
    });
    listen('seeked', () => {
      if (entry.element.seeking) return;
      entry.seeking = false;
      if (entry.pendingTime === entry.seekGoal) entry.pendingTime = null;
      entry.seekGoal = null;
      this.apply(entry);
      this.snapshot(entry);
      this.present(entry);
    });
    listen('ended', () => {
      this.cancelScheduledFrame(entry);
      if (entry.settings.loop) {
        entry.ended = false;
        entry.pendingTime = 0;
        this.apply(entry);
        this.snapshot(entry);
      } else {
        entry.ended = true;
        this.snapshot(entry);
      }
    });
    listen('error', () => this.fail(entry));
  }

  update(request) {
    const entry = this.entries.get(request.id);
    if (!entry || entry.failed) return;
    try {
      const next = settings(request.settings);
      const restart = entry.ended && (!entry.settings.playing && next.playing || next.time !== null);
      entry.settings = next;
      entry.renderLease = request.mediaLease;
      entry.revision++;
      entry.last = null;
      // Every new control snapshot invalidates prior asynchronous play
      // answers; an old audible rejection cannot block a now-muted request.
      entry.playRevision++;
      entry.playPending = false;
      entry.blocked = false;
      if (next.time !== null) entry.pendingTime = next.time;
      else if (restart) entry.pendingTime = 0;
      if (restart) entry.ended = false;
      this.apply(entry);
      this.snapshot(entry);
    } catch {
      this.fail(entry);
    }
  }

  apply(entry) {
    if (!this.current(entry) || entry.failed || !entry.url) return;
    const media = entry.element, wanted = entry.settings;
    try {
      media.loop = wanted.loop;
      media.muted = wanted.muted;
      media.volume = wanted.volume;
      media.playbackRate = wanted.rate;
      if (entry.pendingTime !== null && media.readyState > 0 && !media.seeking) {
        const duration = milliseconds(media.duration);
        const target = (duration === null ? entry.pendingTime : Math.min(entry.pendingTime, duration)) / 1000;
        if (media.currentTime === target) {
          entry.pendingTime = null;
          entry.seeking = false;
        } else {
          entry.seeking = true;
          entry.seekGoal = entry.pendingTime;
          media.currentTime = target;
        }
      }
      if (!wanted.playing) {
        media.pause();
        this.cancelScheduledFrame(entry);
      } else if (!entry.ended && !entry.blocked && !entry.seeking && !entry.playPending && media.paused) {
        entry.playPending = true;
        const revision = ++entry.playRevision;
        // A rejected play reports the actual browser result, not desired state.
        Promise.resolve(media.play()).then(() => {
          if (!this.current(entry) || entry.failed) return;
          if (entry.playRevision !== revision) {
            if (!entry.settings.playing) media.pause();
            return;
          }
          entry.playPending = false;
          entry.blocked = false;
          this.snapshot(entry);
          this.scheduleFrame(entry);
        }, (error) => {
          if (!this.current(entry) || entry.failed || entry.playRevision !== revision) return;
          entry.playPending = false;
          if (error?.name === 'NotAllowedError' && !entry.settings.muted && entry.settings.volume > 0) {
            entry.blocked = true;
            this.snapshot(entry);
          } else this.fail(entry);
        });
      }
    } catch {
      this.fail(entry);
    }
  }

  snapshot(entry, status = null) {
    if (!this.current(entry)) return;
    const media = entry.failed ? null : entry.element;
    status ??= entry.failed ? 'error' : entry.blocked ? 'blocked' : entry.ended ? 'ended'
      : !media || media.readyState < 2 || entry.waiting || entry.seeking || media.seeking ? 'loading'
        : !media.paused ? 'playing' : 'ready';
    const natural = entry.kind === 'video' && media?.videoWidth > 0 && media?.videoHeight > 0
      ? { record: [['width', media.videoWidth], ['height', media.videoHeight]] } : null;
    const fields = [['status', status], ['duration', milliseconds(media?.duration)], ['natural-size', natural]];
    if (!entry.seeking && !media?.seeking && entry.pendingTime === null && !entry.failed && media?.readyState > 0) {
      const time = milliseconds(media?.currentTime);
      if (time !== null) fields.push(['time', time]);
    }
    const value = { record: fields }, fingerprint = JSON.stringify(value);
    if (entry.last === fingerprint) return;
    entry.last = fingerprint;
    const revision = entry.revision;
    this.respond(entry.id, { type: 'update', value },
      () => this.current(entry) && entry.revision === revision);
  }

  present(entry) {
    if (!this.current(entry) || entry.failed || entry.kind !== 'video' || entry.seeking || entry.element.seeking
        || entry.element.readyState < 2) return;
    if (entry.framePending) { entry.refreshPending = true; return; }
    entry.refreshPending = false;
    const width = entry.element.videoWidth, height = entry.element.videoHeight;
    if (!(width > 0 && height > 0)) return;
    const revision = entry.revision;
    const isCurrent = () => this.current(entry) && !entry.failed && !entry.seeking
      && !entry.element.seeking && entry.revision === revision;
    entry.framePending = true;
    let delivery;
    try {
      delivery = this.mediaFrame(entry.id, entry.element, { width, height, lease: entry.renderLease, isCurrent });
    } catch {
      entry.framePending = false;
      if (isCurrent()) this.fail(entry);
      return;
    }
    Promise.resolve(delivery).then((painted) => {
      entry.framePending = false;
      if (isCurrent()) entry.needsAdmission = painted === false;
      if (this.current(entry) && (entry.refreshPending || entry.revision !== revision)) this.present(entry);
    }, () => {
      entry.framePending = false;
      if (isCurrent()) this.fail(entry);
    });
  }

  scheduleFrame(entry) {
    if (!this.current(entry) || entry.failed || entry.kind !== 'video' || entry.frameHandle
        || entry.element.paused || entry.ended) return;
    const callback = () => {
      entry.frameHandle = null;
      if (!this.current(entry) || entry.failed) return;
      this.present(entry);
      this.scheduleFrame(entry);
    };
    entry.frameHandle = typeof entry.element.requestVideoFrameCallback === 'function'
      ? { kind: 'video', id: entry.element.requestVideoFrameCallback(callback) }
      : { kind: 'animation', id: this.requestFrame(callback) };
  }

  cancelScheduledFrame(entry) {
    const handle = entry.frameHandle;
    entry.frameHandle = null;
    if (!handle) return;
    if (handle.kind === 'video') entry.element?.cancelVideoFrameCallback(handle.id);
    else this.cancelFrame(handle.id);
  }

  // A real Core frame can admit a decoder that became ready earlier.
  // Keep the targeted entry and whole-scene forms under one method owner.
  refresh(id) {
    if (id !== undefined) {
      const entry = this.entries.get(id);
      if (entry) this.present(entry);
      return;
    }
    for (const entry of this.entries.values()) {
      if (entry.needsAdmission || entry.element?.paused || entry.ended) this.present(entry);
    }
  }

  fail(entry) {
    if (!this.current(entry) || entry.failed) return;
    entry.failed = true;
    this.snapshot(entry, 'error');
    this.release(entry);
  }

  release(entry) {
    entry.controller.abort();
    this.cancelScheduledFrame(entry);
    if (entry.element) {
      for (const [name, listener] of entry.listeners) entry.element.removeEventListener(name, listener);
      entry.listeners.length = 0;
      entry.element.pause();
      entry.element.removeAttribute('src');
      entry.element.load();
    }
    if (entry.url !== null) {
      this.revokeObjectURL(entry.url);
      entry.url = null;
    }
  }

  close(id) {
    const entry = this.entries.get(id);
    if (!entry) return;
    this.entries.delete(id);
    entry.closed = true;
    entry.revision++;
    entry.playRevision++;
    this.release(entry);
  }

  cancel(id) { this.close(id); }
  reset() { for (const id of this.entries.keys()) this.close(id); }
}
