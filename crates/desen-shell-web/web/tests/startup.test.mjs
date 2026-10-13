// Run: node crates/desen-shell-web/web/tests/startup.test.mjs
import { deepStrictEqual, strictEqual, rejects } from 'node:assert/strict';
import { instantiate } from '../engine.js';
import { WorkerEngine } from '../worker-engine.js';

// An otherwise valid Wasm response with the wrong MIME type still needs
// only one download; fallback compilation reads that same response.
const wasm = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0);
let downloads = 0;
globalThis.fetch = async () => {
  downloads++;
  return new Response(wasm, { headers: { 'Content-Type': 'application/octet-stream' } });
};
const instance = await instantiate('https://test.example/runtime.wasm');
strictEqual(instance instanceof WebAssembly.Instance, true);
strictEqual(downloads, 1, 'MIME fallback must not download the runtime a second time');

// A module compiled while the worker is loading is instantiated there
// without asking the network for it again.
const module = await WebAssembly.compile(wasm);
downloads = 0;
const ready = await instantiate(module);
strictEqual(ready instanceof WebAssembly.Instance, true);
strictEqual(downloads, 0, 'an already compiled module must not be fetched');

// Compilation and worker loading overlap, and failure of either ends
// startup even while the other is still pending.
class PendingWorker {
  constructor() { PendingWorker.last = this; this.messages = []; }
  postMessage(message) { this.messages.push(message); }
  terminate() { this.terminated = true; }
}
globalThis.Worker = PendingWorker;
const compiling = new Promise(() => {});
const creation = WorkerEngine.create(compiling);
strictEqual(PendingWorker.last.messages.length, 0, 'init must wait for the compiled module');
PendingWorker.last.onerror({ message: 'worker startup failed', preventDefault() {} });
await rejects(Promise.race([
  creation,
  new Promise((resolve) => setTimeout(() => resolve('still pending'), 5)),
]), /worker startup failed/);
strictEqual(PendingWorker.last.terminated, true);
console.log('startup: one download and precompiled module reuse passed');

// Permission status queries are independent. All must start before any
// response arrives, and reading status must never request new permission.
const { WebShell } = await import('../desen.js');
globalThis.window = globalThis;
globalThis.Notification = { permission: 'denied' };
const queries = [];
Object.defineProperty(globalThis, 'navigator', { configurable: true, value: {
  mediaDevices: { getUserMedia() { throw new Error('must not request permission'); } },
  permissions: { query({ name }) {
    return new Promise((resolve) => queries.push({ name, resolve }));
  } },
} });
let refreshes = 0;
const shell = { permissions: {}, refreshEnvironment() { refreshes++; } };
const permissions = WebShell.prototype.readPermissions.call(shell);
deepStrictEqual(queries.map(({ name }) => name), ['camera', 'microphone', 'notifications'], 'all permission reads start independently');
const statuses = queries.map(({ name, resolve }, i) => {
  const status = { state: ['granted', 'prompt', 'denied'][i], addEventListener(type, callback) {
    strictEqual(type, 'change'); this.change = callback;
  } };
  resolve(status);
  return status;
});
await Promise.resolve();
statuses[0].state = 'denied';
statuses[0].change();
await permissions;
deepStrictEqual(shell.permissions, { camera: 'denied', microphone: 'prompt', notifications: 'denied' }, 'read the current status after concurrent initialization');
statuses[1].state = 'granted';
statuses[1].change();
strictEqual(shell.permissions.microphone, 'granted');
strictEqual(refreshes, 2, 'permission change listeners remain active');

navigator.permissions.query = async () => { throw new Error('unsupported permission'); };
delete navigator.mediaDevices;
await WebShell.prototype.readPermissions.call(shell);
deepStrictEqual(shell.permissions, { camera: 'unsupported', microphone: 'unsupported', notifications: 'denied' });
delete globalThis.Notification;
navigator.mediaDevices = { getUserMedia() { throw new Error('must not request permission'); } };
await WebShell.prototype.readPermissions.call(shell);
deepStrictEqual(shell.permissions, { camera: 'prompt', microphone: 'prompt', notifications: 'unsupported' });
console.log('startup: concurrent permission states, change listeners and unsupported fallback passed');
