import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, readdir, realpath, rm, writeFile } from 'node:fs/promises';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { request } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Engine } from '../web/engine.js';

const files = {
  'package.dsn': 'desen 1\n\npackage example/preview\n  version: "1.0.0"\n  engine: "1.0"\n  entry: home\n',
  'pages/home.dsn': 'page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  appearance.fill.color: #FFFFFF\n  structure.screen: true\n',
};
const bindings = JSON.stringify({ desen: 1, package: 'example/preview', api: 'https://api.example/', data: {}, actions: {} });
async function fixture(t) {
  const cwd = await realpath(await mkdtemp(join(tmpdir(), 'desen-npm-native-run-'))), directory = join(cwd, 'desen.package');
  await mkdir(join(directory, 'pages'), { recursive: true });
  for (const [path, text] of Object.entries(files)) await writeFile(join(directory, path), text);
  const child = spawn(process.execPath, [fileURLToPath(new URL('../bin/desen.mjs', import.meta.url)), 'run', '--port', '0'], { cwd, stdio: ['ignore', 'pipe', 'pipe'] });
  let stdout = '', stderr = '';
  child.stderr.on('data', (bytes) => { stderr += bytes; });
  t.after(async () => { if (child.exitCode === null) { child.kill('SIGTERM'); await new Promise((resolve) => child.once('exit', resolve)); } await rm(cwd, { recursive: true, force: true }); });
  const url = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`native run did not start: ${stdout}${stderr}`)), 10000);
    child.on('error', (error) => { clearTimeout(timer); reject(error); });
    child.once('exit', (code) => { clearTimeout(timer); reject(new Error(`native run exited ${code}: ${stderr}`)); });
    child.stdout.on('data', (bytes) => { stdout += bytes; const found = / at (http:\/\/[^\s]+)\n/u.exec(stdout); if (found) { clearTimeout(timer); resolve(found[1]); } });
  });
  return { cwd, directory, url };
}
function http(url, path = '/', method = 'GET', headers = {}) {
  return new Promise((resolve, reject) => {
    const operation = request(new URL(url), { path, method, headers }, (response) => {
      const chunks = []; response.on('data', (chunk) => chunks.push(chunk));
      response.on('end', () => resolve({ status: response.statusCode, headers: response.headers, bytes: Buffer.concat(chunks) }));
    }); operation.on('error', reject); operation.end();
  });
}

test('npm run delegates to the native server with the actual installed browser runtime', async (t) => {
  const f = await fixture(t);
  await writeFile(join(f.cwd, 'bindings.json'), bindings);
  const location = new URL(f.url);
  assert.equal(location.pathname, '/'); assert.equal(location.search, '');
  const html = await http(f.url); assert.equal(html.status, 200); assert.equal(html.headers.location, undefined);
  assert.match(html.headers['content-type'], /^text\/html\b/u);
  const text = html.bytes.toString('utf8'), placeholder = '<script type="application/json" id="desen-start-options">{}</script>';
  const scripts = [...text.matchAll(/<script type="application\/json" id="desen-start-options">([^<]*)<\/script>/gu)];
  assert.equal(scripts.length, 1);
  const options = JSON.parse(scripts[0][1]);
  assert.match(options.runtimePath, /^\/_desen\/runtime\/[a-f0-9]{64}\/$/u);
  assert.deepEqual(options, { package: '/app.dsnpkg', wasm: `${options.runtimePath}desen_shell_web.wasm`, fallback: false, basePath: '/', runtimePath: options.runtimePath, bindings: '/bindings.json' });
  const assets = (await readdir(new URL('../web/', import.meta.url))).filter((name) => name.endsWith('.js') || name === 'desen_shell_web.wasm').sort();
  const preloads = assets.filter((name) => name.endsWith('.js')).map((name) => `<link rel="modulepreload" href="${options.runtimePath}${name}">`);
  preloads.push(`<link rel="preload" href="${options.wasm}" as="fetch" type="application/wasm" crossorigin="anonymous">`);
  let normalized = text.replace(scripts[0][0], placeholder);
  for (const preload of preloads) {
    assert.ok(text.split('</head>')[0].includes(preload), preload);
    normalized = normalized.replace(`${preload}\n`, '');
  }
  assert.deepEqual(Buffer.from(normalized), await readFile(new URL('../web/index.html', import.meta.url)));
  assert.equal(html.headers['cache-control'], 'no-cache');
  const index = await http(f.url, '/index.html'); assert.equal(index.status, 200); assert.deepEqual(index.bytes, html.bytes);
  for (const asset of assets) {
    const path = `${options.runtimePath}${asset}`;
    const response = await http(f.url, path); assert.equal(response.status, 200, asset);
    assert.deepEqual(response.bytes, await readFile(new URL(`../web/${asset}`, import.meta.url)));
    assert.equal(response.headers['cache-control'], 'public, max-age=31536000, immutable');
    assert.equal(response.headers.etag, `"${createHash('sha256').update(response.bytes).digest('hex')}"`);
    const unchanged = await http(f.url, path, 'GET', { 'If-None-Match': response.headers.etag });
    assert.equal(unchanged.status, 304); assert.equal(unchanged.bytes.length, 0);
    assert.equal(unchanged.headers['cache-control'], response.headers['cache-control']);
  }
  const archive = await http(f.url, options.package), configuration = await http(f.url, options.bindings), wasm = await http(f.url, options.wasm);
  for (const response of [archive, configuration, wasm]) assert.equal(response.status, 200);
  assert.equal(archive.headers['cache-control'], 'no-cache');
  assert.equal(configuration.headers['cache-control'], 'no-store');
  assert.equal(configuration.bytes.toString('utf8'), bindings);
  const engine = new Engine((await WebAssembly.instantiate(wasm.bytes, {})).instance);
  assert.equal(engine.load(1, archive.bytes, configuration.bytes).ok, true);
  await writeFile(join(f.directory, 'pages/home.dsn'), files['pages/home.dsn'].replace('320', '480'));
  const changed = await http(f.url, '/app.dsnpkg'); assert.equal(changed.status, 200); assert.notDeepEqual(changed.bytes, archive.bytes);
  await writeFile(join(f.cwd, 'private.env'), 'secret');
  assert.equal((await http(f.url, '/private.env')).status, 404);
  assert.equal((await http(f.url, options.wasm, 'HEAD')).bytes.length, 0);
});
