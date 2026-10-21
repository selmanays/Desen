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
| `desen_wire_version() → 4` | |

Pointers move when memory grows; the worker re-reads them after every call.

## Wire format, version 4

Every buffer starts with the version byte `0x04`. Little-endian throughout.

- `u8`, `bool` (0 or 1), `u16`; `f32`, `f64` (IEEE 754).
- `varint`: unsigned LEB128, shortest form, at most 64 bits. `u32` and `u64` fields,
  lengths and counts use it.
- `bytes`/`string`: varint length + bytes (strings are UTF-8). `bytes32`: 32 raw bytes.
- `option<T>`: `0` or `1` + `T`. `list<T>`: varint count + items.
- An enum is one byte: its declaration index in `desen-frame` (the same order as the
  arrays in `wire.js`).
- `Point` = f32 x, y. `Rect` = f32 x, y, width, height. `TextRange` = varint start, end.
- `Modifiers` = one byte: shift 1, alt 2, ctrl 4, cmd 8.
- `buttons` = one byte: bit `code` per pressed `PointerButton` (a set).
- `File` = varint ref, string name, string type, varint size, option<bytes>.

### Messages (page → module)

`f64 t`, then a tag and its fields:

| Tag | Message | Fields |
|---|---|---|
| 0 | load | bytes archive, option<bytes32> hash, option<bytes> bindings |
| 1 | launch | varint seed, EnvironmentValues, list<(bytes32, bytes)> storage, option<string> deep-link, list<Cursor> |
| 2 | input | varint id, Input |
| 3 | environment | varint presence mask, then each present field in EnvironmentValues order |
| 4 | response | varint request, part: 0 head (u16 status, list<(string, string)>), 1 chunk (bytes), 2 progress (f64), 3 end, 4 error (NetworkFailure) |
| 5 | data | varint request, part: 0 update (Value), 1 end (Value), 2 error (DataErrorKind, string), 3 cancelled |
| 6 | tick | — |

EnvironmentValues, in order: viewport (f64 width, height, safe-area top, right, bottom,
left), f64 density, PointerKind, bool touch, hover, keyboard, Modality, Os, Shell,
ColorScheme, string locale, Direction, string time-zone, bool reduced-motion,
reduced-transparency, Contrast, f64 text-scale, bool window-focused, fullscreen,
option<f64> multi-click, option<(f64 delay, f64 interval)> key-repeat,
option<f64> caret-blink, option<f64> scroll-line, bool suspended,
option<list<ClipboardFormat>>, permissions (3 × Permission). In an update, bit `i`
of the mask marks field `i`; an optional field carries its `option<T>`.

Input tags: 0 pointer (PointerPhase, varint pointer, PointerType, option<PointerButton>,
buttons, Point, f32 pressure, Modifiers); 1 wheel (Point position, Point delta,
WheelUnit, Modifiers, WheelSource, option<GesturePhase>, bool momentum); 2 gesture
(GestureKind, GesturePhase, f32 scale, f32 angle, Point); 3 key (KeyPhase, string key,
string physical, option<string> text, bool repeat, Modifiers, option<(option<string> text,
list<File> files)> clipboard — the pasted content on a mod+v down, 09 §4.4 item 6); 4 text event (0 insert
string, 1 delete DeleteDirection DeleteUnit, 2 compose string varint cursor,
3 compose-end string, 4 compose-cancel, 5 replace TextRange string, 6 select TextRange);
5 clipboard (ClipboardCommand, option<string>, list<File>); 6 select-all (option<u64> token); 7 drop
(DropPhase, Point, list<File>, option<string>); 8 assist (string node, action 0–7 or
8 + string for invoke); 9 back; 10 deep-link (string).

Value: 0 none, 1 bool, 2 f64, 3 string, 4 list<Value>, 5 list<(string, Value)>,
6 File; at most 256 levels deep.

### Outputs (module → page)

A tag and its fields:

| Tag | Output | Fields |
|---|---|---|
| 0 | none | — |
| 1 | load-result | bytes32 hash, bool ok, option<LoadFailure>, list<Diagnostic> |
| 2 | tick | option<frame>, list<Request>, list<(varint id, bool consumed, bool text-input)>, option<f64> due, bool vsync, list<Diagnostic> |
| 3 | rejected | string reason (the message did not decode) |

`frame` = varint width, height (device px), list<(varint x, y, width, height)> damage:
the pixel buffer holds the rendered frame and the page copies the damaged rectangles.
Diagnostic = string code, Severity, string message, option<string> subject.

Request tags: 0 storage-write (bytes32, bytes), 1 storage-delete (bytes32),
2 clipboard-write (string), 3 clipboard-read (varint id), 4 open-url (string),
5 cursor (Cursor, option<(varint width, height, Point hotspot, bytes straight-alpha
RGBA8)>), 6 edit-menu (EditMenuKind, Point, Rect anchor, list<EditCommand>, u64 token),
7 edit-menu-close, 8 text-input (TextInputPhase, Rect caret, string value, TextRange
selection, option<TextRange> preedit, TextInputType, string keyboard-type,
option<string> autocomplete, flags byte: secure 1, readonly 2, editable 4, reset 8),
9 window (varint id, option<string> title, option<bool> fullscreen), 10 request-cancel
(varint), 11 file-open (varint id, bool multiple, list<string>), 12 file-save (varint id,
string name, option<bytes>, option<string> url), 13 http-cancel (varint),
14 image-fetch (varint id, string url), 15 http (below), 16 directory-open (varint id).

An http request (spec 09 §5.4): varint id, HttpMethod (get, post, put, patch, delete),
string url, list<(string name, string value)> headers, option<body>, list<(string slot,
string header, string format)> credentials, bool cookies, option<HttpStream> stream (sse,
ndjson, websocket), varint timeout (ms until the head). A body is 0 + bytes, or 1 +
list<Part> for multipart; a Part is string name, option<string> filename, string type,
then 0 + bytes or 1 + File.
