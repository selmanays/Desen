import { readFile, readdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { rust } from './cli.mjs';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const manifest = JSON.parse(await readFile(join(root, 'package.json'), 'utf8'));
const engine = await rust({ operation: 'version' });
const release = manifest.version.match(/^(\d+\.\d+\.\d+)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/u);
const validPrerelease = !release?.[2] || release[2].split('.').every((part) => !/^\d+$/u.test(part) || part === '0' || !part.startsWith('0'));
if (engine.exit !== 0 || !validPrerelease || engine.version !== release?.[1]) throw new Error('npm base version must equal the bundled engine version');
for (const path of ['bin/desen.mjs', 'src/run.mjs', 'web/index.html', 'web/desen.js', 'web/engine.js', 'web/worker-engine.js', 'web/worker.js']) {
  await readFile(join(root, path));
}
const webBytes = await readFile(join(root, 'web/desen_shell_web.wasm'));
const web = await WebAssembly.compile(webBytes);
const exports = new Set(WebAssembly.Module.exports(web).map((entry) => entry.name));
for (const name of ['memory', 'desen_create', 'desen_load', 'desen_send', 'desen_tick']) {
  if (!exports.has(name)) throw new Error(`web engine lacks ${name}`);
}
if (manifest.dependencies && Object.keys(manifest.dependencies).length) throw new Error('Desen must have no product dependencies');
for (const name of await readdir(join(root, 'web'))) {
  if (!name.endsWith('.js') && !['index.html', 'desen_shell_web.wasm'].includes(name)) throw new Error(`unexpected web release file ${name}`);
}
console.log(`desen ${manifest.version} (engine ${engine.version}): CLI and web engine ready`);
