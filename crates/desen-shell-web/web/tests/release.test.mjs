// The web shell's release check and the archives it keeps (spec 09 §7.3,
// §7.4; web/release.js): the module's real decisions, a fake registry
// behind `fetch`, a fake engine for the loads, a fake Cache Storage and
// Node's Web Locks. A release is fetched, checked and kept for the next
// open, which runs it with the registry's hash; offline, a refused answer
// or a bad archive keep what the page had; another build never runs this
// build's release; two apps on one page, or one address that served one
// app and then another, never run each other's archives;
// two pages of one app never interleave a keep with a prune.
// Run (after the module's wasm build): node crates/desen-shell-web/web/tests/release.test.mjs

import { deepStrictEqual, ok, strictEqual } from 'node:assert/strict';
import { createHash } from 'node:crypto';

import { PAGE, SOURCE, archiveOf, archives, count, current, decisions, installCaches, lastGood, test } from './kept.mjs';

const { Kept, checkRelease, loadArchives } = await import('../release.js');
const module = await decisions();

const REGISTRY = 'https://registry.example/';
const BINDINGS = new TextEncoder().encode('{"desen":1,"package":"acme/notes","api":"https://api.example","actions":{}}');
const OTHER_BINDINGS = new TextEncoder().encode('{"desen":1,"package":"acme/notes","api":"https://api.example","actions":{}}\n');
const PAGE_ARCHIVE = archive('1.0.0');

const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
const pause = () => new Promise((resolve) => setTimeout(resolve, 50));

function archive(version, name = 'acme/notes') {
  return archiveOf({
    'package.dsn': `desen 1\n\npackage ${name}\n  version: "${version}"\n  engine: "1.0"\n  entry: home\n`,
    'pages/home.dsn': 'page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n',
  });
}

/** A registry with one release for BINDINGS; `served` is what it hands out. */
function installRegistry(version, bytes, { served = bytes } = {}) {
  const registry = { asked: [], down: false };
  globalThis.fetch = async (url, init) => {
    registry.asked.push(`${init.method} ${url}`);
    if (registry.down) throw new TypeError('Failed to fetch');
    if (url === `${REGISTRY}v1/releases`) {
      const body = JSON.parse(init.body);
      strictEqual(body.archive, false);
      if (body.bindingsHash !== sha(BINDINGS)) return new Response('{}', { status: 404 });
      const metadata = { identity: 'acme/notes', version, engine: '1.0', hash: sha(bytes) };
      return new Response(JSON.stringify(metadata), { status: 200 });
    }
    if (url === `${REGISTRY}v1/packages/acme/notes/archive?version=${version}`) return new Response(served);
    return new Response('{}', { status: 404 });
  };
  return registry;
}

function versionOf(bytes) {
  const source = new TextDecoder().decode(bytes);
  return `${/package (\S+)/.exec(source)?.[1]} ${/version: "([^"]+)"/.exec(source)?.[1]}`;
}

/** A shell whose engine loads every archive but `refused`, and records each load and its hash. */
function fakeShell(refused = null) {
  const shell = {
    loads: [],
    notes: [],
    engine: {
      load(t, bytes, bindings, hash) {
        shell.loads.push({ archive: versionOf(bytes), hash: hash && Buffer.from(hash).toString('hex') });
        if (hash) strictEqual(Buffer.from(hash).toString('hex'), sha(bytes), 'the core would refuse it');
        const ok = bytes !== refused;
        return { type: 'load', ok, reason: ok ? null : 'check', diagnostics: [] };
      },
      update: (request, bytes) => module.update(request, bytes),
    },
    panel: { add: () => {}, note: (message) => shell.notes.push(message) },
  };
  return shell;
}

async function check({ bindings = BINDINGS, running = null } = {}) {
  const lines = [];
  const kept = await Kept.open(SOURCE);
  await checkRelease(module, kept, { registry: REGISTRY, bindings, running }, (line) => lines.push(line));
  return lines;
}

const open = (shell, options = {}) =>
  loadArchives(shell, PAGE_ARCHIVE, { source: SOURCE, registry: REGISTRY, bindings: BINDINGS, report: () => {}, ...options });

await test('a release is fetched, checked and kept, and the next open runs it with its hash', async () => {
  const cache = installCaches().app();
  const release = archive('1.2.0');
  const registry = installRegistry('1.2.0', release);
  const first = fakeShell();
  const running = await open(first);
  deepStrictEqual(first.loads, [{ archive: 'acme/notes 1.0.0', hash: null }], 'the page archive runs at the first open');
  strictEqual(running.checks, true);
  deepStrictEqual(await check({ running }), ['release check: release 1.2.0 runs from the next open']);
  deepStrictEqual(registry.asked, [`POST ${REGISTRY}v1/releases`, `GET ${REGISTRY}v1/packages/acme/notes/archive?version=1.2.0`]);
  strictEqual(current(cache).version, '1.2.0');
  strictEqual(current(cache).hash, sha(release));
  deepStrictEqual(lastGood(cache), PAGE_ARCHIVE);

  const second = fakeShell();
  const again = await open(second);
  deepStrictEqual(second.loads, [{ archive: 'acme/notes 1.2.0', hash: sha(release) }]);
  strictEqual(again.release.version, '1.2.0');
  deepStrictEqual(lastGood(cache), release, 'the release that loaded is the last good one');
  deepStrictEqual(archives(cache), [sha(release)], 'the archive no record names goes');
  registry.asked.length = 0;
  deepStrictEqual(await check({ running: again }), ['release check: release 1.2.0 is current']);
  deepStrictEqual(registry.asked, [`POST ${REGISTRY}v1/releases`], 'nothing is fetched again');
});

await test('offline, a refused answer or a bad archive keep what the page had', async () => {
  const cache = installCaches().app();
  const old = archive('1.1.0');
  installRegistry('1.1.0', old);
  await check();
  const kept = new Map(cache.entries);

  const registry = installRegistry('1.2.0', archive('1.2.0'));
  registry.down = true;
  const [offline] = await check();
  ok(offline.includes('the registry did not answer (Failed to fetch); the app keeps what it has'), offline);
  const tampered = archive('1.2.0');
  tampered[tampered.length - 2] ^= 1;
  installRegistry('1.2.0', archive('1.2.0'), { served: tampered });
  const [refused] = await check();
  ok(refused.startsWith('release check: release 1.2.0 is refused'), refused);
  installRegistry('1.2.0', archive('1.2.0'), { served: new Uint8Array(0) });
  ok((await check())[0].startsWith('release check: release 1.2.0 is refused'));
  globalThis.fetch = async (url) => new Response(url.endsWith('releases') ? '{"identity":"acme/notes"}' : '', { status: 200 });
  ok((await check())[0].startsWith('release check: the release lookup failed'));
  globalThis.fetch = async () => new Response('{}', { status: 404 });
  deepStrictEqual(await check(), ['release check: no release for this build']);
  globalThis.fetch = async () => new Response(new Uint8Array(16 * 1024 * 1024 + 1));
  ok((await check())[0].includes("the registry's answer exceeds 16 MiB"));

  deepStrictEqual(cache.entries, kept, 'the working release stays and nothing else is kept');
  const shell = fakeShell();
  await open(shell);
  deepStrictEqual(shell.loads, [{ archive: 'acme/notes 1.1.0', hash: sha(old) }]);
});

await test('a keep cut short leaves the working release, and the release is fetched again', async () => {
  const cache = installCaches().app();
  const [old, next] = [archive('1.1.0'), archive('1.2.0')];
  installRegistry('1.1.0', old);
  await check();
  // The archive was written, the record not: the record names 1.1.0.
  cache.set(`archives/${sha(next)}`, next);
  const registry = installRegistry('1.2.0', next);
  deepStrictEqual(await check(), ['release check: release 1.2.0 runs from the next open']);
  strictEqual(registry.asked.length, 2, 'a file alone is no kept release');
  strictEqual(current(cache).version, '1.2.0');
  deepStrictEqual(archives(cache), [sha(next)]);
});

await test('another build runs its page archive, and its check finds no release', async () => {
  installCaches();
  installRegistry('1.2.0', archive('1.2.0'));
  await check();
  const shell = fakeShell();
  await open(shell, { bindings: OTHER_BINDINGS });
  deepStrictEqual(shell.loads, [{ archive: 'acme/notes 1.0.0', hash: null }], "this build's release is not run");
  deepStrictEqual(await check({ bindings: OTHER_BINDINGS }), ['release check: no release for this build']);
  // Without a registry the page asks nothing and runs no fetched release.
  const plain = fakeShell();
  const running = await open(plain, { registry: null });
  deepStrictEqual(plain.loads, [{ archive: 'acme/notes 1.0.0', hash: null }]);
  strictEqual(running.checks, false);
});

await test('a broken record runs nothing it names; a missing kept archive is skipped', async () => {
  const cache = installCaches().app();
  installRegistry('1.2.0', archive('1.2.0'));
  await check();
  cache.set('last-good.json', new TextEncoder().encode('{'));
  cache.set('current.json', new TextEncoder().encode('{"version":'));
  const shell = fakeShell();
  await open(shell);
  deepStrictEqual(shell.loads, [{ archive: 'acme/notes 1.0.0', hash: null }]);

  const gone = installCaches().app();
  await check();
  gone.entries.delete(new URL(`archives/${current(gone).hash}`, SOURCE).href);
  const skipped = fakeShell();
  await open(skipped);
  deepStrictEqual(skipped.loads, [{ archive: 'acme/notes 1.0.0', hash: null }], 'the page archive runs when the current one is gone');
});

await test('a registry the page names needs its bindings and an address the decisions take', async () => {
  installCaches();
  const shell = fakeShell();
  const running = await open(shell, { bindings: null });
  strictEqual(running.checks, false);
  deepStrictEqual(shell.notes, ["no release check: the registry needs the app's bindings"]);
  const insecure = fakeShell();
  strictEqual((await open(insecure, { registry: 'http://registry.example/' })).checks, false);
  ok(insecure.notes[0].startsWith('no release check: '), insecure.notes[0]);
  deepStrictEqual(insecure.loads, [{ archive: 'acme/notes 1.0.0', hash: null }]);
});

await test("two apps on one page keep apart, and neither runs the other's archive", async () => {
  // Two canvases, or `?package=a.dsnpkg` and `?package=b.dsnpkg`: one page, one directory.
  const storage = installCaches();
  const [a, b] = [new URL('a.dsnpkg', PAGE).href, new URL('b.dsnpkg', PAGE).href];
  const [appA, appB] = [archive('1.0.0', 'acme/a'), archive('1.0.0', 'acme/b')];
  const first = fakeShell();
  await loadArchives(first, appA, { source: a, report: () => {} });
  deepStrictEqual(lastGood(storage.app(a)), appA);
  // B's archive does not load: B has no last good archive of its own, and A's is not B's.
  const broken = fakeShell(appB);
  strictEqual(await loadArchives(broken, appB, { source: b, report: () => {} }), null);
  deepStrictEqual(broken.loads, [{ archive: 'acme/b 1.0.0', hash: null }]);
  strictEqual(storage.app(b).get('last-good.json'), undefined);
  // A failing page archive of A still runs A's own last good one.
  const again = fakeShell(appA);
  await loadArchives(again, appA, { source: a, report: () => {} });
  deepStrictEqual(again.loads, [{ archive: 'acme/a 1.0.0', hash: null }, { archive: 'acme/a 1.0.0', hash: sha(appA) }]);
});

await test('one address that served one app and then another never runs the first for the second', async () => {
  // `desen run` on one port, or a host that replaces its app.dsnpkg: the same address, another package.
  const storage = installCaches();
  const [appA, appB] = [archive('1.0.0', 'acme/a'), archive('1.0.0', 'acme/b')];
  await loadArchives(fakeShell(), appA, { source: SOURCE, report: () => {} });
  deepStrictEqual(lastGood(storage.app()), appA);
  strictEqual(JSON.parse(new TextDecoder().decode(storage.app().get('last-good.json'))).package, 'acme/a');
  const broken = fakeShell(appB);
  strictEqual(await loadArchives(broken, appB, { source: SOURCE, report: () => {} }), null);
  deepStrictEqual(broken.loads, [{ archive: 'acme/b 1.0.0', hash: null }], "B does not run A's archive");
  // B's bindings tell it is B although its archive could not be fetched.
  const named = fakeShell();
  const bindings = new TextEncoder().encode('{"desen":1,"package":"acme/b"}');
  strictEqual(await loadArchives(named, null, { source: SOURCE, bindings, report: () => {} }), null);
  deepStrictEqual(named.loads, []);
  // Offline, with nothing that tells which app this is, the address's own app opens.
  const offline = fakeShell();
  strictEqual((await loadArchives(offline, null, { source: SOURCE, report: () => {} })).hash, sha(appA));
  deepStrictEqual(offline.loads, [{ archive: 'acme/a 1.0.0', hash: sha(appA) }]);
  // A broken copy of A still falls back to A.
  const brokenA = archive('1.0.1', 'acme/a');
  const again = fakeShell(brokenA);
  await loadArchives(again, brokenA, { source: SOURCE, report: () => {} });
  deepStrictEqual(again.loads, [{ archive: 'acme/a 1.0.1', hash: null }, { archive: 'acme/a 1.0.0', hash: sha(appA) }]);
});

await test("a record's label never opens another package's archive, and invalid bindings tell nothing", async () => {
  const [appA, appB] = [archive('1.0.0', 'acme/a'), archive('1.0.0', 'acme/b')];
  // The record says B; its archive is A.
  const storage = installCaches();
  const cache = storage.app();
  cache.set(`archives/${sha(appA)}`, appA);
  cache.set('last-good.json', new TextEncoder().encode(JSON.stringify({ hash: sha(appA), package: 'acme/b' })));
  const named = fakeShell();
  const bindings = new TextEncoder().encode('{"desen":1,"package":"acme/b"}');
  strictEqual(await loadArchives(named, null, { source: SOURCE, bindings, report: () => {} }), null);
  deepStrictEqual(named.loads, [], "A's bytes are not B's, whatever the record says");
  deepStrictEqual(named.notes, ["the last archive that loaded on this device is another app's; it does not run"]);
  // Bindings whose package is no PKGREF do not override the page archive's identity.
  for (const name of ['/', 'acme/', 'Acme/b']) {
    const kept = installCaches().app();
    await loadArchives(fakeShell(), appA, { source: SOURCE, report: () => {} });
    deepStrictEqual(lastGood(kept), appA);
    const invalid = new TextEncoder().encode(`{"desen":1,"package":"${name}"}`);
    const broken = fakeShell(appB);
    strictEqual(await loadArchives(broken, appB, { source: SOURCE, bindings: invalid, report: () => {} }), null);
    deepStrictEqual(broken.loads, [{ archive: 'acme/b 1.0.0', hash: null }], name);
    // And a B that loads runs with them; a broken B then falls back to it, the archive telling the app.
    const runs = fakeShell();
    ok(await loadArchives(runs, appB, { source: SOURCE, bindings: invalid, report: () => {} }), name);
    deepStrictEqual(runs.loads, [{ archive: 'acme/b 1.0.0', hash: null }]);
    const brokenB = archive('1.0.1', 'acme/b');
    const fallback = fakeShell(brokenB);
    ok(await loadArchives(fallback, brokenB, { source: SOURCE, bindings: invalid, report: () => {} }), name);
    deepStrictEqual(fallback.loads, [{ archive: 'acme/b 1.0.1', hash: null }, { archive: 'acme/b 1.0.0', hash: sha(appB) }], name);
  }
});

await test('the earlier layout runs only for the app it is a package of, and goes once that app keeps a record', async () => {
  const appA = archive('0.9.0', 'acme/a');
  const [a, b] = [new URL('a.dsnpkg', PAGE).href, new URL('b.dsnpkg', PAGE).href];
  let storage = installCaches(appA);
  const appB = archive('1.0.0', 'acme/b');
  const other = fakeShell(appB);
  strictEqual(await loadArchives(other, appB, { source: b, report: () => {} }), null);
  deepStrictEqual(other.loads, [{ archive: 'acme/b 1.0.0', hash: null }], "A's earlier last-good is not B's");
  // Without its own archive and bindings a page cannot tell which app it is: it runs nothing earlier.
  const unknown = fakeShell();
  strictEqual(await loadArchives(unknown, null, { source: b, report: () => {} }), null);
  deepStrictEqual(unknown.loads, []);
  deepStrictEqual(storage.earlier.get('last-good'), appA, 'another app leaves it');

  const failing = archive('1.0.0', 'acme/a');
  const own = fakeShell(failing);
  await loadArchives(own, failing, { source: a, report: () => {} });
  deepStrictEqual(own.loads, [{ archive: 'acme/a 1.0.0', hash: null }, { archive: 'acme/a 0.9.0', hash: null }]);
  deepStrictEqual(lastGood(storage.app(a)), appA, 'migrated under its record');
  strictEqual(storage.earlier.get('last-good'), undefined);
  // The bindings name the app when its archive could not be fetched.
  storage = installCaches(appA);
  const named = fakeShell();
  const bindings = new TextEncoder().encode('{"desen":1,"package":"acme/a"}');
  await loadArchives(named, null, { source: a, bindings, report: () => {} });
  deepStrictEqual(named.loads, [{ archive: 'acme/a 0.9.0', hash: null }]);
});

await test('two pages of one app never interleave a keep with a prune', async () => {
  const cache = installCaches().app();
  const [kept, next] = [archive('1.1.0'), archive('1.2.0')];
  installRegistry('1.1.0', kept);
  await check();
  const before = fakeShell();
  await open(before);
  deepStrictEqual(lastGood(cache), kept);
  // Page A has checked 1.2.0 and wrote its archive; it holds before the record.
  installRegistry('1.2.0', next);
  const hold = cache.hold(`archives/${sha(next)}`);
  const pageA = check();
  await hold.reached;
  // Page B opens meanwhile: it keeps what loaded and prunes.
  const pageB = fakeShell();
  const opened = open(pageB);
  await pause();
  hold.release();
  deepStrictEqual(await pageA, ['release check: release 1.2.0 runs from the next open']);
  await opened;
  strictEqual(current(cache).version, '1.2.0');
  ok(archives(cache).includes(sha(next)), 'the current record names an archive that is there');
  const good = lastGood(cache);
  ok(good !== null && sha(good) === JSON.parse(new TextDecoder().decode(cache.get('last-good.json'))).hash, 'the last good archive stays whole');
  const after = fakeShell();
  await open(after);
  deepStrictEqual(after.loads, [{ archive: 'acme/notes 1.2.0', hash: sha(next) }]);
});

console.log(`release: ${count()} passed`);
