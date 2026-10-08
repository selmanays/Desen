import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, readFile, readdir, lstat, mkdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createHash } from 'node:crypto';
import { archiveFiles, installPull, pull, rust } from '../src/cli.mjs';

function archive(files) {
  return Buffer.concat([Buffer.from('DSNPKG1\n'), ...Object.entries(files).sort(([a], [b]) => Buffer.compare(Buffer.from(a), Buffer.from(b))).flatMap(([path, content]) => {
    const bytes = Buffer.from(content), length = Buffer.alloc(8); length.writeBigUInt64BE(BigInt(bytes.length));
    return [Buffer.from(`${path}\0`), length, bytes];
  })]);
}
const files = {
  'package.dsn': 'desen 1\n\npackage acme/store\n  version: "1.0.0"\n  engine: "1.0"\n  entry: home\n',
  'pages/home.dsn': 'page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n',
  'contract.dsn': 'action submit(order: text): none\n',
  'assets/images/mark.png': Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42EAAAAASUVORK5CYII=", "base64"),
};
const source = archive(files), hash = createHash('sha256').update(source).digest('hex');
const publication = { identity: 'acme/store', version: '1.0.0', engine: '1.0', hash, archive: { name: 'store.dsnpkg', type: 'application/octet-stream', data: source.toString('base64') } };
const fetcher = async () => new Response(JSON.stringify(publication));

test('first pull verifies immutable archive bytes and prepares developer bindings', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-pull-'));
  try {
    const result = await pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher });
    assert.equal(result.version, '1.0.0');
    assert.deepEqual(await readFile(join(result.destination, 'assets/images/mark.png')), files['assets/images/mark.png']);
    const bindings = JSON.parse(await readFile(result.bindings, 'utf8'));
    assert.equal(bindings.package, 'acme/store'); assert.equal(bindings.api, '');
    assert.deepEqual(bindings.actions, { submit: { post: '' } });
    await assert.rejects(pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher }), /preserved/u);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('invalid hashes and unsafe archive paths leave the developer repository untouched', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-bad-'));
  try {
    await assert.rejects(pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher: async () => new Response(JSON.stringify({ ...publication, hash: '0'.repeat(64) })) }), /hash mismatch/u);
    assert.deepEqual(await readdir(cwd), []);
    assert.throws(() => archiveFiles(archive({ '../outside': 'bad' })), /unsafe/u);
    assert.throws(() => archiveFiles(archive({ 'a': 'x', 'a/child': 'x' })), /collision/u);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('npm uses the actual Rust checker and canonical formatter in WebAssembly', async () => {
  const encoded = Object.fromEntries(Object.entries(files).map(([path, bytes]) => [path, Buffer.from(bytes).toString('base64')]));
  const valid = await rust({ operation: 'check', files: encoded });
  assert.equal(valid.exit, 0, JSON.stringify(valid));
  const invalid = await rust({ operation: 'check', files: { ...encoded, 'pages/home.dsn': Buffer.from('page home\n\nthing home\n  bad.property: true\n  structure.screen: true\n').toString('base64') } });
  assert.equal(invalid.exit, 1); assert.ok(invalid.diagnostics.some((diagnostic) => diagnostic.code === 'D2102'));
  const formatted = await rust({ operation: 'fmt', files: { ...encoded, 'pages/home.dsn': Buffer.from('page home\n\nthing home\n  geometry.size.width:    320\n  geometry.size.height: 240\n  structure.screen: true\n').toString('base64') } });
  assert.equal(formatted.exit, 0);
  assert.equal(Buffer.from(formatted.files['pages/home.dsn'], 'base64').toString(), files['pages/home.dsn']);
});

test('metadata mismatches cannot install a published package', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-metadata-'));
  try {
    await assert.rejects(pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher: async () => new Response(JSON.stringify({ ...publication, version: '2.0.0' })) }), /metadata/u);
    assert.deepEqual(await readdir(cwd), []);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('contract requirements remain explicit empty fields in the binding skeleton', async () => {
  const encoded = Object.fromEntries(Object.entries(files).map(([path, bytes]) => [path, Buffer.from(bytes).toString('base64')]));
  encoded['contract.dsn'] = Buffer.from('data items(): list<text>\n  paginated: true\n\naction watch(): stream<text>\n  errors: [unavailable]\n').toString('base64');
  const result = await rust({ operation: 'bindings', files: encoded });
  assert.equal(result.exit, 0, JSON.stringify(result));
  assert.deepEqual(result.bindings.data.items, { get: '', page: { kind: '', param: '' } });
  assert.deepEqual(result.bindings.actions.watch, { post: '', stream: '', errors: { unavailable: [] } });
});

test('a bindings file created after staging is preserved and the partial pull is removed', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-race-'));
  try {
    const staging = join(cwd, 'pending-package'), bindingTemp = join(cwd, 'pending-bindings.json');
    const destination = join(cwd, 'store.desen'), bindingPath = join(cwd, 'bindings.json');
    await mkdir(join(staging, 'pages'), { recursive: true });
    await writeFile(join(staging, 'pages/home.dsn'), 'new package');
    await writeFile(bindingTemp, 'new bindings');
    // Another operation claims bindings after the pull's initial checks.
    await writeFile(bindingPath, 'developer bindings', { flag: 'wx' });
    await assert.rejects(installPull(staging, bindingTemp, destination, bindingPath, ['pages/home.dsn']), { code: 'EEXIST' });
    assert.equal(await readFile(bindingPath, 'utf8'), 'developer bindings');
    await assert.rejects(lstat(destination), { code: 'ENOENT' });
    assert.equal(await readFile(join(staging, 'pages/home.dsn'), 'utf8'), 'new package');
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('a concurrently created empty package directory cannot be replaced', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-folder-race-'));
  try {
    const staging = join(cwd, 'pending-package'), bindingTemp = join(cwd, 'pending-bindings.json');
    const destination = join(cwd, 'store.desen'), bindingPath = join(cwd, 'bindings.json');
    await mkdir(staging); await writeFile(join(staging, 'package.dsn'), 'new package');
    await writeFile(bindingTemp, 'new bindings'); await mkdir(destination);
    const before = await lstat(destination);
    await assert.rejects(installPull(staging, bindingTemp, destination, bindingPath, ['package.dsn']), { code: 'EEXIST' });
    const after = await lstat(destination);
    assert.equal(after.dev, before.dev); assert.equal(after.ino, before.ino);
    assert.deepEqual(await readdir(destination), []);
    await assert.rejects(lstat(bindingPath), { code: 'ENOENT' });
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('an oversized registry stream is cancelled before the rest of the body is read', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-stream-limit-'));
  let reads = 0, cancelled = false;
  const stream = new ReadableStream({
    pull(controller) {
      reads++;
      if (reads === 1) controller.enqueue(new Uint8Array([123, 125]));
      else if (reads === 2) controller.enqueue(new Uint8Array(256 * 1024 * 1024));
      else throw new Error('the rejected response must not be drained');
    },
    cancel() { cancelled = true; },
  }, { highWaterMark: 0 });
  const response = new Response(stream);
  response.arrayBuffer = () => { throw new Error('unbounded response reader used'); };
  try {
    await assert.rejects(pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher: async () => response }), /registry response too large/u);
    assert.equal(reads, 2); assert.equal(cancelled, true);
    assert.deepEqual(await readdir(cwd), []);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});
