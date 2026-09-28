// The last-good archive fallback of web/desen.js (spec 09 §7.3), the
// development option that turns it off (`?fallback=0`) and the app's
// bindings that go with a load (`?bindings=`), the query string's own-origin
// rule, with a fake engine, panel and Cache Storage, and a fake module for the
// load's two ways in.
// Run: node crates/desen-shell-web/web/tests/fallback.test.mjs

import { deepStrictEqual, strictEqual, throws } from 'node:assert/strict';

import { decodeMessage, encodeOutput } from '../wire.js';

// desen.js reads Cache Storage through the page's globals.
globalThis.window = globalThis;

const { Engine, bindingsAddress, fallbackEnabled, loadPackage, queryAddress } = await import('../desen.js');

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
    bindings: [],
    diagnostics: [],
    notes: [],
    engine: {
      load(t, archive, bindings) {
        strictEqual(typeof t, 'number');
        shell.loads.push(Array.from(archive));
        shell.bindings.push(bindings);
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

const BINDINGS = new TextEncoder().encode('{"desen":1}');

await test('without bindings every load has none', async () => {
  installCaches(OLD);
  const shell = fakeShell();
  strictEqual(await loadPackage(shell, BAD), true);
  deepStrictEqual(shell.bindings, [null, null]);
});

await test('the app bindings go with the load and with the last good archive', async () => {
  installCaches(OLD);
  const shell = fakeShell();
  strictEqual(await loadPackage(shell, GOOD, { bindings: BINDINGS }), true);
  deepStrictEqual(shell.bindings, [BINDINGS]);
  installCaches(OLD);
  const again = fakeShell();
  strictEqual(await loadPackage(again, BAD, { bindings: BINDINGS }), true);
  deepStrictEqual(again.loads, [[9], [7, 7]]);
  deepStrictEqual(again.bindings, [BINDINGS, BINDINGS]);
});

const PAGE = 'http://127.0.0.1:8001/?fallback=0';
const query = (search) => new URLSearchParams(search);

await test('?bindings= names the bindings; an explicit option wins; empty is none', () => {
  strictEqual(bindingsAddress({}, query(''), PAGE), null);
  strictEqual(bindingsAddress({}, query('?package=app.dsnpkg'), PAGE), null);
  strictEqual(bindingsAddress({}, query('?bindings='), PAGE), null);
  strictEqual(bindingsAddress({}, query('?fallback=0&bindings=bindings.json'), PAGE), 'bindings.json');
  strictEqual(bindingsAddress({}, query('?bindings=%2Fapi%2Fb.json'), PAGE), '/api/b.json');
  strictEqual(bindingsAddress({ bindings: 'alt.json' }, query('?bindings=bindings.json'), PAGE), 'alt.json');
});

await test("the query string may only name the page's own origin", () => {
  // Anyone can write the query string by sending a link: an address elsewhere
  // could hand the app another backend, design or engine.
  strictEqual(queryAddress(query('?bindings=http%3A%2F%2F127.0.0.1%3A8001%2Fb.json'), 'bindings', PAGE), 'http://127.0.0.1:8001/b.json');
  strictEqual(queryAddress(query('?package=nested%2Fapp.dsnpkg'), 'package', PAGE), 'nested/app.dsnpkg');
  for (const [name, value] of [
    ['bindings', 'https://attacker.example/b.json'],
    ['bindings', '//attacker.example/b.json'],
    ['bindings', 'http://127.0.0.1:8787/b.json'],
    ['bindings', 'data:application/json,{}'],
    ['package', 'https://attacker.example/app.dsnpkg'],
    ['wasm', 'https://attacker.example/engine.wasm'],
  ]) {
    const params = new URLSearchParams();
    params.set(name, value);
    throws(() => queryAddress(params, name, PAGE), new RegExp(`\\?${name}= may only name this page's origin`));
  }
  // The page's own code chooses freely.
  strictEqual(bindingsAddress({ bindings: 'https://cdn.example/b.json' }, query(''), PAGE), 'https://cdn.example/b.json');
});

/** A module that records the ABI calls a load makes and answers load-ok. */
function fakeModule() {
  const memory = new WebAssembly.Memory({ initial: 1 });
  const calls = [];
  let top = 16;
  const OUTPUT = 32 * 1024;
  const bytes = (ptr, len) => new Uint8Array(memory.buffer, ptr, len).slice();
  const answer = () => {
    const out = encodeOutput({ type: 'load', hash: new Uint8Array(32), ok: true, reason: null, diagnostics: [] });
    new Uint8Array(memory.buffer, OUTPUT, out.length).set(out);
    return out.length;
  };
  const exports = {
    memory,
    desen_create: () => 1,
    desen_alloc: (len) => {
      const ptr = top;
      top += len;
      return ptr;
    },
    desen_output_ptr: () => OUTPUT,
    desen_load: (handle, t, ptr, len) => {
      calls.push(['load', t, Array.from(bytes(ptr, len))]);
      return answer();
    },
    desen_send: (handle, ptr, len) => {
      calls.push(['send', decodeMessage(bytes(ptr, len))]);
      return answer();
    },
  };
  return { calls, engine: new Engine({ exports }) };
}

await test('a load without bindings takes desen_load, as before bindings existed', () => {
  const { calls, engine } = fakeModule();
  strictEqual(engine.load(5, GOOD).ok, true);
  strictEqual(engine.load(6, GOOD, null).ok, true);
  deepStrictEqual(calls, [['load', 5, [1, 2, 3]], ['load', 6, [1, 2, 3]]]);
});

await test('a load with bindings is the wire load message through desen_send', () => {
  const { calls, engine } = fakeModule();
  const out = engine.load(5, GOOD, BINDINGS);
  strictEqual(out.type, 'load');
  strictEqual(out.ok, true);
  deepStrictEqual(calls, [['send', { t: 5, type: 'load', archive: GOOD, hash: null, bindings: BINDINGS }]]);
});

console.log(`fallback: ${passed} passed`);
