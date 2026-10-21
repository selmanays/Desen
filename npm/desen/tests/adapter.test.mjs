import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, realpath, rm, symlink, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { nativeTarget, releaseVersion, resolveNative, validateBundle } from '../src/native.mjs';

const version = '0.1.0-dev.8', target = 'aarch64-apple-darwin';
const launcher = new URL('../bin/desen.mjs', import.meta.url);
const sourceRoot = new URL('../', import.meta.url);

async function fixture(t) {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'desen-adapter-')));
  t.after(() => rm(root, { recursive: true, force: true }));
  await mkdir(join(root, 'bin'));
  await writeFile(join(root, 'bin/desen.mjs'), await readFile(launcher));
  await writeFile(join(root, 'package.json'), JSON.stringify({ version }));
  const directory = join(root, 'dist/native', target);
  await mkdir(join(directory, 'bin'), { recursive: true });
  await mkdir(join(directory, 'web'));
  const files = {
    'bin/desen': '#!/bin/sh\nif [ "$1" = --version ]; then echo "desen 0.1.0"; exit 0; fi\nif [ "$1" = --engine-version ]; then echo "desen-engine 1.0.0"; exit 0; fi\nprintf "%s\\n" "$@"\nexit "${TEST_EXIT:-0}"\n',
    'web/index.html': '<!doctype html>',
    'web/desen.js': 'export const shell = true;',
    'web/engine.js': 'export const engine = true;',
    'web/worker-engine.js': '', 'web/worker.js': '',
    'web/desen_shell_web.wasm': Buffer.from([0, 97, 115, 109, 1, 0, 0, 0]),
  };
  const metadata = { format: 1, version, engine: '1.0.0', target, files: {} };
  for (const [path, bytes] of Object.entries(files)) {
    await writeFile(join(directory, path), bytes, { mode: path === 'bin/desen' ? 0o755 : 0o644 });
    metadata.files[path] = createHash('sha256').update(bytes).digest('hex');
  }
  await writeFile(join(directory, 'release.json'), JSON.stringify(metadata));
  return { root, directory, metadata, files };
}

test('npm resolves the matching verified native release and forwards all CLI arguments and exit codes', async (t) => {
  const f = await fixture(t);
  assert.equal(resolveNative({ root: f.root, env: {}, platform: 'darwin', arch: 'arm64' }), join(f.directory, 'bin/desen'));
  await mkdir(join(f.root, 'src'));
  await writeFile(join(f.root, 'src/native.mjs'), await readFile(new URL('../src/native.mjs', import.meta.url)));
  const result = spawnSync(process.execPath, [join(f.root, 'bin/desen.mjs'), 'pull', 'owner/name', '--package', 'folder with spaces/desen.package'], {
    env: { ...process.env, DESEN_BINARY: join(f.directory, 'bin/desen'), TEST_EXIT: '7' }, encoding: 'utf8',
  });
  assert.equal(result.status, 7, result.stderr);
  assert.equal(result.stdout, 'pull\nowner/name\n--package\nfolder with spaces/desen.package\n');
});

test('the adapter preserves explicit installed native selection and skips its own PATH launch link', async (t) => {
  const f = await fixture(t);
  const installed = join(f.root, 'installed');
  await mkdir(installed);
  const binary = join(installed, 'desen');
  await writeFile(binary, f.files['bin/desen'], { mode: 0o755 });
  assert.equal(resolveNative({ root: f.root, env: { DESEN_BINARY: binary }, platform: 'linux', arch: 'x64' }), binary);
  await symlink(join(f.root, 'bin/desen.mjs'), join(f.root, 'bin/desen'));
  assert.equal(resolveNative({ root: f.root, env: { PATH: `${join(f.root, 'bin')}:${installed}` }, platform: 'linux', arch: 'x64' }), binary);
  assert.throws(() => resolveNative({ root: f.root, env: { PATH: join(f.root, 'bin') }, platform: 'linux', arch: 'x64' }), /standalone release/u);
  assert.throws(() => resolveNative({ root: f.root, env: { DESEN_NPM_ADAPTER: '1', DESEN_BINARY: binary } }), /another npm adapter/u);
});

test('native bundle hash version target and symlink failures cannot fall back to another executable', async (t) => {
  const f = await fixture(t), options = { root: f.root, env: {}, platform: 'darwin', arch: 'arm64' };
  await writeFile(join(f.directory, 'web/desen.js'), 'modified runtime');
  assert.throws(() => resolveNative(options), /checksum differs/u);
  await writeFile(join(f.directory, 'web/desen.js'), f.files['web/desen.js']);
  for (const change of [{ version: '0.1.0-dev.9' }, { target: 'x86_64-apple-darwin' }, { engine: '1.0.1' }]) {
    await writeFile(join(f.directory, 'release.json'), JSON.stringify({ ...f.metadata, ...change }));
    assert.throws(() => resolveNative(options), /metadata differs/u);
  }
  await writeFile(join(f.directory, 'release.json'), JSON.stringify(f.metadata));
  await rm(join(f.directory, 'web/desen.js'));
  await writeFile(join(f.root, 'elsewhere.js'), f.files['web/desen.js']);
  await symlink(join(f.root, 'elsewhere.js'), join(f.directory, 'web/desen.js'));
  assert.throws(() => validateBundle(f.directory, { version, target }), /regular file/u);
});

test('native resolver checks the selected external product and rejects malformed release versions', async (t) => {
  const f = await fixture(t);
  const binary = join(f.root, 'external');
  await writeFile(binary, '#!/bin/sh\necho "desen 2.0.0"\n', { mode: 0o755 });
  assert.throws(() => resolveNative({ root: f.root, env: { DESEN_BINARY: binary } }), /native product version/u);
  for (const release of ['1.0.0', '1.0.0-beta.8', '1.0.0-preview.0']) assert.equal(releaseVersion(release), '1.0.0');
  for (const release of ['01.0.0', '1.0.0-beta.03', '1.0.0-']) assert.throws(() => releaseVersion(release), /canonical semantic/u);
  assert.equal(nativeTarget('linux', 'x64'), undefined);
  assert.equal(nativeTarget('darwin', 'x64'), 'x86_64-apple-darwin');
});

test('prepack validates the native CLI and browser SDK together and rejects mixed runtime bytes', async (t) => {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'desen-adapter-prepack-')));
  t.after(() => rm(root, { recursive: true, force: true }));
  await mkdir(join(root, 'src'));
  const manifest = JSON.parse(await readFile(new URL('package.json', sourceRoot), 'utf8'));
  await writeFile(join(root, 'package.json'), JSON.stringify(manifest));
  for (const path of ['src/package.mjs', 'src/native.mjs']) await writeFile(join(root, path), await readFile(new URL(path, sourceRoot)));
  for (const path of ['bin', 'dist']) await symlink(new URL(path, sourceRoot), join(root, path));
  await mkdir(join(root, 'web'));
  const { readdir } = await import('node:fs/promises');
  for (const name of await readdir(new URL('web', sourceRoot))) await writeFile(join(root, 'web', name), await readFile(new URL(`web/${name}`, sourceRoot)));
  const valid = spawnSync(process.execPath, ['src/package.mjs'], { cwd: root, encoding: 'utf8' });
  assert.equal(valid.status, 0, valid.stderr);
  assert.match(valid.stdout, /native CLI adapter and web engine ready/u);
  await writeFile(join(root, 'web/desen.js'), 'mismatched SDK');
  const invalid = spawnSync(process.execPath, ['src/package.mjs'], { cwd: root, encoding: 'utf8' });
  assert.equal(invalid.status, 1);
  assert.match(invalid.stderr, /SDK and native runtime differ/u);
});
