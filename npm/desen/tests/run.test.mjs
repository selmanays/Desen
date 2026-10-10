import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, realpath, rename, rm, symlink, writeFile } from 'node:fs/promises';
import { request } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { archiveFiles, main } from '../src/cli.mjs';
import { startRun } from '../src/run.mjs';
import { Engine } from '../web/engine.js';

const files = {
  'package.dsn': 'desen 1\n\npackage example/preview\n  version: "1.0.0"\n  engine: "1.0"\n  entry: home\n',
  'pages/home.dsn': 'page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  appearance.fill.color: #FFFFFF\n  structure.screen: true\n',
};
const bindings = JSON.stringify({ desen: 1, package: 'example/preview', api: 'https://api.example/', data: {}, actions: {} });

async function fixture(t) {
  const cwd = await realpath(await mkdtemp(join(tmpdir(), 'desen-npm-run-')));
  const directory = join(cwd, 'desen', 'example', 'preview', 'desen.package');
  await mkdir(join(directory, 'pages'), { recursive: true });
  for (const [path, text] of Object.entries(files)) await writeFile(join(directory, path), text);
  const errors = [], running = [];
  t.after(async () => {
    for (const run of running) await run.close();
    await rm(cwd, { recursive: true, force: true });
  });
  return { cwd, directory, errors, async start(options = {}) {
    const run = await startRun({ cwd, port: 0, err: (error) => errors.push(error), ...options });
    running.push(run);
    return run;
  } };
}

function http(url, { path = '/', method = 'GET', headers = {} } = {}) {
  return new Promise((resolve, reject) => {
    const operation = request(new URL(url), { path, method, headers }, (response) => {
      const chunks = [];
      response.on('data', (chunk) => chunks.push(chunk));
      response.on('end', () => resolve({ status: response.statusCode, headers: response.headers, bytes: Buffer.concat(chunks) }));
    });
    operation.on('error', reject);
    operation.end();
  });
}

test('run discovers the pulled design and serves the shipped host and real engine with developer bindings', async (t) => {
  const f = await fixture(t);
  await writeFile(join(f.cwd, 'desen/example/preview/bindings.json'), bindings);
  const run = await f.start();
  assert.equal(run.directory, f.directory);
  assert.equal(run.bindings, join(f.cwd, 'desen/example/preview/bindings.json'));
  const redirect = await http(run.url);
  assert.equal(redirect.status, 302);
  const location = new URL(redirect.headers.location, run.url);
  assert.equal(location.searchParams.get('package'), '/app.dsnpkg');
  assert.equal(location.searchParams.get('wasm'), '/desen_shell_web.wasm');
  assert.equal(location.searchParams.get('bindings'), '/bindings.json');
  assert.equal(location.searchParams.get('fallback'), '0');
  const host = await http(run.url, { path: location.pathname + location.search });
  assert.equal(host.status, 200);
  assert.deepEqual(host.bytes, await readFile(new URL('../web/index.html', import.meta.url)));
  for (const asset of ['desen.js', 'engine.js', 'wire.js', 'worker.js', 'worker-engine.js', 'http.js', 'keys.js', 'store.js', 'desen_shell_web.wasm']) {
    const response = await http(run.url, { path: `/${asset}` });
    assert.equal(response.status, 200, asset);
    assert.equal(response.headers['content-type'], asset.endsWith('.wasm') ? 'application/wasm' : 'text/javascript; charset=utf-8');
    assert.deepEqual(response.bytes, await readFile(new URL(`../web/${asset}`, import.meta.url)));
  }
  const archive = await http(run.url, { path: '/app.dsnpkg' });
  assert.equal(archive.status, 200);
  assert.deepEqual(Object.fromEntries(Object.entries(archiveFiles(archive.bytes)).map(([path, bytes]) => [path, Buffer.from(bytes, 'base64').toString()])), files);
  const configuration = await http(run.url, { path: '/bindings.json' });
  assert.equal(configuration.status, 200);
  assert.equal(configuration.bytes.toString(), bindings);
  const wasm = await http(run.url, { path: '/desen_shell_web.wasm' });
  const engine = new Engine((await WebAssembly.instantiate(wasm.bytes, {})).instance);
  assert.equal(engine.load(1, archive.bytes, configuration.bytes).ok, true);
  assert.deepEqual(f.errors, []);
});

test('run reloads authored source and bindings without changing or copying the developer repository', async (t) => {
  const f = await fixture(t);
  await writeFile(join(f.cwd, 'desen/example/preview/bindings.json'), bindings);
  const run = await f.start();
  const before = await http(run.url, { path: '/app.dsnpkg' });
  const changed = files['pages/home.dsn'].replace('320', '480');
  await writeFile(join(f.directory, 'pages/home.dsn'), changed);
  const after = await http(run.url, { path: '/app.dsnpkg' });
  assert.equal(after.status, 200);
  assert.notDeepEqual(after.bytes, before.bytes);
  assert.equal(Buffer.from(archiveFiles(after.bytes)['pages/home.dsn'], 'base64').toString(), changed);
  const updated = bindings.replace('https://api.example/', 'https://other.example/');
  await writeFile(join(f.cwd, 'desen/example/preview/bindings.json'), updated);
  assert.equal((await http(run.url, { path: '/bindings.json' })).bytes.toString(), updated);
  assert.equal(await readFile(join(f.directory, 'pages/home.dsn'), 'utf8'), changed);
  assert.equal(await readFile(join(f.directory, 'package.dsn'), 'utf8'), files['package.dsn']);
  await writeFile(join(f.directory, 'pages/home.dsn'), 'page home\n\nthing home\n  bad.property: true\n');
  const invalid = await http(run.url, { path: '/app.dsnpkg' });
  assert.equal(invalid.status, 500);
  assert.ok(!invalid.bytes.includes(Buffer.from('DSNPKG1')));
  assert.match(f.errors.at(-1), /D2102/u);
});

test('run supports a design with no backend bindings and rejects an explicitly missing bindings file', async (t) => {
  const f = await fixture(t);
  const run = await f.start();
  assert.equal(run.bindings, undefined);
  const redirect = await http(run.url);
  assert.equal(new URL(redirect.headers.location, run.url).searchParams.has('bindings'), false);
  assert.equal((await http(run.url, { path: '/bindings.json' })).status, 404);
  const archive = await http(run.url, { path: '/app.dsnpkg' });
  const wasm = await http(run.url, { path: '/desen_shell_web.wasm' });
  assert.equal(new Engine((await WebAssembly.instantiate(wasm.bytes, {})).instance).load(1, archive.bytes).ok, true);
  await writeFile(join(f.cwd, 'desen/example/preview/bindings.json'), bindings);
  const configured = await http(run.url);
  assert.equal(new URL(configured.headers.location, run.url).searchParams.get('bindings'), '/bindings.json');
  assert.equal((await http(run.url, { path: '/bindings.json' })).bytes.toString(), bindings);
  await rm(join(f.cwd, 'desen/example/preview/bindings.json'));
  assert.equal(new URL((await http(run.url)).headers.location, run.url).searchParams.has('bindings'), false);
  assert.equal((await http(run.url, { path: '/bindings.json' })).status, 404);
  await assert.rejects(f.start({ bindings: 'missing.json' }), /selected bindings file does not exist/u);
});

test('run accepts a package working directory and explicit selection while ambiguous discovery fails', async (t) => {
  const f = await fixture(t);
  assert.equal((await f.start({ cwd: f.directory })).directory, f.directory);
  await mkdir(join(f.cwd, 'desen', 'example', 'another', 'desen.package'), { recursive: true });
  await assert.rejects(f.start(), /give one package folder with --package/u);
  assert.equal((await f.start({ given: 'desen/example/preview/desen.package' })).directory, f.directory);
  await assert.rejects(f.start({ given: 'desen/example/another/desen.package' }), /package\.dsn|package/u);
});

test('run discovers a canonical source folder directly and keeps legacy sibling binding support', async (t) => {
  const f = await fixture(t);
  const direct = join(f.cwd, 'desen.package');
  await rename(f.directory, direct);
  await writeFile(join(f.cwd, 'bindings.json'), bindings);
  const current = await f.start();
  assert.equal(current.directory, direct);
  assert.equal(current.bindings, join(f.cwd, 'bindings.json'));
  assert.equal((await http(current.url, { path: '/bindings.json' })).bytes.toString(), bindings);
  const legacy = join(f.cwd, 'desen', 'preview.desen');
  await rename(direct, legacy);
  await rename(join(f.cwd, 'bindings.json'), join(f.cwd, 'desen/bindings.json'));
  const previous = await f.start();
  assert.equal(previous.directory, legacy);
  assert.equal(previous.bindings, join(f.cwd, 'desen/bindings.json'));
  assert.equal((await http(previous.url, { path: '/bindings.json' })).bytes.toString(), bindings);
});

test('run refuses an invalid package before opening an HTTP listener', async (t) => {
  const f = await fixture(t);
  await writeFile(join(f.directory, 'pages/home.dsn'), 'page home\n\nthing home\n  bad.property: true\n');
  await assert.rejects(f.start(), /D2102/u);
});

test('run refuses symbolic links in selected packages, package children and binding paths', async (t) => {
  const f = await fixture(t);
  await symlink(f.directory, join(f.cwd, 'linked.desen'));
  await assert.rejects(f.start({ given: 'linked.desen' }), /symbolic link/u);
  await symlink(join(f.directory, 'pages/home.dsn'), join(f.directory, 'linked.dsn'));
  await assert.rejects(f.start(), /regular files|D/u);
  await rm(join(f.directory, 'linked.dsn'));
  await symlink(join(f.directory, 'pages'), join(f.directory, 'linked-pages'));
  await assert.rejects(f.start(), /regular files|D/u);
  await rm(join(f.directory, 'linked-pages'));
  await writeFile(join(f.cwd, 'binding-source.json'), bindings);
  await symlink(join(f.cwd, 'binding-source.json'), join(f.cwd, 'desen/example/preview/bindings.json'));
  await assert.rejects(f.start(), /symbolic link/u);
  await rm(join(f.cwd, 'desen/example/preview/bindings.json'));
  await mkdir(join(f.cwd, 'configuration'));
  await writeFile(join(f.cwd, 'configuration/bindings.json'), bindings);
  await symlink(join(f.cwd, 'configuration'), join(f.cwd, 'linked-configuration'));
  await assert.rejects(f.start({ bindings: 'linked-configuration/bindings.json' }), /symbolic link/u);
});

test('run detects package and binding symlinks introduced after startup instead of serving their targets', async (t) => {
  const f = await fixture(t);
  const path = join(f.cwd, 'desen/example/preview/bindings.json');
  await writeFile(path, bindings);
  const run = await f.start();
  await writeFile(join(f.cwd, 'secret.txt'), 'repository-secret');
  await rm(path);
  await symlink(join(f.cwd, 'secret.txt'), path);
  assert.equal((await http(run.url, { path: '/bindings.json' })).status, 500);
  const home = join(f.directory, 'pages/home.dsn');
  await rm(home);
  await symlink(join(f.cwd, 'secret.txt'), home);
  const response = await http(run.url, { path: '/app.dsnpkg' });
  assert.equal(response.status, 500);
  assert.ok(!response.bytes.includes(Buffer.from('repository-secret')));
});

test('run serves only mapped package and runtime routes, never arbitrary repository files', async (t) => {
  const f = await fixture(t);
  await writeFile(join(f.cwd, '.env'), 'repository-secret');
  const run = await f.start();
  for (const path of ['/.env', '/../.env', '/%2e%2e/.env', '/%2e%2e%2f.env', '/desen/example/preview/desen.package/package.dsn', '/package.dsn', '/src/cli.mjs', '/node_modules/desen/package.json']) {
    const response = await http(run.url, { path });
    assert.equal(response.status, 404, path);
    assert.ok(!response.bytes.includes(Buffer.from('repository-secret')), path);
  }
  assert.equal((await http(run.url, { path: '/desen.js?file=../.env' })).status, 200);
});

test('run checks Host, Origin, cross-site fetch metadata and permits only GET or HEAD', async (t) => {
  const f = await fixture(t), run = await f.start(), origin = new URL(run.url).origin;
  for (const headers of [{ Host: 'attacker.example' }, { Host: `localhost:${run.server.address().port}` }, { Origin: 'https://attacker.example' }, { 'Sec-Fetch-Site': 'cross-site' }]) {
    assert.equal((await http(run.url, { path: '/app.dsnpkg', headers })).status, 403);
  }
  assert.equal((await http(run.url, { path: 'https://attacker.example/app.dsnpkg' })).status, 403);
  const valid = await http(run.url, { path: '/app.dsnpkg', headers: { Origin: origin, 'Sec-Fetch-Site': 'same-origin' } });
  assert.equal(valid.status, 200);
  assert.equal(valid.headers['cache-control'], 'no-store');
  assert.equal(valid.headers['x-content-type-options'], 'nosniff');
  const head = await http(run.url, { path: '/app.dsnpkg', method: 'HEAD' });
  assert.equal(head.status, 200);
  assert.equal(head.bytes.length, 0);
  assert.equal(Number(head.headers['content-length']), valid.bytes.length);
  for (const method of ['POST', 'PUT', 'DELETE', 'OPTIONS']) {
    const response = await http(run.url, { method });
    assert.equal(response.status, 405, method);
    assert.equal(response.headers.allow, 'GET, HEAD');
  }
});

test('CLI run help succeeds and malformed or duplicate options stop before starting a server', async (t) => {
  const f = await fixture(t);
  const output = [], errors = [];
  assert.equal(await main(['run', '--help'], { cwd: f.cwd, out: (value) => output.push(value), err: (value) => errors.push(value) }), 0);
  assert.deepEqual(errors, []);
  assert.match(output.join('\n'), /desen run.*--package.*--bindings.*--port/u);
  const missing = [];
  assert.equal(await main(['run', '--package', 'missing.desen', '--port', '0'], { cwd: f.cwd, err: (value) => missing.push(value) }), 2);
  assert.match(missing[0], /selected package directory does not exist/u);
  for (const args of [['home'], ['--package'], ['--bindings', '--port', '0'], ['--host', '0.0.0.0'], ['--package', 'desen/example/preview/desen.package', '--package', 'desen/example/preview/desen.package'], ['--port', '0', '--port', '0'], ['--port', '65536'], ['--port', '1.5'], ['--port', '-1'], ['--port', 'abc']]) {
    const errors = [], output = [];
    assert.equal(await main(['run', ...args], { cwd: f.cwd, out: (value) => output.push(value), err: (value) => errors.push(value) }), 2, JSON.stringify(args));
    assert.deepEqual(output, []);
    assert.equal(errors.length, 1);
    assert.match(errors[0], /usage: desen run|invalid port/u);
  }
});
