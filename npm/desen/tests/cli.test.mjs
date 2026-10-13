import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createHash } from 'node:crypto';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { tmpdir } from 'node:os';

const launcher = fileURLToPath(new URL('../bin/desen.mjs', import.meta.url));
const files = {
  'package.dsn': 'desen 1\n\npackage acme/store\n  version: "1.0.0"\n  engine: "1.0"\n  entry: home\n',
  'pages/home.dsn': 'page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n',
};
function archive(source) {
  return Buffer.concat([Buffer.from('DSNPKG1\n'), ...Object.entries(source).sort(([a], [b]) => Buffer.compare(Buffer.from(a), Buffer.from(b))).flatMap(([path, content]) => {
    const bytes = Buffer.from(content), length = Buffer.alloc(8); length.writeBigUInt64BE(BigInt(bytes.length));
    return [Buffer.from(`${path}\0`), length, bytes];
  })]);
}
function command(cwd, args, env = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [launcher, ...args], { cwd, env: { ...process.env, ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
    let stdout = '', stderr = '';
    child.stdout.on('data', (bytes) => { stdout += bytes; }); child.stderr.on('data', (bytes) => { stderr += bytes; });
    child.on('error', reject); child.on('exit', (code) => resolve({ code, stdout, stderr }));
  });
}
async function fixture(t) {
  const cwd = await realpath(await mkdtemp(join(tmpdir(), 'desen-native-adapter-')));
  t.after(() => rm(cwd, { recursive: true, force: true }));
  return cwd;
}

test('the npm command uses the native checker formatter and deployment diagnostics', async (t) => {
  const cwd = await fixture(t), source = join(cwd, 'desen.package');
  await mkdir(join(source, 'pages'), { recursive: true });
  for (const [path, bytes] of Object.entries(files)) await writeFile(join(source, path), bytes);
  assert.equal((await command(cwd, ['pull', '--help'])).code, 0);
  assert.equal((await command(cwd, ['check'])).code, 0);
  await writeFile(join(source, 'pages/home.dsn'), files['pages/home.dsn'].replace('100', '"bad size"'));
  const invalid = await command(cwd, ['check', '--format', 'json']);
  assert.equal(invalid.code, 1); assert.equal(JSON.parse(invalid.stdout).some((d) => d.code === 'D2406'), true);
  await writeFile(join(source, 'pages/home.dsn'), files['pages/home.dsn']);
  assert.equal((await command(cwd, ['fmt'])).code, 0);
  await writeFile(join(source, 'contract.dsn'), 'action submit(order: text): none\n');
  await writeFile(join(cwd, 'bindings.json'), JSON.stringify({ desen: 1, package: 'acme/store', api: 'https://api.example/', data: {}, actions: { submit: { post: '/orders' } } }));
  assert.equal((await command(cwd, ['check', '--bindings', 'bindings.json'])).code, 0);
  assert.equal((await command(cwd, ['pull', '--registry', 'https://example.com/', '--registry', 'https://example.com/'])).code, 2);
});

test('the optional npm facade pulls verifies and registers through the native network implementation', async (t) => {
  const cwd = await fixture(t), bytes = archive(files), requests = [];
  const publication = { identity: 'acme/store', version: '1.0.0', engine: '1.0', hash: createHash('sha256').update(bytes).digest('hex'), archive: { name: 'store.dsnpkg', type: 'application/octet-stream', data: bytes.toString('base64') } };
  const server = createServer(async (request, response) => {
    const chunks = []; for await (const chunk of request) chunks.push(chunk);
    const body = Buffer.concat(chunks).toString(); requests.push({ path: request.url, method: request.method, auth: request.headers.authorization, body });
    response.setHeader('Content-Type', 'application/json');
    response.end(JSON.stringify(request.method === 'POST' ? { identity: 'acme/store', engine: '1.0.0', bindingsHash: createHash('sha256').update(JSON.parse(body).bindings).digest('hex') } : publication));
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise((resolve) => server.close(resolve)));
  const registry = `http://127.0.0.1:${server.address().port}/`;
  const pulled = await command(cwd, ['pull', 'acme/store', '--registry', registry]);
  assert.equal(pulled.code, 0, pulled.stderr);
  assert.equal(await readFile(join(cwd, 'desen.package/pages/home.dsn'), 'utf8'), files['pages/home.dsn']);
  assert.equal(requests[0].path, '/v1/packages/acme/store');
  const bindings = JSON.stringify({ desen: 1, package: 'acme/store', api: 'https://api.example/', data: {}, actions: {} });
  await writeFile(join(cwd, 'bindings.json'), bindings);
  const registered = await command(cwd, ['register', '--registry', registry], { DESEN_REGISTRY_TOKEN: 'native-test-registration-token' });
  assert.equal(registered.code, 0, registered.stderr);
  assert.equal(requests[1].path, '/v1/builds'); assert.equal(requests[1].auth, 'Bearer native-test-registration-token');
  assert.equal(JSON.parse(requests[1].body).bindings, bindings);
  assert.equal(await readFile(join(cwd, 'bindings.json'), 'utf8'), bindings);
});
