import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { spawn } from 'node:child_process';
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
function http(url, path = '/', method = 'GET') {
  return new Promise((resolve, reject) => {
    const operation = request(new URL(url), { path, method }, (response) => {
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
  assert.deepEqual(options, { package: '/app.dsnpkg', wasm: '/desen_shell_web.wasm', fallback: false, basePath: '/', bindings: '/bindings.json' });
  assert.deepEqual(Buffer.from(text.replace(scripts[0][0], placeholder)), await readFile(new URL('../web/index.html', import.meta.url)));
  const index = await http(f.url, '/index.html'); assert.equal(index.status, 200); assert.deepEqual(index.bytes, html.bytes);
  for (const asset of ['desen.js', 'engine.js', 'wire.js', 'worker.js', 'worker-engine.js', 'http.js', 'keys.js', 'store.js', 'desen_shell_web.wasm']) {
    const response = await http(f.url, `/${asset}`); assert.equal(response.status, 200, asset);
    assert.deepEqual(response.bytes, await readFile(new URL(`../web/${asset}`, import.meta.url)));
  }
  const archive = await http(f.url, options.package), configuration = await http(f.url, options.bindings), wasm = await http(f.url, options.wasm);
  for (const response of [archive, configuration, wasm]) assert.equal(response.status, 200);
  assert.equal(configuration.bytes.toString('utf8'), bindings);
  const engine = new Engine((await WebAssembly.instantiate(wasm.bytes, {})).instance);
  assert.equal(engine.load(1, archive.bytes, configuration.bytes).ok, true);
  await writeFile(join(f.directory, 'pages/home.dsn'), files['pages/home.dsn'].replace('320', '480'));
  const changed = await http(f.url, '/app.dsnpkg'); assert.equal(changed.status, 200); assert.notDeepEqual(changed.bytes, archive.bytes);
  await writeFile(join(f.cwd, 'private.env'), 'secret');
  assert.equal((await http(f.url, '/private.env')).status, 404);
  assert.equal((await http(f.url, '/desen_shell_web.wasm', 'HEAD')).bytes.length, 0);
});
