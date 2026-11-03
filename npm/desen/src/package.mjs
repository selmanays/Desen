import { readFile, readdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { nativeTarget, releaseVersion, validateBundle } from './native.mjs';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const manifest = JSON.parse(await readFile(join(root, 'package.json'), 'utf8'));
const product = releaseVersion(manifest.version);
if (!manifest.version.startsWith('0.')) throw new Error('Desen development releases must use version 0.x.y until the founder explicitly authorizes a stable release');
for (const path of ['bin/desen.mjs', 'src/native.mjs', 'web/index.html', 'web/desen.js', 'web/engine.js', 'web/worker-engine.js', 'web/worker.js']) await readFile(join(root, path));
const targets = await readdir(join(root, 'dist/native'));
if (!targets.length) throw new Error('npm adapter must include a verified native release');
for (const target of targets) {
  const directory = join(root, 'dist/native', target);
  const { binary, engine } = validateBundle(directory, { version: manifest.version, target });
  if (target === nativeTarget()) {
    const actual = execFileSync(binary, ['--version'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
    if (actual !== `desen ${product}`) throw new Error('npm base version must equal the native product version');
    const compatibility = execFileSync(binary, ['--engine-version'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
    if (compatibility !== `desen-engine ${engine}`) throw new Error('native engine compatibility differs from release metadata');
  }
  for (const name of await readdir(join(root, 'web'))) {
    const sdk = await readFile(join(root, 'web', name));
    const runtime = await readFile(join(directory, 'web', name));
    if (!sdk.equals(runtime)) throw new Error(`npm SDK and native runtime differ: ${name}`);
  }
}
const webBytes = await readFile(join(root, 'web/desen_shell_web.wasm'));
const web = await WebAssembly.compile(webBytes);
const exports = new Set(WebAssembly.Module.exports(web).map((entry) => entry.name));
for (const name of ['memory', 'desen_create', 'desen_load', 'desen_send', 'desen_tick']) {
  if (!exports.has(name)) throw new Error(`web engine lacks ${name}`);
}
for (const field of ['dependencies', 'optionalDependencies']) if (manifest[field] && Object.keys(manifest[field]).length) throw new Error('Desen must have no product dependencies');
for (const name of await readdir(join(root, 'web'))) {
  if (!/^[A-Za-z0-9_-]+\.js$/u.test(name) && !['index.html', 'desen_shell_web.wasm', 'THIRD-PARTY-NOTICES.txt'].includes(name)) throw new Error(`unexpected web release file ${name}`);
}
console.log(`desen ${manifest.version}: native CLI adapter and web engine ready`);
