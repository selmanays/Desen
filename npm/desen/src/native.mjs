import { accessSync, constants, existsSync, lstatSync, readFileSync, readdirSync, realpathSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { execFileSync, spawn } from 'node:child_process';
import { delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const packageRoot = dirname(dirname(fileURLToPath(import.meta.url)));
const supported = new Set(['aarch64-apple-darwin', 'x86_64-apple-darwin']);
const webFile = /^web\/(?:[A-Za-z0-9_-]+\.js|index\.html|desen_shell_web\.wasm|THIRD-PARTY-NOTICES\.txt)$/u;

export function releaseVersion(version) {
  const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/u.exec(version);
  if (!match || match[4]?.split('.').some((part) => /^0\d+$/u.test(part))) throw new Error('npm version must be a canonical semantic version');
  return match.slice(1, 4).join('.');
}

export function nativeTarget(platform = process.platform, arch = process.arch) {
  if (platform === 'darwin' && ['arm64', 'x64'].includes(arch)) return `${arch === 'arm64' ? 'aarch64' : 'x86_64'}-apple-darwin`;
  return undefined;
}

function regular(path) {
  const metadata = lstatSync(path);
  if (!metadata.isFile() || metadata.isSymbolicLink()) throw new Error(`native bundle requires a regular file: ${path}`);
  return readFileSync(path);
}

export function validateBundle(directory, { version, target }) {
  for (const path of [directory, join(directory, 'bin'), join(directory, 'web')]) {
    const metadata = lstatSync(path);
    if (!metadata.isDirectory() || metadata.isSymbolicLink()) throw new Error('native bundle requires regular runtime directories');
  }
  const release = JSON.parse(regular(join(directory, 'release.json')));
  releaseVersion(version);
  const engine = release.engine;
  if (release.format !== 1 || release.version !== version || typeof engine !== 'string' || releaseVersion(engine) !== engine || release.target !== target || !supported.has(target)) throw new Error('native bundle release metadata differs');
  if (!release.files || typeof release.files !== 'object' || Array.isArray(release.files)) throw new Error('native bundle lacks file integrity metadata');
  const paths = Object.keys(release.files);
  for (const path of paths) {
    if (path !== 'bin/desen' && !webFile.test(path)) throw new Error('native bundle includes an unsafe file path');
    const bytes = regular(join(directory, path));
    if (createHash('sha256').update(bytes).digest('hex') !== release.files[path]) throw new Error(`native bundle checksum differs: ${path}`);
  }
  for (const path of ['bin/desen', 'web/index.html', 'web/desen.js', 'web/engine.js', 'web/worker-engine.js', 'web/worker.js', 'web/desen_shell_web.wasm']) {
    if (!paths.includes(path)) throw new Error(`native bundle lacks ${path}`);
  }
  for (const name of readdirSync(join(directory, 'web'))) if (!paths.includes(`web/${name}`)) throw new Error(`unverified native web file: ${name}`);
  if (readdirSync(join(directory, 'bin')).some((name) => name !== 'desen')) throw new Error('native bundle includes an unverified executable');
  const binary = join(directory, 'bin/desen');
  accessSync(binary, constants.X_OK);
  return { binary, engine };
}

function productVersion(binary, product, env, engine) {
  const actual = execFileSync(binary, ['--version'], { encoding: 'utf8', env: { ...env, DESEN_NPM_ADAPTER: '1' }, stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  if (actual !== `desen ${product}`) throw new Error('npm base version must equal the native product version');
  if (engine !== undefined) {
    const compatibility = execFileSync(binary, ['--engine-version'], { encoding: 'utf8', env: { ...env, DESEN_NPM_ADAPTER: '1' }, stdio: ['ignore', 'pipe', 'pipe'] }).trim();
    if (compatibility !== `desen-engine ${engine}`) throw new Error('native bundle engine compatibility metadata differs');
  }
}

export function resolveNative({ root = packageRoot, env = process.env, cwd = process.cwd(), platform = process.platform, arch = process.arch } = {}) {
  if (env.DESEN_NPM_ADAPTER === '1') throw new Error('native CLI resolution reached another npm adapter; install the standalone CLI or set DESEN_BINARY');
  const manifest = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
  const product = releaseVersion(manifest.version);
  if (env.DESEN_BINARY) {
    const binary = resolve(cwd, env.DESEN_BINARY);
    accessSync(binary, constants.X_OK);
    productVersion(binary, product, env);
    return binary;
  }
  const target = nativeTarget(platform, arch);
  const directory = target && join(root, 'dist/native', target);
  if (directory && existsSync(directory)) {
    const { binary, engine } = validateBundle(directory, { version: manifest.version, target });
    productVersion(binary, product, env, engine);
    return binary;
  }
  const launcher = realpathSync(join(root, 'bin/desen.mjs'));
  for (const path of (env.PATH ?? '').split(delimiter)) {
    const binary = resolve(cwd, path || '.', 'desen');
    try { accessSync(binary, constants.X_OK); if (realpathSync(binary) === launcher) continue; }
    catch { continue; }
    productVersion(binary, product, env);
    return binary;
  }
  throw new Error('native Desen CLI is unavailable for this platform; install a verified standalone release or set DESEN_BINARY');
}

export async function runNative(args, options = {}) {
  const env = options.env ?? process.env;
  const binary = resolveNative(options);
  return new Promise((accept, reject) => {
    const child = spawn(binary, args, { cwd: options.cwd, env: { ...env, DESEN_NPM_ADAPTER: '1' }, stdio: 'inherit' });
    const forward = (signal) => { if (!child.killed) child.kill(signal); };
    const interrupt = () => forward('SIGINT'), terminate = () => forward('SIGTERM');
    process.on('SIGINT', interrupt); process.on('SIGTERM', terminate);
    const cleanup = () => { process.off('SIGINT', interrupt); process.off('SIGTERM', terminate); };
    child.on('error', (error) => { cleanup(); reject(error); });
    child.on('exit', (code, signal) => { cleanup(); if (signal) process.kill(process.pid, signal); else accept(code ?? 1); });
  });
}
