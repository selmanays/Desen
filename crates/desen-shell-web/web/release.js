// The web shell's archives and release check (spec 09 §7.3, §7.4). Every
// decision is the module's `desen_shell::update`, the one every shell runs
// (`engine.update`); this file only fetches, and keeps archives and their
// records in Cache Storage:
//
//   archives/<sha256>  archives by their content
//   current.json       the release fetched for this build
//   last-good.json     the last archive that loaded: its hash, and its
//                      release when it came from the registry
//
// Each app keeps its own, in the cache named by the address of the page's
// archive (`desen-archives <address>`): two apps on one origin never share
// a record. One address can serve one app and later another, so a kept
// archive runs only when its own manifest names the app the page is, when
// it can tell (its bindings, else its archive; the decisions' `app` and
// `runs`), and offline, with nothing to tell, the address's own. An archive is written before the
// record that names it, and every write, with the prune after it, holds
// the Web Lock of that name, so pages, tabs or canvases of one app never
// interleave a keep with a prune; reads take it shared. Without Cache
// Storage or Web Locks nothing is kept. The earlier layout kept the last
// archive that loaded alone, for every app of a directory, under
// `last-good` in `desen-archives`: it runs only for the app it is a
// package of, so only when the page can tell which app it is.

import { hashBytes } from './store.js';

export const ARCHIVE_CACHE = 'desen-archives';
const CURRENT = 'current.json';
const LAST_GOOD = 'last-good.json';
const EARLIER_LAST_GOOD = 'last-good';
const ARCHIVES = 'archives/';
// The most a registry answer may hold: an archive is at most 16 MiB.
const ANSWER_LIMIT = 16 * 1024 * 1024;
// How long the registry has to answer, in ms.
const TIMEOUT_MS = 15000;

const now = () => performance.timeOrigin + performance.now();
const unhex = (s) => Uint8Array.from(s.match(/../g) ?? [], (h) => parseInt(h, 16));
const utf8 = new TextEncoder();
const pageBase = () => globalThis.document?.baseURI ?? globalThis.location.href;

function toBase64(bytes) {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  }
  return btoa(binary);
}

/** The address of the page's archive when the page names none. */
export const defaultSource = () => new URL('app.dsnpkg', pageBase()).href;

/** One app's kept archives and records. */
export class Kept {
  /**
   * The app whose archive is at `source` (an absolute address); null
   * without Cache Storage or Web Locks. `app` is the package it is, once
   * the decisions can tell.
   */
  static async open(source) {
    if (!('caches' in globalThis) || typeof globalThis.navigator?.locks?.request !== 'function') return null;
    const name = `${ARCHIVE_CACHE} ${source}`;
    const cache = await caches.open(name).catch(() => null);
    return cache ? new Kept(cache, name, source) : null;
  }

  constructor(cache, name, source) {
    this.cache = cache;
    this.name = name;
    this.source = source;
    this.app = null;
  }

  /** Runs `action` holding the app's lock: shared for reads, else alone. */
  read(action) {
    return navigator.locks.request(this.name, { mode: 'shared' }, action);
  }

  write(action) {
    return navigator.locks.request(this.name, action);
  }

  key(name) {
    return new URL(name, this.source).href;
  }

  /** The bytes kept under `name`; null when there are none. */
  async bytes(name) {
    const response = await this.cache.match(this.key(name));
    return response ? new Uint8Array(await response.arrayBuffer()) : null;
  }

  /** A record as the decisions take it: null, its text, or unreadable. */
  async record(name) {
    try {
      const bytes = await this.bytes(name);
      return bytes === null ? null : new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    } catch {
      return { unreadable: true };
    }
  }

  /** The archive kept under `hash`; the core checks it against the hash. */
  archive(hash) {
    return this.bytes(ARCHIVES + hash).catch(() => null);
  }

  /** Whether the archive kept under `hash` is there and whole. */
  async whole(hash) {
    const bytes = await this.archive(hash);
    return bytes !== null && (await hashBytes(bytes)) === hash;
  }

  /** The earlier layout's last-good, when it is a package of this app. */
  async earlier(engine) {
    if (this.app === null) return null;
    try {
      if (!(await caches.has(ARCHIVE_CACHE))) return null;
      const response = await (await caches.open(ARCHIVE_CACHE)).match(new URL(EARLIER_LAST_GOOD, pageBase()).href);
      if (!response) return null;
      const bytes = new Uint8Array(await response.arrayBuffer());
      return (await engine.update({ op: 'runs', app: this.app }, bytes)).runs ? bytes : null;
    } catch {
      return null;
    }
  }

  put(name, bytes) {
    return this.cache.put(this.key(name), new Response(bytes));
  }

  /** The hashes of the kept archives. */
  async archives() {
    const prefix = this.key(ARCHIVES);
    const keys = await this.cache.keys();
    return keys.map((request) => request.url).filter((url) => url.startsWith(prefix)).map((url) => url.slice(prefix.length));
  }

  /**
   * Removes the archives no record names, and this app's earlier last-good
   * once a record names an archive that is there. Under `write`.
   */
  async prune(engine) {
    const named = await engine.update({ op: 'named', current: await this.record(CURRENT), lastGood: await this.record(LAST_GOOD) });
    if (named.lastGood && (await this.archive(named.lastGood)) !== null && (await this.earlier(engine)) !== null) {
      await (await caches.open(ARCHIVE_CACHE)).delete(new URL(EARLIER_LAST_GOOD, pageBase()).href);
    }
    for (const hash of await this.archives()) {
      if (hash !== named.lastGood && hash !== named.current) await this.cache.delete(this.key(ARCHIVES + hash));
    }
  }

  /** Keeps `archive` as the last good one: the archive, its record, the prune. */
  keepLastGood(engine, archive, release) {
    return this.write(async () => {
      const { hash, record } = await engine.update({ op: 'keep', release }, archive);
      await this.put(ARCHIVES + hash, archive);
      await this.put(LAST_GOOD, utf8.encode(record));
      await this.prune(engine);
      return hash;
    });
  }

  /** Keeps a checked release as the current one: the archive, its record, the prune. */
  keepCurrent(engine, release, archive, record) {
    return this.write(async () => {
      await this.put(ARCHIVES + release.hash, archive);
      await this.put(CURRENT, utf8.encode(record));
      await this.prune(engine);
    });
  }

  /** Whether `record` is the current release, kept whole. */
  hasCurrent(record, hash) {
    return this.read(async () => (await this.record(CURRENT)) === record && (await this.whole(hash)));
  }
}

/** The build the page is: the registry and the app's bindings. */
function build(registry, bindings) {
  return { registry, bindings: toBase64(bindings) };
}

// How the notes name each source; a failed page archive keeps its
// earlier wording.
const NAMES = {
  bundled: "the page's archive",
  current: 'the current release',
  lastGood: 'the last archive that loaded on this device',
};
const FAILED = { ...NAMES, bundled: 'package' };

/**
 * Loads the app (spec 09 §7.3, §7.4) in the order of the shared plan: the
 * current archive — the release fetched for this build, else the page's
 * archive — then the last archive that loaded, then the page's archive
 * when it was not current. A release loads with the registry's hash.
 * With the fallback off only the current archive is tried. The app is the
 * one whose archive is at `source`. A registry the page names asks the
 * release check (`checks`), which needs the app's bindings and an address
 * the decisions take. Returns what runs (`{ bytes, hash, release, checks,
 * kept }`) or null.
 */
export async function loadArchives(
  shell,
  archive,
  { source = defaultSource(), fallback = true, bindings = null, registry = null, report },
) {
  const kept = await Kept.open(source);
  let page = null;
  if (registry !== null && bindings === null) shell.panel.note('no release check: the registry needs the app\'s bindings');
  else if (registry !== null) page = build(registry, bindings);
  // The plan and the bytes it names are read together, so no prune of
  // another page of this app falls between them.
  const gather = async () => {
    const records = {
      current: kept ? await kept.record(CURRENT) : null,
      lastGood: kept ? await kept.record(LAST_GOOD) : null,
    };
    // The page's archive and bindings tell the decisions which app this is.
    const known = bindings === null ? {} : { bindings: toBase64(bindings) };
    const planned = (build) => shell.engine.update(
      { op: 'plan', ...known, ...build, given: false, shipped: archive !== null, ...records },
      archive ?? new Uint8Array(0),
    );
    let plan = await planned(page ?? {});
    if (plan.error && page !== null) {
      shell.panel.note(`no release check: ${plan.error}`);
      page = null;
      plan = await planned({});
    }
    if (plan.error) throw new Error(`the archives cannot be planned: ${plan.error}`);
    if (kept) kept.app = plan.app;
    app = plan.app;
    const tries = [];
    for (const candidate of plan.candidates) {
      const kind = candidate.archive.kind;
      const bytes = kind === 'bundled' ? archive
        : kind === 'kept' ? await kept?.archive(candidate.archive.hash)
        : kind === 'earlier' ? await kept?.earlier(shell.engine) : null;
      tries.push({ candidate, bytes: bytes ?? null });
    }
    return tries;
  };
  let app = null;
  const tries = kept ? await kept.read(gather) : await gather();
  for (const [index, { candidate, bytes }] of tries.entries()) {
    if (!fallback && (index > 0 || candidate.source === 'lastGood')) {
      shell.panel.note(`not running ${NAMES[candidate.source]}: the fallback is off`);
      return null;
    }
    if (!bytes) continue;
    const kind = candidate.archive.kind;
    // A kept archive whose own manifest names another app does not run.
    if (kind !== 'bundled' && !(await shell.engine.update({ op: 'runs', app }, bytes)).runs) {
      shell.panel.note(`${NAMES[candidate.source]} is another app's; it does not run`);
      continue;
    }
    const hash = candidate.hash === null ? null : unhex(candidate.hash);
    shell.semantics?.reset();
    shell.media?.reset();
    shell.mediaFrames?.reset();
    const loaded = await shell.engine.load(now(), bytes, bindings, hash);
    shell.panel.add('load', loaded.diagnostics);
    if (!loaded.ok) {
      shell.panel.note(`${FAILED[candidate.source]} failed to load (${loaded.reason})`);
      continue;
    }
    let running = candidate.hash;
    if (candidate.source !== 'lastGood' || kind === 'earlier') {
      running = await kept?.keepLastGood(shell.engine, bytes, candidate.release).catch((error) => {
        report(`cannot keep the last archive that loaded: ${error}`);
        return null;
      }) ?? running;
    }
    if (candidate.source === 'lastGood') shell.panel.note('running the last archive that loaded on this device');
    if (candidate.source === 'current') report(`runs the current release, ${candidate.release.identity} ${candidate.release.version}`);
    return { bytes, hash: running ?? (await hashBytes(bytes)), release: candidate.release, checks: page !== null, kept };
  }
  return null;
}

/** An answer's body, or null past `ANSWER_LIMIT`. */
async function bounded(response) {
  const reader = response.body?.getReader();
  if (!reader) {
    const bytes = new Uint8Array(await response.arrayBuffer());
    return bytes.length > ANSWER_LIMIT ? null : bytes;
  }
  const parts = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > ANSWER_LIMIT) {
      await reader.cancel().catch(() => {});
      return null;
    }
    parts.push(value);
  }
  const bytes = new Uint8Array(size);
  let at = 0;
  for (const part of parts) {
    bytes.set(part, at);
    at += part.length;
  }
  return bytes;
}

/** One request to the registry: `{ status, body }`; throws what kept it from answering. */
async function ask(url, init) {
  const abort = new AbortController();
  const timer = setTimeout(() => abort.abort(new Error('timeout')), TIMEOUT_MS);
  try {
    const response = await fetch(url, { ...init, signal: abort.signal, credentials: 'omit', cache: 'no-store' });
    const body = await bounded(response);
    if (body === null) throw new Error("the registry's answer exceeds 16 MiB");
    return { status: response.status, body };
  } finally {
    clearTimeout(timer);
  }
}

/**
 * The open-time release check (spec 09 §7.4): asks the registry for the
 * newest release for this build and keeps it, checked, in the app's `kept`
 * archives for the next open. The app runs what it has meanwhile; offline,
 * a refused answer or a bad archive keep what the page had. Reports one
 * line about what it found.
 */
export async function checkRelease(engine, kept, { registry, bindings, running }, report) {
  if (!kept) {
    report('release check: the page keeps no archives (no Cache Storage or Web Locks); the app keeps what it has');
    return;
  }
  const page = build(registry, bindings);
  const lookup = await engine.update({ op: 'lookup', ...page });
  if (lookup.error) throw new Error(lookup.error);
  let answer;
  try {
    answer = await ask(lookup.url, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: lookup.body });
  } catch (error) {
    report(`release check: the registry did not answer (${error.message ?? error}); the app keeps what it has`);
    return;
  }
  const found = await engine.update({ op: 'answer', ...page, status: answer.status }, answer.body);
  if (found.error) {
    report(`release check: the release lookup failed: ${found.error}`);
    return;
  }
  if (found.nothing) {
    report('release check: no release for this build');
    return;
  }
  const { release, record } = found;
  if (release.hash === running?.hash || (await kept.hasCurrent(record, release.hash))) {
    report(`release check: release ${release.version} is current`);
    return;
  }
  const { url } = await engine.update({ op: 'archive', ...page, release });
  let fetched;
  try {
    fetched = await ask(url, { method: 'GET' });
  } catch (error) {
    report(`release check: the registry did not answer (${error.message ?? error}); the app keeps what it has`);
    return;
  }
  const checked = await engine.update({ op: 'check', ...page, release, status: fetched.status }, fetched.body);
  if (checked.error) {
    report(`release check: release ${release.version} is refused: ${checked.error}`);
    return;
  }
  try {
    await kept.keepCurrent(engine, release, fetched.body, checked.record);
  } catch (error) {
    report(`release check: release ${release.version} cannot be kept: ${error}`);
    return;
  }
  report(`release check: release ${release.version} runs from the next open`);
}
