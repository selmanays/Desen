#!/usr/bin/env node
// Use the already installed public npm package, never the repository's engine.
// Publish through Desen App first. --publish-fixture is an automation route
// for this local trial only; it calls the same general publication endpoint.
import { cp, mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';

const repo = fileURLToPath(new URL('../../', import.meta.url));
const identity = 'desen/npm-release-trial';
const registry = 'http://127.0.0.1:8000/';
const npmRoot = join(repo, 'target/npm-beta-consumer/node_modules/desen');
const consumer = join(repo, 'target/release-card-consumer');
const project = join(consumer, 'desen/npm-release-trial.desen');
const bindingsPath = join(consumer, 'desen/bindings.json');
const web = join(repo, 'target/app-web/npm-trial');
const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');
const commands = [];
let token = '';

function cli(...args) {
  const env = { ...process.env, DESEN_REGISTRY: registry };
  delete env.DESEN_CLI_WASM;
  delete env.DESEN_REGISTRY_TOKEN;
  if (args[0] === 'register') env.DESEN_REGISTRY_TOKEN = token;
  const result = spawnSync(process.execPath, [join(npmRoot, 'bin/desen.mjs'), ...args], {
    cwd: consumer, env, encoding: 'utf8', timeout: 60000,
  });
  const output = `${result.stdout ?? ''}${result.stderr ?? ''}`;
  const safeOutput = token ? output.replaceAll(token, '[redacted]') : output;
  if (result.status !== 0) throw new Error(`desen ${args[0]} failed: ${safeOutput.trim() || result.error?.message || 'no output'}`);
  commands.push({ arguments: args, exit: result.status });
  return result.stdout.trim();
}

async function request(path, options = {}) {
  const response = await fetch(new URL(path, registry), {
    signal: AbortSignal.timeout(30000), redirect: 'error', ...options,
  });
  const body = await response.text();
  if (!response.ok) throw new Error(`Registry ${path}: HTTP ${response.status}. Publish the trial from Desen App first.`);
  return JSON.parse(body);
}

async function sourceFiles(directory, prefix = '') {
  const files = {};
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    if (entry.name.startsWith('.')) continue;
    const path = prefix + entry.name;
    if (entry.isDirectory()) Object.assign(files, await sourceFiles(join(directory, entry.name), `${path}/`));
    else if (entry.isFile()) files[path] = { name: entry.name, type: 'application/octet-stream', data: (await readFile(join(directory, entry.name))).toString('base64') };
    else throw new Error(`The trial source must contain ordinary files: ${path}`);
  }
  return files;
}

async function compareArchive(bytes) {
  if (!bytes.subarray(0, 8).equals(Buffer.from('DSNPKG1\n'))) throw new Error('Invalid published archive');
  let offset = 8;
  let count = 0;
  while (offset < bytes.length) {
    const end = bytes.indexOf(0, offset);
    if (end < offset || end + 9 > bytes.length) throw new Error('Truncated published archive');
    const path = new TextDecoder('utf-8', { fatal: true }).decode(bytes.subarray(offset, end));
    if (path.includes('\\') || path.includes(':') || path.split('/').some((part) => !part || part.startsWith('.'))) throw new Error('Unsafe published archive path');
    const length = bytes.readBigUInt64BE(end + 1);
    offset = end + 9;
    if (length > BigInt(bytes.length - offset)) throw new Error('Truncated published file');
    const size = Number(length);
    if (!(await readFile(join(project, path))).equals(bytes.subarray(offset, offset + size))) throw new Error(`Pulled source differs from published archive: ${path}`);
    offset += size;
    count++;
  }
  return count;
}

async function main() {
  const args = process.argv.slice(2);
  if (args.length && (args.length !== 1 || args[0] !== '--publish-fixture')) throw new Error('Usage: node trials/release-card/consumer.mjs [--publish-fixture]');
  const npmManifest = JSON.parse(await readFile(join(npmRoot, 'package.json'), 'utf8'));
  if (npmManifest.name !== 'desen' || npmManifest.version !== '1.0.0-beta.3') throw new Error('The installed public desen@1.0.0-beta.3 package is required');
  token = (await readFile(join(repo, 'target/registry-token'), 'utf8')).trim();
  if (token.length < 32 || /[\u0000-\u0020\u007f]/u.test(token)) throw new Error('A valid local registration token is required');
  if (args[0] === '--publish-fixture') {
    const files = await sourceFiles(join(repo, 'trials/release-card/design.desen'));
    await request('v1/publications', {
      method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
      body: JSON.stringify({ files }),
    });
  }
  await request(`v1/packages/${identity}`);
  await mkdir(consumer, { recursive: true });
  const fresh = await readFile(bindingsPath).then(() => false, (error) => {
    if (error.code !== 'ENOENT') throw error;
    return true;
  });
  const engine = cli('--version');
  if (fresh) {
    cli('pull', identity);
    const bindings = JSON.parse(await readFile(bindingsPath, 'utf8'));
    if (bindings.package !== identity || !Object.hasOwn(bindings.actions ?? {}, 'inspectRelease')) throw new Error('The pulled contract must declare inspectRelease');
    bindings.api = registry.slice(0, -1);
    bindings.actions.inspectRelease = { get: `/v1/packages/${identity}` };
    await writeFile(bindingsPath, `${JSON.stringify(bindings, null, 2)}\n`);
  }
  const originalBindings = await readFile(bindingsPath);
  if (originalBindings.toString('utf8').includes(token)) throw new Error('Registration credentials must remain outside the browser bindings');
  cli('check', '--package', project, '--bindings', bindingsPath);
  cli('register');
  cli('pull');
  if (!(await readFile(bindingsPath)).equals(originalBindings)) throw new Error('Pull changed the developer bindings');
  cli('check', '--package', project, '--bindings', bindingsPath);

  const manifest = await readFile(join(project, 'package.dsn'), 'utf8');
  const version = manifest.match(/^\s+version: "([0-9]+\.[0-9]+\.[0-9]+)"$/mu)?.[1];
  if (!version) throw new Error('The pulled package has no published version');
  const publication = await request(`v1/packages/${identity}?version=${encodeURIComponent(version)}`);
  const archive = Buffer.from(publication.archive?.data ?? '', 'base64');
  if (publication.identity !== identity || publication.version !== version || archive.toString('base64') !== publication.archive.data || sha256(archive) !== publication.hash) throw new Error('Published archive metadata or hash mismatch');
  const sourceCount = await compareArchive(archive);
  await mkdir(web, { recursive: true });
  await cp(join(npmRoot, 'web'), join(web, 'vendor/desen'), { recursive: true });
  await writeFile(join(web, 'design.dsnpkg'), archive);
  await writeFile(join(web, 'bindings.json'), originalBindings);
  const host = await readFile(join(repo, 'crates/desen-shell-web/web/index.html'), 'utf8');
  const importLine = "import { start } from './desen.js';";
  if (!host.includes(importLine) || !host.includes('start();')) throw new Error('The generic browser host has changed');
  await writeFile(join(web, 'index.html'), host
    .replace(importLine, "import { start } from './vendor/desen/desen.js';")
    .replace('start();', "start({ package: './design.dsnpkg', bindings: './bindings.json', wasm: './vendor/desen/desen_shell_web.wasm', fallback: false });"));
  const installedWasm = await readFile(join(npmRoot, 'web/desen_shell_web.wasm'));
  if (!(await readFile(join(web, 'vendor/desen/desen_shell_web.wasm'))).equals(installedWasm)) throw new Error('Staged runtime differs from the installed npm runtime');
  const evidence = {
    npm: npmManifest.version, engine, identity, version, requiredEngine: publication.engine,
    archiveHash: publication.hash, sourceCount, bindingsHash: sha256(originalBindings),
    bindingsPreserved: true, browserWasmHash: sha256(installedWasm), commands,
    url: 'http://127.0.0.1:8000/npm-trial/?fallback=0',
  };
  await writeFile(join(consumer, 'evidence.json'), `${JSON.stringify(evidence, null, 2)}\n`);
  console.log(`${identity}@${version}: public npm ${npmManifest.version}; ${engine}; ${sourceCount} source files verified`);
  console.log(`Evidence: target/release-card-consumer/evidence.json\nOpen: ${evidence.url}`);
}

try { await main(); }
catch (error) {
  const message = String(error.message);
  console.error(token ? message.replaceAll(token, '[redacted]') : message);
  process.exitCode = 1;
}
