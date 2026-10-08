// Run: node crates/desen-shell-web/web/tests/store.test.mjs
import { deepStrictEqual, strictEqual, rejects, match } from 'node:assert/strict';
import { webcrypto } from 'node:crypto';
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
