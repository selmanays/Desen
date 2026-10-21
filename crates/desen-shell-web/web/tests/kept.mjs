// What the archive tests share: a Cache Storage fake that keeps each named
// cache apart and resolves keys like a browser, writes that can be held
// at one key to interleave two pages, and the module's real decisions
// (`Engine.update`), built by `cargo build -p desen-shell-web --target
// wasm32-unknown-unknown --release`. Node's own Web Locks serialize.

import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

import { Engine } from '../engine.js';

export const PAGE = 'http://test.example/app/';
export const SOURCE = new URL('app.dsnpkg', PAGE).href;
globalThis.window = globalThis;
globalThis.location = new URL(PAGE);

const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
const text = (bytes) => new TextDecoder().decode(bytes);

function fakeCache(base) {
  const entries = new Map();
  const key = (request) => new URL(typeof request === 'string' ? request : request.url, base).href;
  const held = new Map();
  return {
    entries,
    get: (name) => entries.get(key(name)),
    set: (name, bytes) => entries.set(key(name), bytes),
    /** Holds the next write at `name` once its bytes are in: `reached`, then `release()`. */
    hold(name) {
      let release;
      let reached;
      const hold = { gate: new Promise((resolve) => { release = resolve; }), reached: new Promise((resolve) => { reached = resolve; }) };
      hold.release = release;
      hold.arrive = reached;
      held.set(key(name), hold);
      return hold;
    },
    async put(request, response) {
      const at = key(request);
      entries.set(at, new Uint8Array(await response.arrayBuffer()));
      const hold = held.get(at);
      if (hold) {
        held.delete(at);
        hold.arrive();
        await hold.gate;
      }
    },
    async match(request) {
      return entries.has(key(request)) ? new Response(entries.get(key(request))) : undefined;
    },
    async delete(request) {
      return entries.delete(key(request));
    },
    async keys() {
      return Array.from(entries.keys(), (url) => ({ url }));
    },
  };
}

/**
 * Cache Storage, with the earlier layout's `last-good` when given. `app(source)`
 * is the cache of the app whose archive is at `source`, `earlier` the shared one.
 */
export function installCaches(earlierLastGood = null) {
  const named = new Map();
  const open = (name) => {
    if (!named.has(name)) named.set(name, fakeCache(name === 'desen-archives' ? PAGE : name.slice('desen-archives '.length)));
    return named.get(name);
  };
  const storage = {
    named,
    earlier: open('desen-archives'),
    app: (source = SOURCE) => open(`desen-archives ${source}`),
  };
  if (earlierLastGood) storage.earlier.set('last-good', earlierLastGood);
  globalThis.caches = { open: async (name) => open(name), has: async (name) => named.has(name) };
  return storage;
}

/** Keeps `bytes` as the app's last good archive, as an earlier open did. */
export function seedLastGood(cache, bytes) {
  cache.set(`archives/${sha(bytes)}`, bytes);
  cache.set('last-good.json', new TextEncoder().encode(JSON.stringify({ hash: sha(bytes) })));
}

/** The archive the last-good record names, or null. */
export function lastGood(cache) {
  const record = cache.get('last-good.json');
  return record ? cache.get(`archives/${JSON.parse(text(record)).hash}`) ?? null : null;
}

/** The current release's record, or null. */
export function current(cache) {
  const record = cache.get('current.json');
  return record ? JSON.parse(text(record)) : null;
}

/** The hashes of the kept archives. */
export function archives(cache) {
  return Array.from(cache.entries.keys()).filter((k) => /\/archives\/[0-9a-f]{64}$/.test(k)).map((k) => k.slice(-64)).sort();
}

const built = process.env.CARGO_TARGET_DIR
  ? pathToFileURL(`${process.env.CARGO_TARGET_DIR}/`)
  : new URL('../../../../target/', import.meta.url);
const wasm = new URL('wasm32-unknown-unknown/release/desen_shell_web.wasm', built);

/** An engine of the real module, for its decisions. */
export async function decisions() {
  const bytes = await readFile(wasm).catch((error) => {
    throw new Error('Build the module first: cargo build -p desen-shell-web --target wasm32-unknown-unknown --release', { cause: error });
  });
  return new Engine((await WebAssembly.instantiate(bytes, {})).instance);
}

/** A DSNPKG1 archive of `files`. */
export function archiveOf(files) {
  const parts = [Buffer.from('DSNPKG1\n')];
  for (const [path, source] of Object.entries(files).sort()) {
    const bytes = Buffer.from(source);
    const length = Buffer.alloc(8);
    length.writeBigUInt64BE(BigInt(bytes.length));
    parts.push(Buffer.from(path + '\0'), length, bytes);
  }
  return new Uint8Array(Buffer.concat(parts));
}

let passed = 0;
export async function test(name, body) {
  try {
    await body();
    passed++;
  } catch (error) {
    console.error(`FAIL ${name}`);
    throw error;
  }
}
export const count = () => passed;
