import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, readFile, readdir, lstat, mkdir, rm, writeFile, symlink } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { archiveFiles, installPull, pull, register, rust, updatePull } from '../src/cli.mjs';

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

test('prepack accepts prereleases only for the actual bundled engine version', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-prepack-'));
  const root = fileURLToPath(new URL('../', import.meta.url));
  const manifest = JSON.parse(await readFile(join(root, 'package.json'), 'utf8'));
  try {
    await mkdir(join(cwd, 'src'));
    await writeFile(join(cwd, 'src/package.mjs'), await readFile(join(root, 'src/package.mjs')));
    for (const path of ['src/cli.mjs', 'bin', 'web']) await symlink(join(root, path), join(cwd, path));
    for (const version of ['1.0.0', '1.0.0-beta.3', '1.0.0-preview.0']) {
      await writeFile(join(cwd, 'package.json'), JSON.stringify({ ...manifest, version }));
      assert.match(execFileSync(process.execPath, ['src/package.mjs'], { cwd, encoding: 'utf8' }), /engine ready/u);
    }
    for (const version of ['1.0.1-beta.3', '2.0.0', '1.0.0-beta.03', '1.0.0-']) {
      await writeFile(join(cwd, 'package.json'), JSON.stringify({ ...manifest, version }));
      assert.throws(() => execFileSync(process.execPath, ['src/package.mjs'], { cwd, stdio: 'pipe' }), /npm base version/u);
    }
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('first pull verifies immutable archive bytes and prepares developer bindings', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-pull-'));
  try {
    const result = await pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher });
    assert.equal(result.version, '1.0.0');
    assert.deepEqual(await readFile(join(result.destination, 'assets/images/mark.png')), files['assets/images/mark.png']);
    const bindings = JSON.parse(await readFile(result.bindings, 'utf8'));
    assert.equal(bindings.package, 'acme/store'); assert.equal(bindings.api, '');
    assert.deepEqual(bindings.actions, { submit: { post: '' } });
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

function published(content, version) {
  const source = archive({ ...content, 'package.dsn': files['package.dsn'].replace('1.0.0', version) });
  return { ...publication, version, hash: createHash('sha256').update(source).digest('hex'), archive: { ...publication.archive, data: source.toString('base64') } };
}

test('registered pulls update verified source and preserve exact developer bindings', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-update-'));
  try {
    const first = await pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher });
    const bindingText = '{ "desen": 1, "package": "acme/store", "api": "https://api.example", "actions": { "submit": { "post": "/orders" } } }\n';
    await writeFile(first.bindings, bindingText);
    const nextFiles = { ...files, 'pages/home.dsn': files['pages/home.dsn'].replace('320', '360') };
    delete nextFiles['assets/images/mark.png'];
    const next = published(nextFiles, '1.0.1');
    const registeredFetcher = async (url, options) => {
      if (url.pathname === '/v1/releases') {
        assert.equal(options.method, 'POST');
        assert.deepEqual(JSON.parse(options.body), { identity: 'acme/store', engine: '1.0.0', bindingsHash: createHash('sha256').update(bindingText).digest('hex') });
        return new Response(JSON.stringify(next));
      }
      assert.equal(url.searchParams.get('version'), '1.0.0');
      return new Response(JSON.stringify(publication));
    };
    const result = await pull(undefined, { cwd, registry: 'http://127.0.0.1:8000/', fetcher: registeredFetcher });
    assert.equal(result.version, '1.0.1');
    assert.equal(await readFile(result.bindings, 'utf8'), bindingText);
    assert.equal(await readFile(join(result.destination, 'pages/home.dsn'), 'utf8'), nextFiles['pages/home.dsn']);
    await assert.rejects(lstat(join(result.destination, 'assets/images/mark.png')), { code: 'ENOENT' });
    assert.deepEqual((await readdir(join(cwd, 'desen'))).sort(), ['bindings.json', 'store.desen']);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('changed local source and hidden developer files prevent a pull update', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-local-'));
  try {
    const first = await pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher });
    const page = join(first.destination, 'pages/home.dsn');
    const changed = files['pages/home.dsn'].replace('320', '321');
    await writeFile(page, changed);
    await assert.rejects(pull(undefined, { cwd, registry: 'http://127.0.0.1:8000/', fetcher }), /local package changes are preserved/u);
    assert.equal(await readFile(page, 'utf8'), changed);
    await writeFile(page, files['pages/home.dsn']);
    await writeFile(join(first.destination, '.notes'), 'developer notes');
    await assert.rejects(pull(undefined, { cwd, registry: 'http://127.0.0.1:8000/', fetcher }), /hidden package files are preserved/u);
    assert.equal(await readFile(join(first.destination, '.notes'), 'utf8'), 'developer notes');
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('bindings edited while a release downloads keep the previous package', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-binding-race-'));
  try {
    const first = await pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher });
    const bindingText = (await readFile(first.bindings, 'utf8')).replace('"api": ""', '"api": "https://api.example"');
    await writeFile(first.bindings, bindingText);
    const next = published({ ...files, 'pages/home.dsn': files['pages/home.dsn'].replace('320', '360') }, '1.0.1');
    const raced = async (url) => {
      if (url.pathname === '/v1/releases') {
        await writeFile(first.bindings, bindingText.replace('https://api.example', 'https://changed.example'));
        return new Response(JSON.stringify(next));
      }
      return fetcher();
    };
    await assert.rejects(pull(undefined, { cwd, registry: 'http://127.0.0.1:8000/', fetcher: raced }), /bindings changed during pull/u);
    assert.equal(await readFile(join(first.destination, 'pages/home.dsn'), 'utf8'), files['pages/home.dsn']);
    assert.match(await readFile(first.bindings, 'utf8'), /https:\/\/changed.example/u);
    assert.deepEqual((await readdir(join(cwd, 'desen'))).sort(), ['bindings.json', 'store.desen']);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('failed staged updates restore the previous package directory', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-update-failure-'));
  try {
    const first = await pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher });
    const text = await readFile(first.bindings, 'utf8');
    const previous = archiveFiles(source);
    await assert.rejects(updatePull(join(cwd, 'missing-stage'), first.destination, previous, first.bindings, text), { code: 'ENOENT' });
    assert.equal(await readFile(join(first.destination, 'package.dsn'), 'utf8'), files['package.dsn']);
    assert.equal(await readFile(first.bindings, 'utf8'), text);
    assert.deepEqual((await readdir(join(cwd, 'desen'))).sort(), ['bindings.json', 'store.desen']);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('register sends exact build bindings with authorization and validates its receipt', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-register-'));
  try {
    const first = await pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher });
    const text = await readFile(first.bindings, 'utf8');
    const options = { cwd, registry: 'http://127.0.0.1:8000/', token: 'test-registration-token', fetcher: async (url, options) => {
      assert.equal(url.pathname, '/v1/builds');
      assert.equal(options.headers.Authorization, 'Bearer test-registration-token');
      assert.deepEqual(JSON.parse(options.body), { identity: 'acme/store', engine: '1.0.0', bindings: text });
      return new Response(JSON.stringify({ identity: 'acme/store', engine: '1.0.0', bindingsHash: createHash('sha256').update(text).digest('hex') }));
    } };
    assert.equal((await register(options)).identity, 'acme/store');
    await assert.rejects(register({ ...options, token: undefined }), /DESEN_REGISTRY_TOKEN/u);
    await assert.rejects(register({ ...options, fetcher: async () => new Response(JSON.stringify({ identity: 'acme/store', engine: '1.0.0', bindingsHash: '0'.repeat(64) })) }), /registration metadata/u);
    await writeFile(first.bindings, Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf]), Buffer.from(text)]));
    await assert.rejects(register(options), SyntaxError);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('a registry release that fails local deploy check cannot replace existing source', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-release-check-'));
  try {
    const first = await pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher });
    const text = (await readFile(first.bindings, 'utf8')).replace('"api": ""', '"api": "https://api.example"');
    await writeFile(first.bindings, text);
    const next = published({ ...files, 'pages/home.dsn': files['pages/home.dsn'].replace('  structure.screen: true', '  interaction.pointer.click: invoke submit(order: "x")\n  structure.screen: true') }, '1.0.1');
    await assert.rejects(pull(undefined, { cwd, registry: 'http://127.0.0.1:8000/', fetcher: async (url) => new Response(JSON.stringify(url.pathname === '/v1/releases' ? next : publication)) }), /local deploy check/u);
    assert.equal(await readFile(join(first.destination, 'pages/home.dsn'), 'utf8'), files['pages/home.dsn']);
    assert.equal(await readFile(first.bindings, 'utf8'), text);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});

test('binding destinations inside published source are rejected before creating files', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'desen-npm-binding-location-'));
  try {
    await assert.rejects(pull('acme/store', { cwd, registry: 'http://127.0.0.1:8000/', fetcher, bindings: 'desen/store.desen/bindings.json' }), /outside the published package/u);
    assert.deepEqual(await readdir(cwd), []);
  } finally { await rm(cwd, { recursive: true, force: true }); }
});
