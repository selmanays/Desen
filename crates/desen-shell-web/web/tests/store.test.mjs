// Run: node crates/desen-shell-web/web/tests/store.test.mjs
import { deepStrictEqual, strictEqual, rejects, match } from 'node:assert/strict';
import { webcrypto } from 'node:crypto';
import { test } from 'node:test';
import { VersionedStore, StoreAdapter, DirectoryBackend, archiveOwner, hashBytes, safePath, zip } from '../store.js';
Object.defineProperty(globalThis, 'crypto', { value: webcrypto, configurable: true });
const utf8 = new TextEncoder();
const text = new TextDecoder();
const input = (entries) => Object.entries(entries).map(([path, value]) => ({ path, bytes: utf8.encode(value) }));

class MemoryBackend {
  constructor() { this.files = new Map(); this.queue = Promise.resolve(); this.writes = []; this.rejectIndex = false; }
  async read(path) { return this.files.get(path)?.slice() ?? null; }
  async write(path, bytes) { this.files.set(path, bytes.slice()); this.writes.push(path); }
  async remove(path) { this.files.delete(path); }
  async list(prefix) { return [...this.files.keys()].filter((path) => path.startsWith(prefix)).sort(); }
  exclusive(action) { const result = this.queue.catch(() => {}).then(action); this.queue = result; return result; }
  async commitIndex(bytes, expected) {
    if (this.rejectIndex) throw new Error('disk full');
    const previous = await this.read('history/index.json');
    strictEqual(previous ? JSON.parse(text.decode(previous)).head : null, expected);
    await this.write('history/index.json', bytes);
  }
}
const backend = new MemoryBackend();
let clock = 1700000000000;
const store = new VersionedStore(backend, { token: 'capability', location: 'Device folder: test', clock: () => clock++ });
const first = await store.create('store.desen', input({ 'package.dsn': 'first', 'assets/a.png': 'same' }));
strictEqual(first.revision, 'r0000000000000001');
strictEqual(first.location, 'Device folder: test');
strictEqual(JSON.parse(text.decode(await backend.read('history/index.json'))).sequence, 1);
strictEqual(text.decode(await backend.read('store.desen/package.dsn')), 'first');
const unchanged = await store.write(first.revision, input({ 'package.dsn': 'first', 'assets/a.png': 'same' }));
strictEqual(unchanged.revision, first.revision);
const point = await store.write(first.revision, input({ 'package.dsn': 'first', 'assets/a.png': 'same' }), 'Checkout ready');
strictEqual(point.revision, 'r0000000000000002');
strictEqual(point.label, 'Checkout ready');
strictEqual((await backend.list('history/objects/')).length, 2, 'named points reuse bytes');
await rejects(store.write(first.revision, input({ 'package.dsn': 'stale' })), /saved revision changed/);
const second = await store.write(point.revision, input({ 'package.dsn': 'second', 'assets/a.png': 'same' }));
strictEqual((await backend.list('history/objects/')).length, 3, 'only changed file creates an object');
const old = await store.read(first.revision);
strictEqual(text.decode(old.files.get('package.dsn')), 'first');
const restored = await store.write(second.revision, [...old.files].map(([path, bytes]) => ({ path, bytes })));
strictEqual(restored.revision, 'r0000000000000004', 'restoring creates a new current revision');
strictEqual((await store.history()).length, 4, 'later history remains');
strictEqual((await store.history())[0].revision, restored.revision, 'public history is newest first');

backend.rejectIndex = true;
await rejects(store.write(restored.revision, input({ 'package.dsn': 'failed draft' })), /disk full/);
backend.rejectIndex = false;
const reopened = new VersionedStore(backend, { token: 'new session', location: 'same folder' });
const opened = await reopened.open();
strictEqual(opened.revision, restored.revision);
strictEqual(text.decode(await backend.read('store.desen/package.dsn')), 'first', 'open repairs interrupted mirror');
const abandoned = JSON.parse(text.decode(await backend.read('history/revisions/r0000000000000005.json')));
await rejects(reopened.read(abandoned.id), /not in this store/);
const digest = await hashBytes(utf8.encode('first'));
await backend.write('history/objects/' + digest, utf8.encode('tampered'));
await rejects(reopened.read(), /corrupt/);
await backend.write('history/objects/' + digest, utf8.encode('first'));

const historicalHash = await hashBytes(utf8.encode('second'));
await backend.write('history/objects/' + historicalHash, utf8.encode('tampered historical data'));
await rejects(reopened.export(), /historical.*corrupt/);
await backend.write('history/objects/' + historicalHash, utf8.encode('second'));
const archive = await reopened.export();
const knownZip = zip([{ path: 'crc.txt', bytes: utf8.encode('123456789') }]);
strictEqual(new DataView(knownZip.buffer).getUint32(14, true), 0xcbf43926, 'ZIP CRC32 follows the format');
const dv = new DataView(archive.buffer);
strictEqual(dv.getUint32(0, true), 0x04034b50);
strictEqual(dv.getUint32(archive.length - 22, true), 0x06054b50);
const exported = new Map();
let offset = 0;
while (dv.getUint32(offset, true) === 0x04034b50) {
  const length = dv.getUint32(offset + 18, true);
  const nameLength = dv.getUint16(offset + 26, true);
  const name = text.decode(archive.subarray(offset + 30, offset + 30 + nameLength));
  const start = offset + 30 + nameLength;
  exported.set(name, archive.subarray(start, start + length));
  offset = start + length;
}
strictEqual(text.decode(exported.get('store.desen/package.dsn')), 'first');
strictEqual(exported.has('history/index.json'), true);
strictEqual([...exported.keys()].filter((path) => path.startsWith('history/revisions/')).length, 4, 'orphan revisions are not exported');

const unownedBackend = new MemoryBackend();
const unownedStore = new VersionedStore(unownedBackend, { token: 'unowned', location: 'test' });
const unownedReceipt = await unownedStore.create('files', input({ 'a': 'owned' }));
await unownedBackend.write('files/precious.txt', utf8.encode('user-added'));
await rejects(unownedStore.write(unownedReceipt.revision, input({ 'a': 'changed' })), /outside this history/);
await rejects(unownedStore.open(), /outside this history/);
strictEqual(text.decode(await unownedBackend.read('files/precious.txt')), 'user-added', 'unknown user files are preserved');
strictEqual(text.decode(await unownedBackend.read('files/a')), 'owned', 'unowned-file refusal precedes mirror changes');

const interruptedBackend = new MemoryBackend();
interruptedBackend.rejectIndex = true;
const interruptedStore = new VersionedStore(interruptedBackend, { token: 'interrupted', location: 'test' });
await rejects(interruptedStore.create('files', input({ 'old': 'old' })), /disk full/);
strictEqual(await interruptedBackend.read('history/index.json'), null);
interruptedBackend.rejectIndex = false;
const retryStore = new VersionedStore(interruptedBackend, { token: 'retry', location: 'test' });
const retried = await retryStore.create('files', input({ 'new': 'new' }));
strictEqual(retried.revision, 'r0000000000000001');
strictEqual(await interruptedBackend.read('files/old'), null, 'retry removes only previously claimed mirror files');
strictEqual(text.decode(await interruptedBackend.read('files/new')), 'new');
strictEqual(await interruptedBackend.read('pending-create.json'), null);
strictEqual((await retryStore.history()).length, 1);

const boundaryBytes = new Uint8Array(16 * 1024 * 1024 - 1);
const boundaryBackend = new MemoryBackend();
const boundaryStore = new VersionedStore(boundaryBackend, { token: 'budget', location: 'test' });
await rejects(boundaryStore.create('files', [{ path: 'a', bytes: boundaryBytes }]), /full store read reply/);
strictEqual(boundaryBackend.writes.length, 0, 'receipt metadata is budgeted before initial durable writes');
const boundaryHead = await boundaryStore.create('files', input({ 'a': 'old' }));
const writesBeforeBoundary = boundaryBackend.writes.length;
await rejects(boundaryStore.write(boundaryHead.revision, [{ path: 'a', bytes: boundaryBytes }]), /full store read reply/);
strictEqual(boundaryBackend.writes.length, writesBeforeBoundary, 'oversized future read reply is rejected before writes');
strictEqual((await boundaryStore.read()).revision, boundaryHead.revision);
strictEqual(text.decode(await boundaryBackend.read('files/a')), 'old');

for (const path of ['../escape', '/absolute', 'a/../b', 'a\\b', 'a:b', 'control\u0001', '.hidden', 'a//b', 'caf\u0065\u0301']) {
  await rejects(async () => safePath(path), /relative path/);
}
await rejects(store.write(restored.revision, input({ 'same': '', 'same-other': '', 'same/child': '' })), /also a directory/);
await rejects(store.write(restored.revision, [{ path: 'a', bytes: new Uint8Array(16 * 1024 * 1024) }]), /response limit/);
const corrupt = JSON.parse(text.decode(await backend.read('history/revisions/' + restored.revision + '.json')));
corrupt.parent = corrupt.id;
await backend.write('history/revisions/' + restored.revision + '.json', utf8.encode(JSON.stringify(corrupt)));
await rejects(store.history(), /cycle/);

class MemoryCatalog {
  constructor() { this.entries = []; this.backends = new Map(); }
  async add(entry) { this.entries.push(entry); }
  async list(owner) { return this.entries.filter((entry) => entry.owner === owner); }
  async importSnapshot(entry, files, signal) {
    if (signal.aborted) throw new Error('import aborted');
    strictEqual(this.backends.has(entry.id), false);
    const backend = new MemoryBackend();
    for (const [path, bytes] of files) await backend.write(path, bytes);
    this.backends.set(entry.id, backend);
    this.entries.push(entry);
  }
  backend(id) { if (!this.backends.has(id)) this.backends.set(id, new MemoryBackend()); return this.backends.get(id); }
}
const catalog = new MemoryCatalog();
let ids = 0;
const options = { owner: 'org/editor', catalog, picker: null, makeId: () => `id${++ids}`, clock: () => 1700000000000 };
const adapter = new StoreAdapter(options);
const saved = await adapter.request({ operation: 'create', prefix: 'new.desen', files: input({ 'package.dsn': 'new' }), label: null });
match(saved.location, /^Browser storage:/);
strictEqual(catalog.entries.length, 1);
let exportToken;
let exportBase;
const exportAdapter = new StoreAdapter({ ...options, catalog: new MemoryCatalog(), download: async (bytes) => {
  strictEqual(new DataView(bytes.buffer).getUint32(0, true), 0x04034b50);
  await exportAdapter.request({ operation: 'write', store: exportToken, revision: exportBase, files: input({ 'package.dsn': 'newer' }) });
} });
const exportCreated = await exportAdapter.request({ operation: 'create', prefix: 'export.desen', files: input({ 'package.dsn': 'exported' }) });
exportToken = exportCreated.store;
exportBase = exportCreated.revision;
const exportReceipt = await exportAdapter.request({ operation: 'export', store: exportToken });
strictEqual(exportReceipt.revision, exportBase, 'export receipt identifies the handed-off snapshot even if a newer save completes');
strictEqual((await exportAdapter.request({ operation: 'read', store: exportToken })).revision, 'r0000000000000002');
const nextSession = new StoreAdapter({ ...options, choose: async (entries) => entries[0] });
await rejects(nextSession.request({ operation: 'history', store: saved.store }), /not owned/);
const picked = await nextSession.request({ operation: 'open' });
strictEqual(text.decode(picked.files.get('package.dsn')), 'new');
strictEqual(picked.store === saved.store, false, 'opening grants a new session capability');
const otherPackage = new StoreAdapter({ ...options, owner: 'other/product', choose: async (entries) => { strictEqual(entries.length, 0); return null; } });
strictEqual(await otherPackage.request({ operation: 'open' }), null);
const cancelled = new StoreAdapter({ ...options, picker: async () => { throw new DOMException('cancel', 'AbortError'); } });
await rejects(cancelled.request({ operation: 'open' }), (error) => error.name === 'AbortError');

let permissions = 'denied';
const directory = new DirectoryBackend({ queryPermission: async () => permissions }, 'test');
await rejects(directory.read('package.dsn'), (error) => error.kind === 'denied');

// File-system handles grant only the selected root, with real relative reads.
class TestDirectory {
  constructor(files, path = '', state = null, empty = []) {
    this.path = path; this.name = path.split('/').at(-1) || 'chosen'; this.kind = 'directory';
    this.state = state ?? { files: new Map(files), directories: new Set(['', ...empty]), writes: [], reads: [], permissions: [] };
    for (const name of this.state.files.keys()) {
      const parts = name.split('/');
      for (let i = 1; i < parts.length; i++) this.state.directories.add(parts.slice(0, i).join('/'));
    }
  }
  async queryPermission({ mode }) { this.state.permissions.push(mode); return mode === 'readwrite' && this.state.readOnly ? 'denied' : 'granted'; }
  async requestPermission(options) { return this.queryPermission(options); }
  async getDirectoryHandle(name, { create = false } = {}) {
    const path = this.path ? `${this.path}/${name}` : name;
    if (!this.state.directories.has(path)) {
      if (!create) throw new DOMException('missing directory', 'NotFoundError');
      this.state.directories.add(path); this.state.writes.push(path);
    }
    return new TestDirectory(null, path, this.state);
  }
  async getFileHandle(name, { create = false } = {}) {
    const path = this.path ? `${this.path}/${name}` : name, state = this.state;
    if (!state.files.has(path)) {
      if (!create) throw new DOMException('missing file', 'NotFoundError');
      state.files.set(path, new Uint8Array()); state.writes.push(path);
    }
    return { name, kind: 'file',
      getFile: async () => {
        state.reads.push(path);
        return { size: state.files.get(path).length, arrayBuffer: async () => state.files.get(path).slice().buffer };
      },
      createWritable: async () => ({
        write: async (bytes) => { state.files.set(path, bytes.slice()); state.writes.push(path); },
        close: async () => {}, abort: async () => {},
      }),
    };
  }
  async *entries() {
    const prefix = this.path ? this.path + '/' : '';
    const entries = new Set();
    for (const path of [...this.state.directories, ...this.state.files.keys()]) {
      if (path.startsWith(prefix) && path !== this.path && !path.slice(prefix.length).includes('/')) entries.add(path.slice(prefix.length));
    }
    for (const name of entries) {
      const path = prefix + name;
      yield [name, this.state.directories.has(path) ? await this.getDirectoryHandle(name) : await this.getFileHandle(name)];
    }
  }
  async removeEntry(name) { this.state.files.delete(this.path ? `${this.path}/${name}` : name); }
}
Object.defineProperty(globalThis, 'navigator', { value: { locks: { request: async (_key, action) => action() } }, configurable: true });
const ordinaryRoot = new TestDirectory(input({ 'package.dsn': 'ordinary', 'pages/page.dsn': 'page page' }).map(({ path, bytes }) => [path, bytes]));
ordinaryRoot.state.readOnly = true;
const ordinaryCatalog = new MemoryCatalog();
const ordinaryAdapter = new StoreAdapter({ ...options, catalog: ordinaryCatalog, picker: async ({ mode }) => { strictEqual(mode, 'read'); return ordinaryRoot; } });
const ordinary = await ordinaryAdapter.request({ operation: 'open' });
deepStrictEqual(Object.keys(ordinary), ['files'], 'ordinary folders have no invented saved receipt');
strictEqual(text.decode(ordinary.files.get('package.dsn')), 'ordinary');
strictEqual(ordinaryRoot.state.writes.length, 0, 'import never writes in the selected folder');
strictEqual(ordinaryRoot.state.permissions.every((mode) => mode === 'read'), true, 'ordinary imports need only read permission');
strictEqual(ordinaryAdapter.stores.size, 0, 'an import grants no persistent write capability');
strictEqual(ordinaryCatalog.entries.length, 0, 'imports are not recorded as saved browser stores');

await test('directory handle import ignores hidden files and subtrees at every depth', async () => {
  const root = new TestDirectory(input({
    'package.dsn': 'source', 'pages/page.dsn': 'page page',
    '.metadata': 'root metadata', '.cache/private.txt': 'hidden subtree',
    'pages/.metadata': 'nested metadata', 'pages/.cache/private.txt': 'nested hidden subtree',
  }).map(({ path, bytes }) => [path, bytes]));
  const before = [...root.state.files].map(([path, bytes]) => [path, bytes.slice()]);
  const result = await new StoreAdapter({ ...options, catalog: new MemoryCatalog(), picker: async () => root }).request({ operation: 'open' });
  deepStrictEqual([...result.files.keys()], ['package.dsn', 'pages/page.dsn']);
  deepStrictEqual(root.state.reads.sort(), ['package.dsn', 'pages/page.dsn'], 'hidden bytes are never opened');
  deepStrictEqual([...root.state.files], before, 'import preserves all selected device files');
  strictEqual(root.state.writes.length, 0);
});

await test('directory store creation preserves hidden entries in an otherwise empty chosen folder', async () => {
  const hidden = input({ '.metadata': 'root metadata', '.cache/private': 'hidden subtree' });
  const root = new TestDirectory(hidden.map(({ path, bytes }) => [path, bytes]));
  const adapter = new StoreAdapter({ ...options, catalog: new MemoryCatalog(), picker: async () => root });
  const saved = await adapter.request({ operation: 'create', prefix: 'source', files: input({ 'package.dsn': 'first save' }) });
  strictEqual(saved.revision, 'r0000000000000001');
  strictEqual(text.decode(root.state.files.get('source/package.dsn')), 'first save');
  for (const { path, bytes } of hidden) deepStrictEqual(root.state.files.get(path), bytes, 'initial save preserves hidden files');
});

const savedRoot = new TestDirectory(retryStore.backend.files);
const savedAdapter = new StoreAdapter({ ...options, catalog: new MemoryCatalog(), picker: async () => savedRoot });
const savedOpen = await savedAdapter.request({ operation: 'open' });
strictEqual(savedOpen.revision, retried.revision, 'the same request still opens a durable store');
strictEqual(text.decode(savedOpen.files.get('new')), 'new');
strictEqual(savedAdapter.stores.size, 1);
await test('saved directory recovery preserves hidden entries and still rejects unowned visible files', async () => {
  const root = new TestDirectory([]);
  const original = new VersionedStore(new DirectoryBackend(root, 'hidden-recovery'), { token: 'original', location: 'device' });
  const saved = await original.create('source', input({ 'package.dsn': 'saved', 'pages/page.dsn': 'page page' }));
  const hidden = input({ '.metadata': 'root', '.cache/private': 'root subtree', 'source/.metadata': 'source', 'source/pages/.cache/private': 'nested' });
  for (const { path, bytes } of hidden) root.state.files.set(path, bytes);
  const selected = new TestDirectory(null, '', root.state);
  root.state.reads = [];
  const adapter = new StoreAdapter({ ...options, catalog: new MemoryCatalog(), picker: async () => selected });
  const opened = await adapter.request({ operation: 'open' });
  strictEqual(opened.revision, saved.revision);
  deepStrictEqual([...opened.files.keys()], ['package.dsn', 'pages/page.dsn']);
  const next = await adapter.request({ operation: 'write', store: opened.store, revision: opened.revision, files: input({ 'package.dsn': 'edited' }) });
  strictEqual(next.revision, 'r0000000000000002');
  for (const { path, bytes } of hidden) deepStrictEqual(root.state.files.get(path), bytes, 'recovery and save leave hidden entries intact');
  strictEqual(root.state.reads.some((path) => path.split('/').some((part) => part.startsWith('.'))), false);
  root.state.files.set('source/precious.txt', utf8.encode('unowned'));
  const writes = root.state.writes.length;
  await rejects(adapter.request({ operation: 'write', store: opened.store, revision: next.revision, files: input({ 'package.dsn': 'must not save' }) }), /outside this history/);
  strictEqual(root.state.writes.length, writes, 'visible unowned-file refusal still precedes changes');
  strictEqual(text.decode(root.state.files.get('source/precious.txt')), 'unowned');
});
const corruptRoot = new TestDirectory([['history/index.json', utf8.encode('broken')], ['package.dsn', utf8.encode('must not import')]]);
const corruptAdapter = new StoreAdapter({ ...options, picker: async () => corruptRoot });
await rejects(corruptAdapter.request({ operation: 'open' }), /JSON|invalid/i);
strictEqual(corruptRoot.state.writes.length, 0, 'corrupt history never falls back to import');
const incompleteRoot = new TestDirectory([['package.dsn', utf8.encode('must not import')]], '', null, ['history']);
await rejects(new StoreAdapter({ ...options, picker: async () => incompleteRoot }).request({ operation: 'open' }), /history|revision/i);
strictEqual(incompleteRoot.state.writes.length, 0);
const unfinishedRoot = new TestDirectory([['pending-create.json', utf8.encode('unfinished claim')], ['package.dsn', utf8.encode('must not import')]]);
await rejects(new StoreAdapter({ ...options, picker: async () => unfinishedRoot }).request({ operation: 'open' }), /history|revision/i);
strictEqual(unfinishedRoot.state.writes.length, 0);
const oversizedFolder = new TestDirectory([['a', boundaryBytes]]);
await rejects(new StoreAdapter({ ...options, picker: async () => oversizedFolder }).request({ operation: 'open' }), /full folder read reply/);
strictEqual(oversizedFolder.state.writes.length, 0);
const changedOwnerRoot = new TestDirectory([['package.dsn', utf8.encode('old owner')]]);
const changedOwner = new StoreAdapter({ ...options, picker: async () => changedOwnerRoot });
const previousHandle = changedOwnerRoot.getFileHandle.bind(changedOwnerRoot);
changedOwnerRoot.getFileHandle = async (...args) => {
  const handle = await previousHandle(...args);
  const oldGet = handle.getFile;
  handle.getFile = async () => { changedOwner.reset('other/package'); return oldGet(); };
  return handle;
};
await rejects(changedOwner.request({ operation: 'open' }), (error) => error.kind === 'denied');
strictEqual(changedOwner.stores.size, 0, 'an in-flight import cannot survive a package change');

const importFiles = new Map([['package.dsn', utf8.encode('browser import')], ['assets/raw.bin', new Uint8Array([0, 255])]]);
const fallbackImport = new StoreAdapter({ ...options, catalog: new MemoryCatalog(), choose: async (entries) => { strictEqual(entries.length, 0); return { files: importFiles }; } });
const imported = await fallbackImport.request({ operation: 'open' });
deepStrictEqual(Object.keys(imported), ['files']);
deepStrictEqual(imported.files.get('assets/raw.bin'), new Uint8Array([0, 255]));
strictEqual(fallbackImport.stores.size, 0, 'the browser chooser can import without making a saved store');
await rejects(new StoreAdapter({ ...options, choose: async () => ({ files: new Map([['../outside', utf8.encode('bad')]]) }) }).request({ operation: 'open' }), /relative path/);

// Exercise the actual browser fallback chooser and directory-input branch.
let folderSelection, dialogSelection, folderPrompts = 0, dialogs = 0;
class PickerElement {
  constructor(tag) { this.tag = tag; this.children = []; this.listeners = new Map(); this.returnValue = ''; if (tag === 'input') this.webkitdirectory = false; }
  append(...children) { this.children.push(...children); }
  addEventListener(type, action) { this.listeners.set(type, action); }
  remove() {}
  close(value = '') { this.returnValue = value; this.listeners.get('close')?.(); }
  showModal() { dialogs++; dialogSelection(this); }
  click() {
    if (this.tag === 'input') {
      folderPrompts++;
      if (folderSelection === null) this.listeners.get('cancel')?.();
      else { this.files = folderSelection; this.listeners.get('change')?.(); }
    } else this.listeners.get('click')?.();
  }
}
globalThis.document = { createElement: (tag) => new PickerElement(tag), body: { append() {} } };
const selectedFile = (path, bytes) => ({ webkitRelativePath: path, size: bytes.length, arrayBuffer: async () => bytes.slice().buffer });
await test('directory input import ignores hidden files without weakening relative paths or revision validation', async () => {
  const ignored = (path) => ({ webkitRelativePath: path, size: 256 * 1024 * 1024 + 1, arrayBuffer: async () => { throw new Error('hidden bytes must not be read'); } });
  const catalog = new MemoryCatalog();
  const adapter = new StoreAdapter({ ...options, catalog });
  folderSelection = [selectedFile('chosen/package.dsn', utf8.encode('fallback source')), selectedFile('chosen/pages/page.dsn', utf8.encode('page page')),
    ignored('chosen/.metadata'), ignored('chosen/.cache/private'), ignored('chosen/pages/.metadata'), ignored('chosen/pages/.cache/private')];
  const opened = await adapter.request({ operation: 'open' });
  deepStrictEqual([...opened.files.keys()], ['package.dsn', 'pages/page.dsn']);
  strictEqual(text.decode(opened.files.get('package.dsn')), 'fallback source');
  strictEqual(catalog.entries.length, 0);
  folderSelection = [...exported].map(([path, bytes]) => selectedFile('chosen/' + path, bytes));
  folderSelection.push(ignored('chosen/.metadata'), ignored('chosen/store.desen/.cache/private'));
  const saved = await adapter.request({ operation: 'open' });
  strictEqual(saved.revision, restored.revision, 'the fallback still validates and imports committed history');
  strictEqual(text.decode(saved.files.get('package.dsn')), 'first');
  const rejected = new StoreAdapter({ ...options, catalog: new MemoryCatalog() });
  for (const path of ['chosen/../outside', 'chosen/.cache/../outside', 'chosen/a\\b', 'chosen/a:b', 'chosen/a//b']) {
    folderSelection = [selectedFile(path, utf8.encode('invalid'))];
    await rejects(rejected.request({ operation: 'open' }), /relative (path|folder)/);
  }
  const invalidHistory = new Map(exported);
  const revisionPath = 'history/revisions/' + restored.revision + '.json';
  const revision = JSON.parse(text.decode(invalidHistory.get(revisionPath)));
  revision.files['.hidden'] = digest;
  invalidHistory.set(revisionPath, utf8.encode(JSON.stringify(revision)));
  folderSelection = [...invalidHistory].map(([path, bytes]) => selectedFile('chosen/' + path, bytes));
  await rejects(rejected.request({ operation: 'open' }), /relative path/);
  strictEqual(rejected.catalog.entries.length, 0, 'invalid revision paths grant no durable store');
});
folderSelection = [selectedFile('chosen/package.dsn', utf8.encode('actual picker')), selectedFile('chosen/assets/raw.bin', new Uint8Array([0, 255]))];
const emptyBrowserCatalog = new MemoryCatalog();
const actualFolderAdapter = new StoreAdapter({ ...options, catalog: emptyBrowserCatalog });
const actualFolder = await actualFolderAdapter.request({ operation: 'open' });
strictEqual(text.decode(actualFolder.files.get('package.dsn')), 'actual picker');
deepStrictEqual(actualFolder.files.get('assets/raw.bin'), new Uint8Array([0, 255]));
strictEqual(dialogs, 0, 'an empty browser catalog opens the directory picker directly');
strictEqual(actualFolderAdapter.stores.size, 0);
strictEqual(emptyBrowserCatalog.entries.length, 0);
const orphanPath = 'history/revisions/r0000000000000009.json';
folderSelection = [...exported].map(([path, bytes]) => selectedFile('chosen/' + path, bytes));
folderSelection.push(selectedFile('chosen/' + orphanPath, utf8.encode('uncommitted bytes')));
const importedCatalog = new MemoryCatalog();
const importedStoreAdapter = new StoreAdapter({ ...options, catalog: importedCatalog });
const importedStore = await importedStoreAdapter.request({ operation: 'open' });
strictEqual(importedStore.revision, restored.revision, 'a read-only folder picker preserves the committed revision');
match(importedStore.location, /^Browser storage:/, 'the new write capability belongs to the browser, not the selected device folder');
strictEqual(text.decode(importedStore.files.get('package.dsn')), 'first');
strictEqual(await importedCatalog.backend(importedCatalog.entries[0].id).read(orphanPath), null, 'uncommitted files are not imported');
deepStrictEqual((await importedStoreAdapter.request({ operation: 'history', store: importedStore.store })).map((entry) => entry.revision),
  [restored.revision, second.revision, point.revision, first.revision]);
strictEqual(text.decode((await importedStoreAdapter.request({ operation: 'read', store: importedStore.store, revision: second.revision })).files.get('package.dsn')), 'second');
const importedWrite = await importedStoreAdapter.request({ operation: 'write', store: importedStore.store, revision: restored.revision, files: input({ 'package.dsn': 'browser edit' }) });
strictEqual(importedWrite.revision, 'r0000000000000005');
strictEqual(text.decode(exported.get('store.desen/package.dsn')), 'first', 'import leaves the selected device bytes unchanged');
const reopenImported = await new StoreAdapter({ ...options, catalog: importedCatalog, choose: async (entries) => entries[0] }).request({ operation: 'open' });
strictEqual(reopenImported.revision, importedWrite.revision, 'the imported store persists for another editing session');
strictEqual(text.decode(reopenImported.files.get('package.dsn')), 'browser edit');
const corruptHistory = new Map(exported);
corruptHistory.set('history/objects/' + historicalHash, utf8.encode('corrupt old revision'));
folderSelection = [...corruptHistory].map(([path, bytes]) => selectedFile('chosen/' + path, bytes));
const rejectedCatalog = new MemoryCatalog();
const rejectedAdapter = new StoreAdapter({ ...options, catalog: rejectedCatalog });
await rejects(rejectedAdapter.request({ operation: 'open' }), /historical.*corrupt/);
strictEqual(rejectedCatalog.entries.length, 0, 'corrupt history creates no catalog entry');
strictEqual(rejectedCatalog.backends.size, 0, 'historical object validation precedes all durable writes');
strictEqual(rejectedAdapter.stores.size, 0);
strictEqual((await importedStoreAdapter.request({ operation: 'read', store: importedStore.store })).revision, importedWrite.revision, 'another saved capability remains valid after a rejected import');
folderSelection = [selectedFile('chosen/history/objects/' + digest, utf8.encode('first'))];
await rejects(rejectedAdapter.request({ operation: 'open' }), /incomplete revision history/);
folderSelection = [selectedFile('chosen/pending-create.json', utf8.encode('unfinished'))];
await rejects(rejectedAdapter.request({ operation: 'open' }), /incomplete revision history/);
folderSelection = [{ webkitRelativePath: 'chosen/history/index.json', size: 64 * 1024 * 1024 + 1, arrayBuffer: async () => { throw new Error('oversized store bytes must not be read'); } }];
await rejects(rejectedAdapter.request({ operation: 'open' }), /store file exceeds/);
folderSelection = Array.from({ length: 5 }, (_, index) => ({ webkitRelativePath: `chosen/history/objects/${index}`, size: 64 * 1024 * 1024, arrayBuffer: async () => { throw new Error('oversized archive must not be read'); } }));
await rejects(rejectedAdapter.request({ operation: 'open' }), /store folder exceeds/);
folderSelection = new Array(1000001);
await rejects(rejectedAdapter.request({ operation: 'open' }), /too many files/);
strictEqual(rejectedCatalog.backends.size, 0);
folderSelection = [...exported].map(([path, bytes]) => selectedFile('chosen/' + path, bytes));
const deniedCatalog = new MemoryCatalog();
deniedCatalog.importSnapshot = async () => { throw new Error('browser storage full'); };
const deniedAdapter = new StoreAdapter({ ...options, catalog: deniedCatalog });
await rejects(deniedAdapter.request({ operation: 'open' }), /storage full/);
strictEqual(deniedAdapter.stores.size, 0, 'a failed durable import grants no capability');
const resetCatalog = new MemoryCatalog();
const resetAdapter = new StoreAdapter({ ...options, catalog: resetCatalog });
resetCatalog.importSnapshot = async (_entry, _files, signal) => {
  resetAdapter.reset('other/product');
  strictEqual(signal.aborted, true, 'a package reset cancels the pending import transaction');
  throw new Error('import aborted');
};
await rejects(resetAdapter.request({ operation: 'open' }), (error) => error.kind === 'denied');
strictEqual(resetCatalog.entries.length, 0);
strictEqual(resetAdapter.stores.size, 0);
const largeBytes = new Uint8Array(9 * 1024 * 1024);
largeBytes[largeBytes.length - 1] = 255;
const largeBackend = new MemoryBackend();
const largeStore = new VersionedStore(largeBackend, { token: 'source', location: 'device' });
await largeStore.create('large.desen', [{ path: 'assets/raw.bin', bytes: largeBytes }]);
folderSelection = [...largeBackend.files].map(([path, bytes]) => selectedFile('chosen/' + path, bytes));
strictEqual(folderSelection.reduce((sum, file) => sum + file.size, 0) > 16 * 1024 * 1024, true);
const largeAdapter = new StoreAdapter({ ...options, catalog: new MemoryCatalog() });
const largeImported = await largeAdapter.request({ operation: 'open' });
strictEqual(largeImported.files.get('assets/raw.bin').length, largeBytes.length, 'source plus history may exceed the reply budget while the actual read fits');
strictEqual(largeImported.files.get('assets/raw.bin').at(-1), 255, 'the persisted object retains real binary bytes');
const boundaryHash = await hashBytes(boundaryBytes);
const oversizedReceipt = new Map([
  ['history/index.json', utf8.encode(JSON.stringify({ version: 1, prefix: 'large.desen', head: first.revision, sequence: 1 }))],
  ['history/revisions/' + first.revision + '.json', utf8.encode(JSON.stringify({ id: first.revision, parent: null, time_ms: 1, label: null, prefix: 'large.desen', files: { a: boundaryHash } }))],
  ['history/objects/' + boundaryHash, boundaryBytes], ['large.desen/a', boundaryBytes],
]);
folderSelection = [...oversizedReceipt].map(([path, bytes]) => selectedFile('chosen/' + path, bytes));
await rejects(rejectedAdapter.request({ operation: 'open' }), /full store read reply/);
strictEqual(rejectedCatalog.backends.size, 0, 'the exact receipt budget is enforced before the persistent import');
folderSelection = [selectedFile('chosen/history/index.json', utf8.encode('broken history')), selectedFile('chosen/package.dsn', utf8.encode('must not import'))];
await rejects(actualFolderAdapter.request({ operation: 'open' }));
strictEqual(actualFolderAdapter.stores.size, 0);
folderSelection = [{ webkitRelativePath: 'chosen/package.dsn', size: 16 * 1024 * 1024, arrayBuffer: async () => { throw new Error('oversized bytes must not be read'); } }];
await rejects(actualFolderAdapter.request({ operation: 'open' }), /full folder read reply/);
folderSelection = [];
strictEqual((await actualFolderAdapter.request({ operation: 'open' })).files.size, 0, 'empty folder imports retain the ordinary empty map');
folderSelection = null;
strictEqual(await actualFolderAdapter.request({ operation: 'open' }), null, 'folder-picker cancellation preserves the session');
dialogSelection = (dialog) => {
  const form = dialog.children[0];
  const select = form.children.find((child) => child.tag === 'select');
  select.value = select.children[0].value;
  dialog.close();
};
const actualSaved = new StoreAdapter({ ...options }).request({ operation: 'open' });
strictEqual(text.decode((await actualSaved).files.get('package.dsn')), 'new', 'the same browser chooser opens its stored revisions');
folderSelection = [selectedFile('chosen/package.dsn', utf8.encode('chosen instead of saved'))];
dialogSelection = (dialog) => dialog.children[0].children.find((child) => child.textContent === 'Open folder').click();
const chooseFolder = await new StoreAdapter({ ...options }).request({ operation: 'open' });
deepStrictEqual(Object.keys(chooseFolder), ['files']);
strictEqual(text.decode(chooseFolder.files.get('package.dsn')), 'chosen instead of saved');
const unavailableCatalog = { list: async () => { throw new Error('IndexedDB unavailable'); } };
const withoutDatabase = await new StoreAdapter({ ...options, catalog: unavailableCatalog }).request({ operation: 'open' });
strictEqual(text.decode(withoutDatabase.files.get('package.dsn')), 'chosen instead of saved', 'a read-only folder import does not need persistent browser storage');
strictEqual(folderPrompts >= 7, true);

const header = utf8.encode('DSNPKG1\n');
const manifest = utf8.encode('desen 1\n\npackage org/product\n  version: "0.0.0"\n');
const path = utf8.encode('package.dsn');
const sourceArchive = new Uint8Array(header.length + path.length + 9 + manifest.length);
sourceArchive.set(header); sourceArchive.set(path, 8);
new DataView(sourceArchive.buffer).setBigUint64(8 + path.length + 1, BigInt(manifest.length));
sourceArchive.set(manifest, 8 + path.length + 9);
strictEqual(archiveOwner(sourceArchive), 'org/product');
strictEqual(archiveOwner(utf8.encode('bad')), null);
console.log('store: ok');

// The shell routes receipts without holding input messages behind disk work.
globalThis.window = globalThis;
globalThis.innerWidth = 640;
globalThis.innerHeight = 480;
globalThis.devicePixelRatio = 1;
globalThis.requestAnimationFrame = () => 1;
globalThis.document = { visibilityState: 'visible' };
Object.defineProperty(globalThis, 'navigator', { value: { platform: 'MacIntel', userAgent: 'test' }, configurable: true });
const { WebShell } = await import('../desen.js');
const messages = [];
const shell = new WebShell({
  engine: { send(message) { messages.push(message); return Promise.resolve({ type: 'none' }); } },
  canvas: { getContext: () => null }, panel: { note() {} },
});
shell.launched = true;
let finish;
shell.stores = { generation: 1, request: () => new Promise((resolve) => { finish = resolve; }) };
shell.request({ type: 'store', id: 100n, operation: 'write' });
shell.post({ type: 'input', input: { kind: 'pointer' } });
strictEqual(messages.length, 1, 'input crosses while save is still pending');
strictEqual(shell.pendingAsync, 0);
finish({ revision: 'r0000000000000001', time: 1 });
for (let i = 0; i < 20; i++) await Promise.resolve();
strictEqual(messages.at(-1).part.type, 'end');
deepStrictEqual(messages.at(-1).part.value.record, [['revision', 'r0000000000000001'], ['time', 1]]);
shell.stores.request = async () => { throw Object.assign(new Error('conflict'), { kind: 'conflict' }); };
shell.request({ type: 'store', id: 101n, operation: 'write' });
for (let i = 0; i < 20; i++) await Promise.resolve();
strictEqual(messages.at(-1).part.kind, 'conflict');
console.log('store shell: receipts, conflict and nonblocking background writes passed');
