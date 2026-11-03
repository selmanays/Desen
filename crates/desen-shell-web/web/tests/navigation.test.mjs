// Run: node crates/desen-shell-web/web/tests/navigation.test.mjs
import { strictEqual, deepStrictEqual, throws } from 'node:assert/strict';
import { BrowserNavigation } from '../navigation.js';

function harness(path = '/docs/install') {
  const entries = [{ url: `https://example.test${path}`, state: null }];
  let position = 0;
  const events = [];
  const inputs = [];
  const browser = {
    location: new URL(entries[0].url),
    crypto: { randomUUID: () => 'test-session' },
    addEventListener(name, callback) { this.listener = callback; },
    history: {
      get state() { return entries[position].state; },
      replaceState(state, _, url) { entries[position] = { state, url }; browser.location = new URL(url); },
      pushState(state, _, url) {
        entries.splice(position + 1);
        entries.push({ state, url });
        position++;
        browser.location = new URL(url);
      },
      go(delta) {
        const next = position + delta;
        if (next < 0 || next >= entries.length) return;
        position = next;
        browser.location = new URL(entries[position].url);
        events.push(entries[position]);
      },
      back() { this.go(-1); },
    },
  };
  const navigation = new BrowserNavigation({ browser, basePath: '/docs/', input: (kind) => {
    inputs.push(kind);
    return inputs.length;
  } });
  navigation.listen();
  const flush = () => {
    while (events.length) {
      const event = events.shift();
      browser.location = new URL(event.url);
      browser.listener({ state: event.state });
    }
  };
  const request = (operation, url = null, input = null) => navigation.apply({ operation, url, input });
  return { browser, navigation, inputs, entries, request, flush, position: () => position };
}

{
  const h = harness();
  strictEqual(h.navigation.route(), '/install');
  h.request('push', '/workflow');
  h.request('push', '/bindings?mode=full');
  h.browser.history.back(); h.flush();
  deepStrictEqual(h.inputs, [{ type: 'history-back', url: '/workflow' }]);
  h.request('back', '/workflow', 1n); h.navigation.settle(1, true);
  strictEqual(h.position(), 1);
  strictEqual(h.entries.length, 3, 'Back receipt creates no duplicate browser entry');
  h.browser.history.go(1); h.flush();
  deepStrictEqual(h.inputs[1], { type: 'deep-link', url: '/bindings?mode=full' });
  h.request('push', '/bindings?mode=full', 2n); h.navigation.settle(2, true);
  strictEqual(h.position(), 2);
  strictEqual(h.entries.length, 3, 'Forward mounts in the core without duplicating history');
  strictEqual(h.browser.location.pathname, '/docs/bindings');
}

{
  const h = harness();
  h.request('push', '/workflow');
  h.browser.history.back(); h.flush();
  h.navigation.settle(1, true); h.flush();
  strictEqual(h.position(), 1, 'prevent restores the browser entry');
  strictEqual(h.inputs.length, 1, 'restore does not dispatch another input');
  strictEqual(h.browser.location.pathname, '/docs/workflow');
}

{
  const h = harness();
  h.request('push', '/workflow');
  h.request('push', '/bindings');
  h.browser.history.go(-2); h.flush();
  deepStrictEqual(h.inputs, [{ type: 'history-back', url: '/install' }]);
  h.request('back', '/install', 1n); h.navigation.settle(1, true);
  strictEqual(h.position(), 0);
  strictEqual(h.browser.location.pathname, '/docs/install');
}

{
  const h = harness();
  h.request('push', '/workflow');
  h.browser.history.back(); h.flush();
  h.request('back', '/install', 1n);
  h.request('push', '/bindings', 10n);
  h.navigation.settle(1, true); h.flush();
  strictEqual(h.position(), 1, 'independent input uses its own history action');
  strictEqual(h.browser.location.pathname, '/docs/bindings', 'its URL is not overwritten by the popstate receipt');
  strictEqual(h.entries.length, 2);
}

{
  const h = harness();
  h.request('push', null);
  strictEqual(h.browser.location.pathname, '/docs/install', 'route-less destinations keep the address');
  h.request('back', '/install'); h.flush();
  strictEqual(h.inputs.length, 0, 'authored back is not echoed into the core');
  strictEqual(h.position(), 0);
  throws(() => h.request('push', '//foreign.test/project'));
  throws(() => h.request('push', '/../private'));
  throws(() => h.navigation.route('https://foreign.test/docs/install'));
}

{
  const h = harness();
  h.request('push', '/workflow');
  h.request('push', '/bindings');
  h.browser.history.back(); h.flush();
  h.request('push', '/new', 10n);
  h.request('back', '/workflow', 1n);
  h.navigation.settle(1, true); h.flush();
  strictEqual(h.position(), 2, 'an unrelated Push before Back keeps request order');
  strictEqual(h.navigation.index, 2);
  strictEqual(h.browser.location.pathname, '/docs/workflow');
  strictEqual(h.inputs.length, 1, 'replayed authored Back is not a second core input');
  strictEqual(h.entries[3].url, 'https://example.test/docs/new');
}

{
  const h = harness();
  h.request('push', '/workflow');
  h.browser.history.back(); h.flush();
  h.request('push', '/login', 1n);
  h.navigation.settle(1, true); h.flush();
  strictEqual(h.position(), 2, 'prevent plus Push preserves the covered origin');
  strictEqual(h.entries[1].url, 'https://example.test/docs/workflow');
  strictEqual(h.browser.location.pathname, '/docs/login');
  strictEqual(h.inputs.length, 1);
}

{
  const h = harness();
  h.request('push', '/workflow');
  h.request('push', '/bindings');
  const inputs = [];
  const reloaded = new BrowserNavigation({ browser: h.browser, basePath: '/docs/', input: (kind) => {
    inputs.push(kind); return inputs.length;
  } });
  reloaded.listen();
  strictEqual(reloaded.index, 2, 'reload preserves browser entry metadata');
  reloaded.apply({ operation: 'replace', url: '/bindings', input: null });
  strictEqual(h.entries.length, 3, 'the launch address uses the existing browser entry');
  h.browser.history.back(); h.flush();
  deepStrictEqual(inputs, [{ type: 'history-back', url: '/workflow' }]);
  reloaded.apply({ operation: 'back', url: '/workflow', input: 1n });
  reloaded.settle(1, true);
  strictEqual(h.position(), 1);
  strictEqual(h.entries.length, 3);
}

{
  const h = harness('/docs');
  strictEqual(h.navigation.route(), '/');
  h.request('replace', '/');
  strictEqual(h.browser.location.pathname, '/docs/');
}

{
  const h = harness();
  h.request('push', '/workflow');
  h.request('push', '/bindings');
  h.browser.history.back(); h.flush();
  h.browser.history.go(1); h.flush();
  h.request('back', '/workflow', 1n); h.navigation.settle(1, true);
  deepStrictEqual(h.inputs, [
    { type: 'history-back', url: '/workflow' },
    { type: 'deep-link', url: '/bindings' },
  ]);
  h.request('push', '/bindings', 2n); h.navigation.settle(2, true);
  strictEqual(h.position(), 2);
  strictEqual(h.navigation.index, 2);
  strictEqual(h.entries.length, 3, 'rapid Back/Forward adds no duplicate');
}

// Check the real shell boundary as well as history itself. DESEN_NAV_SHELL
// selects the unchanged base shell for the regression's fail-before proof.
globalThis.window = globalThis;
globalThis.innerWidth = 640; globalThis.innerHeight = 480; globalThis.devicePixelRatio = 1;
const { WebShell } = await import(process.env.DESEN_NAV_SHELL ?? '../desen.js');
// This navigation-only fixture emits no semantics projection.
const shell = new WebShell({ engine: {}, canvas: { getContext() {} }, panel: {},
  network: { semanticsDocument: {} } });
let applied;
let settled;
shell.navigation = {
  apply(request) { applied = request; },
  settle(id, consumed) { settled = [id, consumed]; },
};
const request = { type: 'navigation', operation: 'push', url: '/workflow', input: 7n };
shell.request(request);
deepStrictEqual(applied, request, 'typed navigation requests reach the browser adapter');
shell.settleInput(7, true);
deepStrictEqual(settled, [7, true], 'only the correlated input receipt settles the traversal');
console.log('navigation: ok');
