// Credential values live only in the shell (04 §12.5; 09 §12.6).
// Injected storage makes unavailable origin storage a memory-only store.
const PREFIX = 'desen.credential.';
export class CredentialStore extends Map {
  constructor(storage) {
    super();
    if (arguments.length === 0) {
      try { storage = globalThis.localStorage; } catch { storage = undefined; }
    }
    this.storage = storage;
    try {
      for (let i = 0; i < storage?.length; i++) {
        const key = storage.key(i);
        if (key?.startsWith(PREFIX)) {
          const value = storage.getItem(key);
          if (value !== null) this.set(key.slice(PREFIX.length), value);
        }
      }
    } catch { /* The in-memory slots remain usable. */ }
  }
  store(slot, value, persist) {
    this.set(slot, value);
    try {
      if (persist) this.storage?.setItem(PREFIX + slot, value);
      else this.storage?.removeItem(PREFIX + slot);
    } catch { /* Never send the value to a log or diagnostic. */ }
  }
  clearSlots(slots) {
    for (const slot of slots) {
      this.delete(slot);
      try { this.storage?.removeItem(PREFIX + slot); } catch { /* memory is already cleared */ }
    }
  }
}
