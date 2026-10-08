// General revisioned file stores. The index is the commit point; immutable
// objects and revisions make an interrupted working-tree update recoverable.
const utf8 = new TextEncoder();
const text = new TextDecoder('utf-8', { fatal: true });
const LIMIT = 16 * 1024 * 1024;
const HASH = /^[0-9a-f]{64}$/;
const REVISION = /^r[0-9]{16}$/;
const uuid = () => globalThis.crypto.randomUUID();
const encode = (value) => utf8.encode(JSON.stringify(value));
const decode = (bytes) => JSON.parse(text.decode(bytes));
const fail = (message, kind = 'network') => { throw new StoreError(kind, message); };
export class StoreError extends Error {
  constructor(kind, message) { super(message); this.kind = kind; }
}

export function safePath(path) {
  if (typeof path !== 'string' || path !== path.normalize('NFC') || text.decode(utf8.encode(path)) !== path || path.includes('\\') || /[:\u0000-\u001f\u007f]/u.test(path)) {
    fail('invalid relative path');
  }
  const parts = path.split('/');
  if (parts.length > 256 || parts.some((part) => !part || part === '.' || part === '..' || part.startsWith('.'))) {
    fail('invalid relative path');
  }
  return path;
}
function prefixOf(prefix) {
  safePath(prefix);
  if (prefix.includes('/') || prefix === 'history') fail('invalid store folder');
  return prefix;
}
function checkedFiles(files) {
  const result = new Map();
  let size = 0;
  for (const { path, bytes } of files) {
    safePath(path);
    if (result.has(path)) fail('a relative path repeats');
    if (!(bytes instanceof Uint8Array)) fail('file bytes are missing');
    size += utf8.encode(path).length + bytes.byteLength;
    if (size > LIMIT) fail('the files exceed the response limit');
    result.set(path, bytes.slice());
  }
  const paths = [...result.keys()].sort();
  for (const path of paths) {
    const parts = path.split('/');
    for (let i = 1; i < parts.length; i++) {
      if (result.has(parts.slice(0, i).join('/'))) fail('a file is also a directory');
    }
  }
  return new Map(paths.map((path) => [path, result.get(path)]));
}
export async function hashBytes(bytes) {
  const digest = await globalThis.crypto.subtle.digest('SHA-256', bytes);
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('');
}
function parseIndex(bytes) {
  const index = decode(bytes);
  prefixOf(index.prefix);
  if (index.version !== 1 || !REVISION.test(index.head) || !Number.isSafeInteger(index.sequence)
      || index.sequence < 1 || index.head !== `r${String(index.sequence).padStart(16, '0')}`) fail('invalid store index');
  return index;
}
function parseRevision(bytes, id, prefix) {
  const revision = decode(bytes);
  if (revision.id !== id || !REVISION.test(id) || revision.prefix !== prefix
      || !(revision.parent === null || REVISION.test(revision.parent))
      || !Number.isFinite(revision.time_ms) || revision.time_ms < 0
      || !(revision.label === null || typeof revision.label === 'string')
      || !revision.files || typeof revision.files !== 'object' || Array.isArray(revision.files)) fail('invalid revision');
  for (const [path, hash] of Object.entries(revision.files)) {
    safePath(path);
    if (typeof hash !== 'string' || !HASH.test(hash)) fail('invalid revision object');
  }
  return revision;
}
function parseCreation(bytes) {
  const claim = decode(bytes);
  if (claim.version !== 1 || !claim.revision || !Array.isArray(claim.owned)) fail('invalid creation claim');
  prefixOf(claim.revision.prefix);
  const revision = parseRevision(encode(claim.revision), 'r0000000000000001', claim.revision.prefix);
  if (revision.parent !== null) fail('invalid initial revision');
  const owned = new Set();
  for (const path of claim.owned) {
    safePath(path);
    if (owned.has(path)) fail('creation ownership repeats');
    owned.add(path);
  }
  if (Object.keys(revision.files).some((path) => !owned.has(path))) fail('initial files are outside creation ownership');
  return { revision, owned };
}
const receipt = (store, revision) => ({
  store: store.token, location: store.location, prefix: store.prefix,
  revision: revision.id, time: revision.time_ms, label: revision.label,
});
function checkedReadReply(store, revision, files) {
  // Mirrors core ReplyValue accounting: record keys, text values and raw
  // file bytes count; numbers, filenames and MIME metadata do not.
  let size = ['store', 'location', 'prefix', 'revision', 'time', 'label', 'files'].reduce((sum, key) => sum + utf8.encode(key).length, 0);
  for (const value of [store.token, store.location, store.prefix, revision.id, revision.label]) {
    if (typeof value === 'string') size += utf8.encode(value).length;
  }
  for (const [path, bytes] of files) size += utf8.encode(path).length + bytes.byteLength;
  if (size > LIMIT) fail('the full store read reply exceeds the response limit');
  return { ...receipt(store, revision), files };
}

// The backend only handles relative file bytes; no document semantics enter it.
export class VersionedStore {
  constructor(backend, { token, location, prefix = null, clock = () => Date.now() }) {
    this.backend = backend;
    this.token = token;
    this.location = location;
    this.prefix = prefix;
    this.clock = clock;
    this.queue = Promise.resolve();
  }
  exclusive(action) {
    const run = this.queue.catch(() => {}).then(() => this.backend.exclusive(action));
    this.queue = run;
    return run;
  }
  async index() {
    const bytes = await this.backend.read('history/index.json');
    if (!bytes) return null;
    const index = parseIndex(bytes);
    if (this.prefix !== null && index.prefix !== this.prefix) fail('store folder changed');
    this.prefix = index.prefix;
    return index;
  }
  async revision(id, prefix = this.prefix) {
    if (!REVISION.test(id)) fail('invalid revision identity');
    const bytes = await this.backend.read(`history/revisions/${id}.json`);
    if (!bytes) fail('revision is missing');
    return parseRevision(bytes, id, prefix);
  }
  async files(revision) {
    const files = [];
    for (const [path, hash] of Object.entries(revision.files)) {
      const bytes = await this.backend.read(`history/objects/${hash}`);
      if (!bytes || await hashBytes(bytes) !== hash) fail('revision object is missing or corrupt');
      files.push({ path, bytes });
    }
    return checkedFiles(files);
  }
  async mirror(files, owned = new Set(files.keys())) {
    const actual = await this.backend.list(this.prefix + '/');
    if (actual.some((path) => !owned.has(path.slice(this.prefix.length + 1)))) fail('the working folder contains files outside this history');
    for (const path of actual) {
      const relative = path.slice(this.prefix.length + 1);
      if (!files.has(relative)) await this.backend.remove(path);
    }
    for (const [path, bytes] of files) await this.backend.write(`${this.prefix}/${path}`, bytes);
  }
  async recover(revision) {
    const owned = new Set(Object.keys(revision.files));
    const pending = await this.backend.read('history/pending.json');
    if (pending) {
      const value = decode(pending);
      const unfinished = parseRevision(pending, value.id, this.prefix);
      if (unfinished.id !== revision.id && unfinished.parent !== revision.id) fail('pending write is outside committed history');
      if (JSON.stringify(await this.revision(unfinished.id)) !== JSON.stringify(unfinished)) fail('pending write and revision disagree');
      for (const path of Object.keys(unfinished.files)) owned.add(path);
    }
    const creating = await this.backend.read('pending-create.json');
    if (creating) {
      const claim = parseCreation(creating);
      if (claim.revision.prefix !== this.prefix || JSON.stringify(await this.revision(claim.revision.id)) !== JSON.stringify(claim.revision)) fail('creation claim and committed history disagree');
      for (const path of claim.owned) owned.add(path);
    }
    const files = await this.files(revision);
    checkedReadReply(this, revision, files);
    await this.mirror(files, owned);
    if (pending) await this.backend.remove('history/pending.json');
    if (creating) await this.backend.remove('pending-create.json');
    return files;
  }
  async create(prefix, files, label = null) {
    this.prefix = prefixOf(prefix);
    return this.write(null, files, label, true);
  }
  async open() {
    return this.exclusive(async () => {
      const index = await this.index();
      if (!index) fail('the selected folder is not a revisioned store');
      const revision = await this.revision(index.head);
      const files = await this.recover(revision);
      return checkedReadReply(this, revision, files);
    });
  }
  async read(id = null) {
    const index = await this.index();
    if (!index) fail('store has no saved revision');
    const revision = await this.revision(id ?? index.head);
    // A revision must belong to the committed chain, not an abandoned write.
    let cursor = index.head;
    const seen = new Set();
    while (cursor !== revision.id) {
      if (seen.has(cursor)) fail('revision history contains a cycle');
      seen.add(cursor);
      cursor = (await this.revision(cursor)).parent;
      if (cursor === null) fail('revision is not in this store');
    }
    return checkedReadReply(this, revision, await this.files(revision));
  }
  async write(expected, entries, label = null, creating = false) {
    const files = checkedFiles(entries);
    if (!(label === null || typeof label === 'string') || (label !== null && utf8.encode(label).length > 16384)) fail('invalid revision label');
    return this.exclusive(async () => {
      const index = await this.index();
      if ((index?.head ?? null) !== expected) fail('the saved revision changed; reopen before writing', 'conflict');
      if (this.prefix === null) fail('store folder is missing');
      const sequence = (index?.sequence ?? 0) + 1;
      if (!Number.isSafeInteger(sequence)) fail('revision sequence exhausted');
      const id = `r${String(sequence).padStart(16, '0')}`;
      checkedReadReply(this, { id, label }, files);
      const previous = index ? await this.revision(index.head) : null;
      if (previous) await this.recover(previous);
      let owned = new Set(previous ? Object.keys(previous.files) : []);
      if (!index) {
        if (!creating) fail('store has no saved revision');
        const prior = await this.backend.read('pending-create.json');
        if (prior) {
          const claim = parseCreation(prior);
          if (claim.revision.prefix !== this.prefix) fail('choose an empty store folder', 'denied');
          owned = claim.owned;
          if ((await this.backend.list('')).some((path) => path !== 'pending-create.json' && !path.startsWith('history/') && !path.startsWith(this.prefix + '/'))) fail('choose an empty store folder', 'denied');
        } else if (this.backend.isEmpty ? !await this.backend.isEmpty() : (await this.backend.list('')).length) fail('choose an empty store folder', 'denied');
      }
      const references = {};
      const objects = new Map();
      for (const [path, bytes] of files) {
        const hash = await hashBytes(bytes);
        const objectPath = `history/objects/${hash}`;
        const stored = await this.backend.read(objectPath);
        if (stored && await hashBytes(stored) !== hash) fail('a stored object is corrupt');
        if (!stored) {
          objects.set(objectPath, bytes);
        }
        references[path] = hash;
      }
      if (index && label === null) {
        if (JSON.stringify(previous.files) === JSON.stringify(references)) return receipt(this, previous);
      }
      const revision = { id, parent: index?.head ?? null, time_ms: this.clock(), label, prefix: this.prefix, files: references };
      const nextIndex = encode({ version: 1, prefix: this.prefix, head: id, sequence });
      if (this.backend.commitRevision) {
        await this.backend.commitRevision(revision, nextIndex, files, objects, expected);
      } else {
        for (const path of files.keys()) owned.add(path);
        if (!index) await this.backend.write('pending-create.json', encode({ version: 1, revision, owned: [...owned].sort() }));
        for (const [path, bytes] of objects) await this.backend.write(path, bytes);
        await this.backend.write(`history/revisions/${id}.json`, encode(revision));
        await this.backend.write('history/pending.json', encode(revision));
        await this.mirror(files, owned);
        await this.backend.commitIndex(nextIndex, expected);
        await this.backend.remove('history/pending.json').catch(() => {});
        if (!index) await this.backend.remove('pending-create.json').catch(() => {});
      }
      return receipt(this, revision);
    });
  }
  async history() {
    const index = await this.index();
    const result = [];
    let id = index?.head ?? null;
    const seen = new Set();
    while (id !== null) {
      if (seen.has(id)) fail('revision history contains a cycle');
      seen.add(id);
      const revision = await this.revision(id);
      result.push({ revision: id, time: revision.time_ms, label: revision.label });
      id = revision.parent;
    }
    return result;
  }
  async export() {
    return (await this.exportSnapshot()).bytes;
  }
  async exportSnapshot() {
    return this.exclusive(async () => {
      const index = await this.index();
      if (!index) fail('store has no saved revision');
      const head = await this.revision(index.head);
      const files = new Map();
      const current = await this.recover(head);
      for (const [path, bytes] of current) files.set(`${this.prefix}/${path}`, bytes);
      files.set('history/index.json', await this.backend.read('history/index.json'));
      for (const { revision: id } of await this.history()) {
        const revision = await this.revision(id);
        files.set(`history/revisions/${id}.json`, await this.backend.read(`history/revisions/${id}.json`));
        for (const hash of Object.values(revision.files)) {
          const path = `history/objects/${hash}`;
          if (files.has(path)) continue;
          const bytes = await this.backend.read(path);
          if (!bytes || await hashBytes(bytes) !== hash) fail('historical revision object is missing or corrupt');
          files.set(path, bytes);
        }
      }
      return { bytes: zip([...files].map(([path, bytes]) => ({ path, bytes }))), receipt: receipt(this, head) };
    });
  }
}

function idbRequest(request) {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}
function idbDone(transaction) {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = resolve;
    transaction.onabort = transaction.onerror = () => reject(transaction.error ?? new Error('storage transaction failed'));
  });
}
export class BrowserCatalog {
  constructor(indexedDB = globalThis.indexedDB) { this.indexedDB = indexedDB; this.opened = null; }
  database() {
    if (!this.opened) this.opened = new Promise((resolve, reject) => {
      if (!this.indexedDB) { reject(new StoreError('unsupported', 'persistent browser storage is unavailable')); return; }
      const request = this.indexedDB.open('desen-file-stores', 1);
      request.onupgradeneeded = () => {
        request.result.createObjectStore('catalog', { keyPath: 'id' });
        request.result.createObjectStore('files', { keyPath: ['store', 'path'] });
      };
      request.onerror = () => reject(request.error);
      request.onsuccess = () => resolve(request.result);
    });
    return this.opened;
  }
  async add(entry) {
    const db = await this.database();
    const tx = db.transaction('catalog', 'readwrite', { durability: 'strict' });
    const done = idbDone(tx);
    tx.objectStore('catalog').put(entry);
    await done;
  }
  async list(owner) {
    const db = await this.database();
    const tx = db.transaction('catalog');
    return (await idbRequest(tx.objectStore('catalog').getAll())).filter((entry) => entry.owner === owner);
  }
  backend(id) { return new IndexedBackend(this, id); }
}
class IndexedBackend {
  constructor(catalog, id) { this.catalog = catalog; this.id = id; }
  async transaction(mode, action) {
    const db = await this.catalog.database();
    const tx = db.transaction('files', mode, { durability: 'strict' });
    const done = idbDone(tx);
    try {
      const result = await action(tx.objectStore('files'), tx);
      await done;
      return result;
    } catch (error) {
      try { tx.abort(); } catch {}
      await done.catch(() => {});
      throw error;
    }
  }
  read(path) {
    return this.transaction('readonly', async (store) => (await idbRequest(store.get([this.id, path])))?.bytes ?? null);
  }
  write(path, bytes) {
    return this.transaction('readwrite', (store) => { store.put({ store: this.id, path, bytes }); });
  }
  remove(path) { return this.transaction('readwrite', (store) => { store.delete([this.id, path]); }); }
  list(prefix) {
    return this.transaction('readonly', async (store) => {
      const keys = await idbRequest(store.getAllKeys(IDBKeyRange.bound([this.id, ''], [this.id, '\uffff'])));
      return keys.map(([, path]) => path).filter((path) => path.startsWith(prefix)).sort();
    });
  }
  commitRevision(revision, indexBytes, files, objects, expected) {
    return this.transaction('readwrite', async (store, tx) => {
      const previous = await idbRequest(store.get([this.id, 'history/index.json']));
      if ((previous ? parseIndex(previous.bytes).head : null) !== expected) {
        tx.abort();
        fail('the saved revision changed; reopen before writing', 'conflict');
      }
      const prefix = revision.prefix + '/';
      const keys = await idbRequest(store.getAllKeys(IDBKeyRange.bound([this.id, ''], [this.id, '\uffff'])));
      for (const [, path] of keys) {
        if (path.startsWith(prefix) && !files.has(path.slice(prefix.length))) store.delete([this.id, path]);
      }
      for (const [path, bytes] of objects) store.put({ store: this.id, path, bytes });
      for (const [path, bytes] of files) store.put({ store: this.id, path: prefix + path, bytes });
      store.put({ store: this.id, path: `history/revisions/${revision.id}.json`, bytes: encode(revision) });
      store.put({ store: this.id, path: 'history/index.json', bytes: indexBytes });
    });
  }
  exclusive(action) {
    if (globalThis.navigator?.locks) return navigator.locks.request(`desen-store:${this.id}`, action);
    return action();
  }
}
export class DirectoryBackend {
  constructor(root, id) { this.root = root; this.id = id; }
  async directory(path, create = false) {
    let directory = this.root;
    for (const part of path.split('/').filter(Boolean)) {
      directory = await directory.getDirectoryHandle(part, { create });
      if (directory.name !== part) fail('the filesystem cannot represent a folder name exactly');
    }
    return directory;
  }
  async permission() {
    if (await this.root.queryPermission({ mode: 'readwrite' }) !== 'granted') fail('store write permission was lost', 'denied');
  }
  async read(path) {
    await this.permission();
    const parts = safePath(path).split('/');
    try {
      const directory = await this.directory(parts.slice(0, -1).join('/'));
      const handle = await directory.getFileHandle(parts.at(-1));
      if (handle.name !== parts.at(-1)) fail('the filesystem cannot represent a file name exactly');
      return new Uint8Array(await (await handle.getFile()).arrayBuffer());
    } catch (error) { if (error.name === 'NotFoundError') return null; throw error; }
  }
  async write(path, bytes) {
    await this.permission();
    const parts = safePath(path).split('/');
    const directory = await this.directory(parts.slice(0, -1).join('/'), true);
    const handle = await directory.getFileHandle(parts.at(-1), { create: true });
    if (handle.name !== parts.at(-1)) fail('the filesystem cannot represent a file name exactly');
    const stream = await handle.createWritable();
    try { await stream.write(bytes); await stream.close(); } catch (error) { await stream.abort().catch(() => {}); throw error; }
  }
  async remove(path) {
    await this.permission();
    const parts = safePath(path).split('/');
    const directory = await this.directory(parts.slice(0, -1).join('/'));
    await directory.removeEntry(parts.at(-1));
    for (let depth = parts.length - 2; depth > 0; depth--) {
      const parent = await this.directory(parts.slice(0, depth).join('/'));
      const child = await parent.getDirectoryHandle(parts[depth]);
      let empty = true;
      for await (const _entry of child.entries()) { empty = false; break; }
      if (!empty) break;
      await parent.removeEntry(parts[depth]);
    }
  }
  async isEmpty() {
    await this.permission();
    for await (const _entry of this.root.entries()) return false;
    return true;
  }
  async list(prefix) {
    await this.permission();
    const paths = [];
    let entries = 0;
    const visit = async (directory, base, depth) => {
      if (depth > 256) fail('store folder nesting is too deep');
      for await (const [name, handle] of directory.entries()) {
        if (++entries > 1000000) fail('store has too many entries');
        const path = base + name;
        safePath(path);
        if (handle.kind === 'directory') await visit(handle, path + '/', depth + 1);
        else paths.push(path);
        if (paths.length > 1000000) fail('store has too many files');
      }
    };
    await visit(this.root, '', 0);
    return paths.filter((path) => path.startsWith(prefix)).sort();
  }
  async commitIndex(bytes, expected) {
    const previous = await this.read('history/index.json');
    if ((previous ? parseIndex(previous).head : null) !== expected) fail('the saved revision changed; reopen before writing', 'conflict');
    await this.write('history/index.json', bytes);
  }
  exclusive(action) {
    if (!globalThis.navigator?.locks) fail('exclusive directory writes are unavailable', 'unsupported');
    return navigator.locks.request(`desen-directory:${this.id}`, action);
  }
}

// A native browser chooser for browser-owned stores, like the file picker.
async function chooseStored(entries) {
  if (!entries.length) fail('no saved stores exist in this browser');
  return new Promise((resolve) => {
    const dialog = document.createElement('dialog');
    const form = document.createElement('form');
    form.method = 'dialog';
    const select = document.createElement('select');
    for (const entry of entries) {
      const option = document.createElement('option');
      option.value = entry.id;
      option.textContent = entry.name;
      select.append(option);
    }
    const open = document.createElement('button');
    open.textContent = 'Open';
    const cancel = document.createElement('button');
    cancel.textContent = 'Cancel';
    cancel.value = 'cancel';
    form.append(select, open, cancel);
    dialog.append(form);
    dialog.addEventListener('close', () => {
      const entry = dialog.returnValue === 'cancel' ? null : entries.find((item) => item.id === select.value);
      dialog.remove();
      resolve(entry ?? null);
    }, { once: true });
    dialog.addEventListener('cancel', () => { dialog.returnValue = 'cancel'; });
    document.body.append(dialog);
    dialog.showModal();
  });
}
export class StoreAdapter {
  constructor({ owner = null, catalog = new BrowserCatalog(), picker = globalThis.showDirectoryPicker?.bind(globalThis),
    choose = chooseStored, download = downloadZip, clock, makeId = uuid } = {}) {
    this.owner = owner;
    this.catalog = catalog;
    this.picker = picker;
    this.choose = choose;
    this.download = download;
    this.clock = clock;
    this.makeId = makeId;
    this.stores = new Map();
    this.picking = false;
    this.generation = 0;
  }
  reset(owner) { this.owner = owner; this.generation++; this.stores.clear(); }
  async register(entry, backend) {
    const token = this.makeId();
    const store = new VersionedStore(backend, { token, location: entry.location, prefix: entry.prefix, clock: this.clock });
    this.stores.set(token, store);
    return store;
  }
  async request(q) {
    if (!this.owner) fail('a package must be loaded before opening a store', 'denied');
    const owner = this.owner;
    const generation = this.generation;
    if (q.operation === 'create') prefixOf(q.prefix);
    switch (q.operation) {
      case 'create':
      case 'open': {
        if (this.picking) fail('a store picker is already open', 'denied');
        this.picking = true;
        try {
          const id = this.makeId();
          let entry;
          let backend;
          if (this.picker) {
            const handle = await this.picker({ mode: 'readwrite' });
            if (await handle.queryPermission({ mode: 'readwrite' }) !== 'granted'
                && await handle.requestPermission({ mode: 'readwrite' }) !== 'granted') fail('store permission was denied', 'denied');
            entry = { id, owner, name: handle.name, handle, prefix: q.operation === 'create' ? prefixOf(q.prefix) : null,
              location: `Device folder: ${handle.name}` };
            backend = new DirectoryBackend(handle, handle.name);
          } else if (q.operation === 'open') {
            entry = await this.choose(await this.catalog.list(owner));
            if (!entry) return null;
            backend = entry.handle ? new DirectoryBackend(entry.handle, entry.name) : this.catalog.backend(entry.id);
            if (entry.handle && await entry.handle.requestPermission({ mode: 'readwrite' }) !== 'granted') fail('store permission was denied', 'denied');
          } else {
            const prefix = prefixOf(q.prefix);
            entry = { id, owner, name: prefix, prefix, location: `Browser storage: ${globalThis.location?.origin ?? 'this origin'} / ${prefix}` };
            backend = this.catalog.backend(id);
          }
          if (generation !== this.generation) fail('the running package changed', 'denied');
          const store = await this.register(entry, backend);
          try {
            const result = q.operation === 'create' ? await store.create(q.prefix, q.files, q.label) : await store.open();
            entry.prefix = store.prefix;
            try { await this.catalog.add(entry); } catch (error) {
              if (!entry.handle) throw error;
            }
            return result;
          } catch (error) { this.stores.delete(store.token); throw error; }
        } finally { this.picking = false; }
      }
      case 'read': return this.resolve(q.store).read(q.revision);
      case 'write': return this.resolve(q.store).write(q.revision, q.files, q.label);
      case 'history': return this.resolve(q.store).history();
      case 'export': {
        const store = this.resolve(q.store);
        const snapshot = await store.exportSnapshot();
        await this.download(snapshot.bytes, store.prefix + '.zip');
        return snapshot.receipt;
      }
      default: fail('unknown store operation', 'unsupported');
    }
  }
  resolve(token) {
    const store = this.stores.get(token);
    if (!store) fail('store capability is not owned by this session', 'denied');
    return store;
  }
}
function downloadZip(bytes, name) {
  const url = URL.createObjectURL(new Blob([bytes], { type: 'application/zip' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

// Uncompressed ZIP, including UTF-8 paths and CRC32, uses no product dependency.
const CRC_TABLE = Uint32Array.from({ length: 256 }, (_, byte) => {
  let crc = byte;
  for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
  return crc >>> 0;
});
export function zip(files) {
  const chunks = [];
  const directory = [];
  let offset = 0;
  const put = (size) => { const bytes = new Uint8Array(size); return [bytes, new DataView(bytes.buffer)]; };
  for (const { path, bytes } of files) {
    const name = utf8.encode(safePath(path));
    if (name.length > 65535 || bytes.length > 0xffffffff) fail('export is too large');
    let crc = 0xffffffff;
    for (const byte of bytes) crc = (crc >>> 8) ^ CRC_TABLE[(crc ^ byte) & 255];
    crc = (crc ^ 0xffffffff) >>> 0;
    const [local, l] = put(30);
    l.setUint32(0, 0x04034b50, true); l.setUint16(4, 20, true); l.setUint16(6, 0x800, true);
    l.setUint32(14, crc, true); l.setUint32(18, bytes.length, true); l.setUint32(22, bytes.length, true); l.setUint16(26, name.length, true);
    const [central, c] = put(46);
    c.setUint32(0, 0x02014b50, true); c.setUint16(4, 20, true); c.setUint16(6, 20, true); c.setUint16(8, 0x800, true);
    c.setUint32(16, crc, true); c.setUint32(20, bytes.length, true); c.setUint32(24, bytes.length, true); c.setUint16(28, name.length, true); c.setUint32(42, offset, true);
    chunks.push(local, name, bytes);
    directory.push(central, name);
    offset += local.length + name.length + bytes.length;
  }
  if (files.length > 65535 || offset > 0xffffffff) fail('export is too large');
  const start = offset;
  chunks.push(...directory);
  for (const bytes of directory) offset += bytes.length;
  const [end, e] = put(22);
  e.setUint32(0, 0x06054b50, true); e.setUint16(8, files.length, true); e.setUint16(10, files.length, true);
  e.setUint32(12, offset - start, true); e.setUint32(16, start, true);
  chunks.push(end);
  const output = new Uint8Array(offset + end.length);
  let position = 0;
  for (const bytes of chunks) { output.set(bytes, position); position += bytes.length; }
  return output;
}

export function archiveOwner(archive) {
  if (!(archive instanceof Uint8Array) || text.decode(archive.subarray(0, 8)) !== 'DSNPKG1\n') return null;
  let cursor = 8;
  while (cursor < archive.length) {
    const end = archive.indexOf(0, cursor);
    if (end < 0 || end + 9 > archive.length) return null;
    const path = text.decode(archive.subarray(cursor, end));
    const size = new DataView(archive.buffer, archive.byteOffset + end + 1, 8).getBigUint64(0);
    cursor = end + 9;
    if (size > BigInt(archive.length - cursor)) return null;
    if (path === 'package.dsn') {
      const source = text.decode(archive.subarray(cursor, cursor + Number(size)));
      return source.match(/^package\s+([^\s]+)\s*$/m)?.[1] ?? null;
    }
    cursor += Number(size);
  }
  return null;
}
