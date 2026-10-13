// Browser history carries addresses and entry identities. Screen state stays
// in the core's destination stack (spec 07 §10 and schema/04 N1–N3).
export class BrowserNavigation {
  constructor({ browser = window, basePath = '/', input }) {
    if (!basePath.startsWith('/') || !basePath.endsWith('/') || basePath.includes('//')) {
      throw new Error('navigation base path must be an absolute directory path');
    }
    this.browser = browser;
    this.basePath = basePath;
    this.input = input;
    const stored = browser.history.state?.desenNavigation;
    const reusable = stored?.basePath === basePath && typeof stored.session === 'string'
      && Number.isSafeInteger(stored.index) && stored.index >= 0;
    this.session = reusable ? stored.session : browser.crypto.randomUUID();
    this.index = reusable ? stored.index : 0;
    this.pending = null;
    this.targets = [];
    this.expected = null;
  }

  route(url = this.browser.location.href) {
    const address = new URL(url, this.browser.location.href);
    const mountRoot = this.basePath === '/' ? '/' : this.basePath.slice(0, -1);
    if (address.origin !== this.browser.location.origin
      || (!address.pathname.startsWith(this.basePath) && address.pathname !== mountRoot)) {
      throw new Error('navigation address is outside the mounted package');
    }
    const path = address.pathname === mountRoot ? '' : address.pathname.slice(this.basePath.length);
    return '/' + path + address.search + address.hash;
  }

  address(route) {
    if (route === null) return this.browser.location.href;
    if (!route.startsWith('/') || route.startsWith('//')) {
      throw new Error('navigation route must be an absolute package path');
    }
    const address = new URL(this.basePath + route.slice(1), this.browser.location.origin);
    this.route(address.href);
    return address.href;
  }

  marker(index = this.index) {
    return { desenNavigation: { session: this.session, basePath: this.basePath, index } };
  }

  entry(state) {
    const entry = state?.desenNavigation;
    return entry?.session === this.session && entry.basePath === this.basePath
      && Number.isSafeInteger(entry.index) && entry.index >= 0 ? entry : null;
  }

  listen() {
    this.browser.history.replaceState(this.marker(), '', this.browser.location.href);
    this.browser.addEventListener('popstate', (event) => this.traverse(event.state));
  }

  traverse(state) {
    const entry = this.entry(state);
    if (this.expected && entry?.index === this.expected.index) {
      const expected = this.expected;
      this.expected = null;
      this.index = entry.index;
      if (expected.url !== null) this.browser.history.replaceState(this.marker(), '', expected.url);
      this.replay(expected.after);
      this.drain();
      return;
    }
    this.targets.push({ entry, url: this.browser.location.href });
    this.drain();
  }

  drain() {
    if (this.pending || this.expected || !this.targets.length) return;
    const target = this.targets[0];
    const back = target.entry && target.entry.index < this.index;
    const kind = { type: back ? 'history-back' : 'deep-link', url: this.route(target.url) };
    // Collect every navigation until this receipt, preserving the core's order
    // even when unrelated inputs and a cancellable Back share a tick.
    this.pending = { target, back, origin: this.index, requests: [], id: this.input(kind) };
  }

  apply(request) {
    if (this.pending) {
      this.pending.requests.push(request);
      return;
    }
    if (this.expected) {
      this.expected.after.push(request);
      return;
    }
    const address = this.address(request.url);
    switch (request.operation) {
      case 'push':
        this.index++;
        this.browser.history.pushState(this.marker(), '', address);
        break;
      case 'replace':
        this.browser.history.replaceState(this.marker(), '', address);
        break;
      case 'back':
        if (this.index > 0) {
          this.expected = { index: this.index - 1, url: request.url === null ? null : address, after: [] };
          this.browser.history.back();
        } else if (request.url !== null) {
          this.browser.history.replaceState(this.marker(), '', address);
        }
        break;
      default: throw new Error('unknown navigation operation');
    }
  }

  replay(requests) { for (const request of requests) this.apply(request); }

  restore(index, after) {
    const physical = this.entry(this.browser.history.state);
    if (physical && physical.index !== index) {
      this.expected = { index, url: null, after };
      this.browser.history.go(index - physical.index);
      return;
    }
    this.index = physical?.index ?? this.index;
    this.replay(after);
    this.drain();
  }

  settle(id, consumed) {
    if (!this.pending || this.pending.id !== id) return;
    const { target, back, origin, requests } = this.pending;
    this.pending = null;
    this.targets.shift();
    const receipt = requests.length === 1 ? requests[0] : null;
    const traversal = receipt?.input !== null && Number(receipt?.input) === id
      && receipt.operation === (back ? 'back' : 'push');
    if (traversal) {
      // The browser already made this movement. Reflect the canonical address
      // without a duplicate entry or another Back, also after a reload.
      this.index = target.entry?.index ?? 0;
      if (!this.targets.length) {
        this.browser.history.replaceState(this.marker(), '', this.address(receipt.url));
      }
      this.drain();
    } else if (requests.length || (consumed && back)) {
      // A handler can prevent Back and navigate elsewhere. Restore the origin
      // before replaying those authored operations, in their original order.
      this.restore(origin, requests);
    } else {
      this.index = target.entry?.index ?? 0;
      this.drain();
    }
  }
}
