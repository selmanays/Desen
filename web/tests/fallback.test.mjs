// The last-good archive fallback of web/desen.js (spec 09 §7.3) and the
// development option that turns it off (`?fallback=0`), with a fake engine,
// panel and Cache Storage.
// Run: node web/tests/fallback.test.mjs

import { deepStrictEqual, strictEqual } from 'node:assert/strict';

// desen.js reads Cache Storage through the page's globals.
globalThis.window = globalThis;

const { fallbackEnabled, loadPackage } = await import('../desen.js');

const GOOD = Uint8Array.of(1, 2, 3);
const OLD = Uint8Array.of(7, 7);
const BAD = Uint8Array.of(9);
const FAILURE = { code: 'D6001', severity: 'error', message: 'broken', subject: null };

/** Cache Storage holding one cache, optionally with a last-good archive. */
function installCaches(lastGood) {
  const entries = new Map();
  if (lastGood) entries.set('last-good', lastGood);
  const cache = {
    entries,
    async put(key, response) {
      entries.set(key, new Uint8Array(await response.arrayBuffer()));
    },
    async match(key) {
      return entries.has(key) ? new Response(entries.get(key)) : undefined;
    },
  };
  globalThis.caches = { open: async (name) => (name === 'desen-archives' ? cache : null) };
  return cache;
}

/** A shell whose engine loads any archive but BAD, recording what happens. */
function fakeShell() {
  const shell = {
    loads: [],
    diagnostics: [],
    notes: [],
    engine: {
      load(t, archive) {
        strictEqual(typeof t, 'number');
        shell.loads.push(Array.from(archive));
        const ok = archive !== BAD;
        return { type: 'load', ok, reason: ok ? null : 'check', diagnostics: ok ? [] : [FAILURE] };
      },
    },
    panel: {
      add: (source, list) => shell.diagnostics.push(...list.map((d) => [source, d.code])),
      note: (message) => shell.notes.push(message),
    },
  };
  return shell;
}

let passed = 0;
async function test(name, body) {
  try {
    await body();
    passed++;
  } catch (error) {
    console.error(`FAIL ${name}`);
    throw error;
  }
}

await test('a loaded archive becomes the last good one', async () => {
  const cache = installCaches(OLD);
  const shell = fakeShell();
  strictEqual(await loadPackage(shell, GOOD), true);
  deepStrictEqual(shell.loads, [[1, 2, 3]]);
  deepStrictEqual(cache.entries.get('last-good'), GOOD);
  deepStrictEqual(shell.notes, []);
});

await test('by default a failed load runs the last good archive', async () => {
  const cache = installCaches(OLD);
  const shell = fakeShell();
  strictEqual(await loadPackage(shell, BAD), true);
  deepStrictEqual(shell.loads, [[9], [7, 7]]);
  deepStrictEqual(shell.diagnostics, [['load', 'D6001']]);
  deepStrictEqual(shell.notes, ['package failed to load (check)', 'running the last archive that loaded on this device']);
  deepStrictEqual(cache.entries.get('last-good'), OLD);
});

await test('by default a missing archive runs the last good one', async () => {
  installCaches(OLD);
  const shell = fakeShell();
  strictEqual(await loadPackage(shell, null), true);
  deepStrictEqual(shell.loads, [[7, 7]]);
});

await test('with nothing cached a failed load fails', async () => {
  installCaches(null);
  const shell = fakeShell();
  strictEqual(await loadPackage(shell, BAD), false);
  deepStrictEqual(shell.loads, [[9]]);
});

await test('with the fallback off a failed load shows its diagnostics and stops', async () => {
  const cache = installCaches(OLD);
  const shell = fakeShell();
  strictEqual(await loadPackage(shell, BAD, { fallback: false }), false);
  deepStrictEqual(shell.loads, [[9]], 'the cached archive is never loaded');
  deepStrictEqual(shell.diagnostics, [['load', 'D6001']]);
  strictEqual(shell.notes.length, 2);
  strictEqual(shell.notes[0], 'package failed to load (check)');
  strictEqual(shell.notes.some((n) => n.startsWith('running the last archive')), false);
  deepStrictEqual(cache.entries.get('last-good'), OLD);
});

await test('with the fallback off a missing archive stops', async () => {
  installCaches(OLD);
  const shell = fakeShell();
  strictEqual(await loadPackage(shell, null, { fallback: false }), false);
  deepStrictEqual(shell.loads, []);
});

await test('with the fallback off a loaded archive still becomes the last good one', async () => {
  const cache = installCaches(OLD);
  const shell = fakeShell();
  strictEqual(await loadPackage(shell, GOOD, { fallback: false }), true);
  deepStrictEqual(cache.entries.get('last-good'), GOOD);
});

await test('?fallback=0 turns the fallback off; an explicit option wins', () => {
  const query = (search) => new URLSearchParams(search);
  strictEqual(fallbackEnabled({}, query('')), true);
  strictEqual(fallbackEnabled({}, query('?package=app.dsnpkg')), true);
  strictEqual(fallbackEnabled({}, query('?fallback=0')), false);
  strictEqual(fallbackEnabled({}, query('?package=a.dsnpkg&fallback=0')), false);
  strictEqual(fallbackEnabled({}, query('?fallback=1')), true);
  strictEqual(fallbackEnabled({ fallback: false }, query('')), false);
  strictEqual(fallbackEnabled({ fallback: true }, query('?fallback=0')), true);
});

console.log(`fallback: ${passed} passed`);
