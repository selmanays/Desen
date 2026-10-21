import assert from 'node:assert/strict';
import { cp, mkdtemp, mkdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import test from 'node:test';

const root = dirname(dirname(fileURLToPath(import.meta.url)));

test('npm prepack rejects stable and stable prerelease products before reading build outputs', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'desen-version-policy-'));
  try {
    await mkdir(join(directory, 'src'));
    const source = process.env.DESEN_NPM_GUARD_SOURCE ?? join(root, 'src');
    for (const name of ['package.mjs', 'native.mjs']) await cp(join(source, name), join(directory, 'src', name));
    for (const version of ['1.0.0', '1.0.0-beta.1', '2.0.0-dev.1']) {
      await writeFile(join(directory, 'package.json'), JSON.stringify({ type: 'module', version }));
      const result = spawnSync(process.execPath, [join(directory, 'src/package.mjs')], { encoding: 'utf8' });
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, /development releases must use version 0/u);
    }
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});
