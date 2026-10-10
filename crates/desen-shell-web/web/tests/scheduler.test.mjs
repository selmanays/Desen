// Run: node crates/desen-shell-web/web/tests/scheduler.test.mjs
import { strictEqual, deepStrictEqual, ok } from 'node:assert/strict';

globalThis.window = globalThis;
globalThis.innerWidth = 640;
globalThis.innerHeight = 480;
globalThis.devicePixelRatio = 1;
globalThis.document = { visibilityState: 'visible' };
let clock = 0;
let callbacks = [];
let timers = new Map();
let nextTimer = 1;
const savedPerformance = Object.getOwnPropertyDescriptor(globalThis, 'performance');
Object.defineProperty(globalThis, 'performance', {
  configurable: true, value: { timeOrigin: 0, now: () => clock },
});
globalThis.requestAnimationFrame = (callback) => {
  callbacks.push(callback);
  ok(callbacks.length <= 1, 'at most one outstanding RAF');
};
globalThis.setTimeout = (callback, delay) => {
  const id = nextTimer++;
  const duration = delay > 0x7fffffff ? 1 : delay;
  timers.set(id, { callback, at: clock + duration });
  return id;
};
globalThis.clearTimeout = (id) => timers.delete(id);
const { WebShell } = await import('../desen.js');
const settle = async () => { for (let i = 0; i < 16; i++) await Promise.resolve(); };
const deferred = () => {
  let resolve;
  let reject;
  const promise = new Promise((a, b) => { resolve = a; reject = b; });
  return { promise, resolve, reject };
};
const output = (schedule = { due: null, vsync: false }) => ({
  type: 'tick', frame: null, requests: [], inputs: [], diagnostics: [], schedule,
});
function harness(synchronous = false) {
  callbacks = [];
  timers = new Map();
  clock = 0;
  document.visibilityState = 'visible';
  const commands = [];
  const ticks = [];
  const sends = [];
  const notes = [];
  let active = 0;
  let closed = 0;
  const engine = {
    send(message) {
      commands.push(['send', message.t, message.id]);
      const send = deferred();
      sends.push(send);
      return synchronous ? { type: 'none' } : send.promise;
    },
    tick(t) {
      commands.push(['tick', t]);
      strictEqual(++active, 1, 'only one core tick is outstanding');
      const pending = deferred();
      ticks.push({
        t,
        complete(value = output()) { active--; pending.resolve(value); },
        fail() { active--; pending.reject(new Error('stopped fake core')); },
      });
      if (synchronous) { active--; return output(); }
      return pending.promise;
    },
    close() { closed++; },
  };
  const shell = new WebShell({
    engine, canvas: { style: {}, getContext: () => null },
    panel: { add() {}, note: (value) => notes.push(value) },
  });
  shell.launched = true;
  const raf = (t) => {
    clock = t;
    strictEqual(callbacks.length, 1, 'one RAF observation is available');
    callbacks.shift()();
  };
  const timer = (t) => {
    clock = t;
    const [id, next] = [...timers].sort((a, b) => a[1].at - b[1].at)[0] || [];
    ok(next && next.at <= t, 'an eligible due timer exists');
    timers.delete(id);
    next.callback();
  };
  return { shell, ticks, sends, commands, notes, raf, timer, closed: () => closed };
}

try {
  // Browser timeouts overflow beyond the signed 32-bit delay limit.
  // An early wake must rearm the remainder without ticking the core.
  {
    const h = harness();
    const limit = 0x7fffffff;
    const due = limit + 100;
    h.shell.schedule.due = due;
    h.shell.planTick();
    strictEqual([...timers.values()][0].at, limit, 'long deadlines stay within the browser timer range');
    h.timer(limit);
    h.raf(limit + 16);
    strictEqual(h.ticks.length, 0, 'the core waits for its actual deadline');
    strictEqual([...timers.values()][0].at, due, 'the early wake rearms the remaining interval');
    h.timer(due);
    h.raf(due + 16);
    strictEqual(h.ticks.length, 1);
    strictEqual(h.ticks[0].t, due + 16);
    h.ticks[0].complete(output());
    await settle();
    strictEqual(timers.size, 0);
  }

  // A render that ends just after vsync must not wait one extra refresh.
  {
    const h = harness();
    h.shell.schedule.vsync = true;
    h.shell.requestTick();
    h.raf(0);
    strictEqual(callbacks.length, 1, 'observe the next vsync while the first render runs');
    h.raf(16.7);
    strictEqual(h.ticks.length, 1, 'a ready boundary does not enqueue a core tick');
    strictEqual(callbacks.length, 0, 'a ready boundary does not grow a RAF backlog');
    clock = 17;
    h.ticks[0].complete(output({ due: null, vsync: true }));
    await settle();
    deepStrictEqual(h.ticks.map(({ t }) => t), [0, 17], 'reuse the observed vsync at current time');
    h.raf(33.4);
    clock = 34;
    h.ticks[1].complete(output({ due: null, vsync: true }));
    await settle();
    deepStrictEqual(h.ticks.map(({ t }) => t), [0, 17, 34], 'the scheduler does not lock at 30 Hz');
    h.raf(50.1);
    clock = 51;
    h.ticks[2].complete(output());
    await settle();
    strictEqual(h.ticks.length, 3, 'a final false schedule cancels the old vsync demand');
    strictEqual(callbacks.length, 0);
  }

  // Input eligibility starts when it is posted, not when its reply arrives.
  // Later reply application must not mark an already included input dirty.
  {
    const h = harness();
    h.shell.dirty = true;
    h.shell.requestTick();
    h.raf(0);
    clock = 5;
    h.shell.post({ type: 'input', id: 1n, input: { type: 'select-all' } });
    strictEqual(callbacks.length, 1, 'posting input arms the next boundary before its reply');
    h.raf(16.7);
    clock = 17;
    h.ticks[0].complete(output());
    await settle();
    deepStrictEqual(h.commands, [['tick', 0], ['send', 5, 1n], ['tick', 17]]);
    h.sends[0].resolve({ type: 'none' });
    await settle();
    clock = 18;
    h.ticks[1].complete(output());
    await settle();
    strictEqual(callbacks.length, 0, 'a delayed send reply schedules no redundant tick');
    strictEqual(h.ticks.length, 2);
  }

  // A message after the observed boundary cannot borrow that old boundary
  // once the core cancels continuous vsync. Its first subsequent vsync wins.
  {
    const h = harness();
    h.shell.schedule.vsync = true;
    h.shell.requestTick();
    h.raf(0);
    h.raf(16.7);
    clock = 16.8;
    h.shell.post({ type: 'input', id: 2n, input: { type: 'select-all' } });
    strictEqual(callbacks.length, 1, 'a later input gets its own boundary observation');
    clock = 17;
    h.ticks[0].complete(output());
    await settle();
    strictEqual(h.ticks.length, 1, 'the old vsync does not satisfy the later input');
    h.raf(33.4);
    deepStrictEqual(h.commands, [['tick', 0], ['send', 16.8, 2n], ['tick', 33.4]]);
    h.sends[0].resolve({ type: 'none' });
    h.ticks[1].complete(output());
    await settle();
  }

  // New input appended to an already eligible dirty batch cannot erase
  // its older request. The tick still takes current time and the FIFO.
  {
    const h = harness();
    h.shell.dirty = true;
    h.shell.requestTick();
    h.raf(0);
    clock = 14;
    h.shell.post({ type: 'input', id: 8n, input: { type: 'select-all' } });
    h.raf(16.7);
    clock = 16.8;
    h.shell.post({ type: 'input', id: 9n, input: { type: 'select-all' } });
    strictEqual(callbacks.length, 0, 'the older eligible dirty batch remains ready');
    clock = 17;
    h.ticks[0].complete(output());
    await settle();
    deepStrictEqual(h.commands, [
      ['tick', 0], ['send', 14, 8n], ['send', 16.8, 9n], ['tick', 17],
    ], 'continuous input does not postpone an already eligible batch');
    for (const send of h.sends) send.resolve({ type: 'none' });
    await settle();
    clock = 18;
    h.ticks[1].complete(output());
    await settle();
    strictEqual(callbacks.length, 0, 'both delayed replies were included in the same batch');
    strictEqual(h.ticks.length, 2);
  }

  // When input arrives after a ready signal during a longer stall, observe
  // its next vsync too, while retaining only one ready signal/core tick.
  {
    const h = harness();
    h.shell.schedule.vsync = true;
    h.shell.requestTick();
    h.raf(0);
    h.raf(16.7);
    clock = 20;
    h.shell.post({ type: 'input', id: 3n, input: { type: 'select-all' } });
    h.raf(33.4);
    clock = 40;
    h.ticks[0].complete(output());
    await settle();
    deepStrictEqual(h.ticks.map(({ t }) => t), [0, 40], 'retain the first eligible input boundary');
    h.sends[0].resolve({ type: 'none' });
    h.ticks[1].complete(output());
    await settle();
  }

  // A RAF already armed by a late input remains the only RAF even if an
  // earlier animation boundary starts the successor before it runs.
  {
    const h = harness();
    h.shell.schedule.vsync = true;
    h.shell.requestTick();
    h.raf(0);
    h.raf(16.7);
    clock = 16.8;
    h.shell.post({ type: 'input', id: 4n, input: { type: 'select-all' } });
    clock = 17;
    h.ticks[0].complete(output({ due: null, vsync: true }));
    await settle();
    strictEqual(h.ticks.length, 2);
    strictEqual(callbacks.length, 1, 'consuming ready does not duplicate an armed RAF');
    h.raf(33.4);
    h.sends[0].resolve({ type: 'none' });
    clock = 34;
    h.ticks[1].complete(output());
    await settle();
    strictEqual(h.ticks.length, 2);
  }

  // Due time eligibility survives a busy worker, but a future deadline in
  // its latest schedule does not reuse an earlier observation.
  for (const currentDue of [10, 50]) {
    const h = harness();
    h.shell.dirty = true;
    h.shell.schedule = { due: 10, vsync: false };
    h.shell.requestTick();
    h.raf(0);
    h.timer(10);
    h.raf(16.7);
    clock = 17;
    h.ticks[0].complete(output({ due: currentDue, vsync: false }));
    await settle();
    if (currentDue === 10) {
      strictEqual(h.ticks[1].t, 17);
      clock = 18;
      h.ticks[1].complete(output());
      await settle();
    } else {
      strictEqual(h.ticks.length, 1);
      h.timer(50);
      h.raf(50.1);
      strictEqual(h.ticks[1].t, 50.1);
      h.ticks[1].complete(output());
      await settle();
    }
    strictEqual(timers.size, 0);
  }

  // Hidden dirty work retains the existing timeout fallback; continuous
  // animation alone produces no hidden successor. Stopping drops ready.
  {
    const h = harness();
    document.visibilityState = 'hidden';
    h.shell.post({ type: 'input', id: 5n, input: { type: 'select-all' } });
    strictEqual(callbacks.length, 0);
    h.timer(0);
    strictEqual(h.ticks.length, 1);
    clock = 1;
    h.sends[0].resolve({ type: 'none' });
    h.ticks[0].complete(output({ due: null, vsync: true }));
    await settle();
    strictEqual(timers.size, 0);
    strictEqual(callbacks.length, 0);
  }
  {
    const h = harness();
    h.shell.schedule.vsync = true;
    h.shell.requestTick();
    h.raf(0);
    h.raf(16.7);
    h.ticks[0].fail();
    await settle();
    strictEqual(h.shell.launched, false);
    strictEqual(h.shell.tickReady, null);
    strictEqual(h.closed(), 1);
    clock = 17;
    h.shell.post({ type: 'input', id: 6n, input: { type: 'select-all' } });
    h.shell.requestTick();
    strictEqual(h.ticks.length, 1);
    strictEqual(h.commands.length, 1);
    strictEqual(callbacks.length, 0);
    strictEqual(timers.size, 0);
    strictEqual(h.notes.length, 1);
  }

  // Synchronous fallback still consumes exactly the next RAF. Async file
  // preparation retains stream order and takes timestamps at delivery.
  {
    const h = harness(true);
    const file = deferred();
    h.shell.postAsync(() => file.promise);
    h.shell.post({ type: 'input', id: 7n, input: { type: 'select-all' } });
    strictEqual(h.commands.length, 0);
    clock = 3;
    file.resolve({ type: 'data', request: 1n, part: { type: 'end', value: [] } });
    await settle();
    deepStrictEqual(h.commands, [['send', 3, undefined], ['send', 3, 7n]]);
    h.raf(16.7);
    deepStrictEqual(h.commands, [['send', 3, undefined], ['send', 3, 7n], ['tick', 16.7]]);
    strictEqual(callbacks.length, 0);
    strictEqual(timers.size, 0);
  }
  console.log('scheduler: boundary reuse, eligibility, serial ticks, FIFO, due and fallback passed');
} finally {
  Object.defineProperty(globalThis, 'performance', savedPerformance);
}
