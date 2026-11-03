# Web shell (page side)

Plain ES modules, no build step and no external scripts:

- `index.html`: the full-window canvas, the diagnostics panel and the start call.
- `desen.js`: browser events → shell messages, the tick loop, requests, text input.
- `engine.js`: the WebAssembly ABI; `worker.js` owns the core and renderer.
- `worker-engine.js`: the page endpoint of the ordered worker message stream.
- `http.js`: the `http` request (spec 09 §5.4) over fetch or a WebSocket, answered with
  `response` parts.
- `keys.js`: key names (spec 06 §6.2) and US-QWERTY physical names.
- `wire.js`: the wire format, mirroring `crates/desen-shell-web/src/wire`.
- `release.js`: the archives kept in Cache Storage and the open-time release check
  (spec 09 §7.3, §7.4); its decisions are the module's (`desen_update`).
- `tests/`: the wire, keys, cursor, worker, fallback, release, storage and http suites; from the
  repo root, `node crates/desen-shell-web/web/tests/<suite>.test.mjs` (fallback and release
  take their decisions from the module's release build).

## Running

```sh
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/desen_shell_web.wasm crates/desen-shell-web/web/
cp path/to/app.dsnpkg crates/desen-shell-web/web/   # a DSNPKG1 archive (spec 09 §7.1)
cargo run -p desen-cli -- serve crates/desen-shell-web/web   # http://127.0.0.1:8000/
```

`index.html` takes `?wasm=<url>` (default `desen_shell_web.wasm`), `?package=<url>`
(default `app.dsnpkg`), `?bindings=<url>`, the app's `bindings.json` (none by default), and
`?registry=<url>`, the registry of the release check (none by default).
Anyone can write a page's query string by sending a link, so these four may only name the
page's own origin: an address on another origin, or one without an origin (`data:`), stops
the start with a note. Addresses the page's own code passes to `start()` are not checked.
The module imports nothing and is instantiated with `WebAssembly.instantiateStreaming`
inside a module Worker. Browser input and platform requests stay on the page. Only one
tick can be in flight; later inputs retain their order and schedule the next tick.
When OffscreenCanvas is available, the worker owns the visible canvas. It returns
completed core requests and input results before uploading pixels. The upload stays
synchronous in that worker, so later commands cannot overtake it; an upload failure
stops the endpoint. Otherwise, changed pixel rectangles cross as transferable buffers
and the page presents those tiles. Neither path predicts input targets.

Without `?bindings=` the archive goes in through `desen_load`, which sends `load` with no
bindings. With it, the shell reads the file and sends the wire's `load` message, archive
and bindings, through `desen_send`; the last-good archive below loads with the same
bindings. Bindings the page names but the shell cannot read stop the start, with a note
in the panel.

The page loads in the order every shell plans (`desen_shell::update::candidates`, spec 09
§7.3, §7.4): the current archive — the release fetched for this build, with the registry's
hash, else the page's archive — then the archive that last loaded on this origin, then the
page's archive when it was not current. Cache Storage `desen-archives` keeps archives under
`archives/<sha256>`, and the records `current.json` (the release, with the build it was
fetched for) and `last-good.json` (its hash, and its release when it was one); an archive is
written before the record that names it. A record that is there and not whole runs nothing;
the earlier layout's lone `last-good` entry is tried when there is no record, and goes once
a record names an archive that is there. Development pages add `?fallback=0`: a failed load
then shows its diagnostics and nothing runs, so an older archive can never pass for the
new one.

With a registry and bindings, the page asks the registry after launch for the newest release
for this build (its package, engine and bindings hash), fetches its archive from the
immutable version address, checks it (hash, package, engine, deploy check against the
bindings) and keeps it as current; it runs from the next open. Offline, a refused answer or a
bad archive keep what the page had. What the check finds goes to the console (`desen: release
check: …`).

An `http` request goes out with `fetch`: without the browser's credentials unless the
request has `cookies`, past the HTTP cache, with no retry. Only an `https` URL, or `http`
to `localhost`, `127.0.0.1` or `[::1]`, is sent (spec 09 §5.4 item 7); any other address
is answered with a `network` error. Its `timeout` runs until the
response head; `http-cancel` aborts it and nothing more answers for it. A credential slot
adds its header only when the shell's store has a value for it. A multipart body is built
with its own boundary, which sets the Content-Type; a file part streams the file the user
gave. A `websocket` stream opens a WebSocket (`https` → `wss`, `http` → `ws`): the
handshake is a head with status 101, the body is the one message sent, each message
received is a chunk, and a close with code 1000 is the end.

Stored values (spec 09 §5.5) live in the origin's `localStorage`, each under `desen:` and
its 32-byte address in lowercase hex, its bytes in standard base64; launch sends every
such entry, sorted by address. `tests/storage.test.mjs` pins this general storage protocol's key and encoding.

`desen_shell_web.wasm` runs `desen_core::engine::Engine` with the CPU renderer
(`export_create!` in `crates/desen-shell-web/src/platform.rs`). The App launcher,
`apps/desen-app/scripts/web.sh`, builds it and serves the separate consumer package.
See the [App README](../../../apps/desen-app/README.md) for its launch and account workflow.

## C ABI

All integers are wasm `i32` (pointers, lengths, handles) or `f64` (times).

| Export | Meaning |
|---|---|
| `desen_create() → handle` | a new instance |
| `desen_destroy(handle)` | frees it |
| `desen_alloc(len) → ptr`, `desen_free(ptr, len)` | a buffer for the page to fill |
| `desen_load(handle, t, ptr, len) → out_len` | `load` with the archive in the buffer (consumed) |
| `desen_send(handle, ptr, len) → out_len` | one encoded message (buffer consumed) |
| `desen_tick(handle, t) → out_len` | `tick` |
| `desen_update(handle, ptr, len, bytes_ptr, bytes_len) → out_len` | a release-check request (JSON) about the bytes in the second buffer (both consumed); the output is the JSON answer (`src/update.rs`) |
| `desen_output_ptr(handle)`, `desen_output_len(handle)` | the last encoded output |
| `desen_pixels_ptr(handle)`, `desen_pixels_len(handle)` | straight-alpha RGBA8 of the last frame |
| `desen_media(handle, id_lo, id_hi, width, height, ptr, len) → out_len` | consumes premultiplied RGBA8 and repaints one admitted resource; it does not send a Core message |
| `desen_media_admit(handle, ptr, len) → out_len` | consumes a bounded metadata snapshot; returns admission JSON through the output buffer before any platform decoding |
| `desen_wire_version() → 7` | strict wire version |

Pointers move when memory grows; the worker re-reads them after every call.

## Wire format, version 7

Every buffer starts with `0x07`; other versions are rejected whole. Rust and
JavaScript must come from the same delivery. The authoritative layouts are
[`src/wire/message.rs`](../src/wire/message.rs),
[`src/wire/output.rs`](../src/wire/output.rs) and [`wire.js`](wire.js).

All numeric fields are little-endian. Unsigned integers, lengths and counts use
shortest-form unsigned LEB128 (at most 64 bits); strings are length-prefixed UTF-8.
Options are `0` or `1` followed by the value; lists begin with their item count.
Coordinates use f32; times and environment dimensions use f64. Nested reply
values are bounded by the decoder. Unknown tags, bits, noncanonical integers,
truncation and trailing bytes are rejected.

Messages contain `f64 t`, then their tag: load0, launch1, input2, environment3,
response4, data5, tick6. Input tags are pointer0, wheel1, gesture2, key3, text4,
clipboard5, select-all6, assist8, back9, deep-link10, history-back11, native swipe12,
drop13 and assist-cursor14. Old drop7 is reserved. Assist-cursor carries an optional
actual semantics identity and does not perform a keyboard focus action.

| Output tag | Payload |
|---|---|
| 0 none | no fields |
| 1 load-result | hash, success/failure and diagnostics |
| 2 tick | optional frame, requests, input results, schedule, diagnostics, optional complete semantics diff |
| 3 rejected | decoding reason |
| 4 media | optional renderer-only frame, without replayed requests, input results or Core schedule |

A frame carries device-pixel dimensions and damage rectangles; pixels remain in
the output pixel buffer. Each input result carries its actual consumed,
text-input and native-drag-ready flags. Semantics include ordered relationships,
custom action names and labels, protected-value scrubbing, name/description
provenance, bounds, keyboard focus and task-ordered live announcements. Text-input
sessions also carry their actual runtime target. The existing text/IME session
continues to own input routing.

[`semantics.js`](semantics.js) projects this tree onto ARIA nodes and associates
it with the real existing text input. Core-projected focus is guarded against
feedback. Browser DOM focus is observable; a screen reader's virtual cursor is
not universally observable, and no missing platform event is invented.

[`media.js`](media.js) obtains the actual source, validates bounded metadata
through the shared Rust admission ABI, then creates its decoder. Original source
windows and canonical metadata prefixes are distinct. Decoded frames cross only
the renderer media ABI, guarded by live resource leases and source generations;
stale pixels, bitmaps or play promises cannot replay old Core outputs. The shared
admission implementation is [`desen-shell`](../../desen-shell/src/media_admission.rs).

The complete cross-language examples are generated by Rust into
[`tests/fixtures.json`](tests/fixtures.json). After a deliberate protocol change:

```sh
DESEN_UPDATE_FIXTURES=1 cargo test --offline --locked -p desen-shell-web --lib \
  wire::tests::web_fixtures_match_the_rust_encoding -- --exact
node crates/desen-shell-web/web/tests/wire.test.mjs
```

Run the normal Rust wire suite again without the update variable. Generated
fixtures, unit checks, real Wasm, browser/assistive-technology checks and native
platform acceptance are separate evidence; one does not imply the others.
