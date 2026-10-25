# Desen: optional npm adapter and browser SDK

The main developer tool is the [standalone Rust CLI](../../tools/distribution/README.md).
It supports `pull`, `register`, `run`, `check` and `fmt` without Node or npm.

This npm package remains an optional installation channel and browser SDK:

```sh
npm install --global desen@dev
# or, for the browser SDK in an application:
npm install desen@dev
```

The package includes the native adapter and browser SDK from the same distribution
release. Touch input supports tap, pan and pinch; text entry uses the engine's
confirmed text session.

These are preparation examples for the development channel; this repository has
not announced an official public release. Product versions remain `0.x.y` until
the founder explicitly authorizes a stable release. The current source package
is `0.3.0-dev.1`, matching the native CLI's `0.3.0` base version; older local
package receipts do not verify these new bytes.

All agents follow the [versioning standard](../../docs/versioning.md). The examples
above apply only after a separately authorized upload has made this development
channel available; a locally prepared tarball does not update npm.

## Text editing

Text editing and selection are capabilities of an ordinary Thing, rather than a
separate Input component. The engine draws its caret and touch selection handles
from the shaped text geometry. Shell keyboard, IME and clipboard adapters carry
text operations to the same engine model.

## Native CLI adapter

The packaged native target is Apple Silicon macOS. Linux uses a matching
standalone CLI, selected through `DESEN_BINARY` or PATH. The browser SDK is
independent of the bundled native target.

The npm channel requires Node 22+. The launcher prepared in this source calls
the same native Rust executable. It uses the bundled matching target, an
explicitly selected `DESEN_BINARY`, or a matching standalone command on PATH.
It performs no post-install download and contains no JavaScript distribution or
server logic.
An unavailable target reports that a standalone release is required.

```sh
desen pull owner/name
desen run
```

The first pull verifies source integrity and writes `desen.package/` with sibling
`bindings.json` in the developer repository. No backend setup is required to
preview the design. `run` uses its own installed web runtime and prints a
loopback address; source and bindings are reread when the page reloads.

```sh
desen check --bindings bindings.json
DESEN_REGISTRY_TOKEN=... desen register
desen pull
```

Fill the binding endpoints before registering the build. Registered updates
preserve the exact binding bytes and reject locally changed source. Use
`--package products/card/desen.package` for another design, `--bindings file`
for another binding file, or `--registry url` for a custom publication service.
The registry default is `https://desen.run/`; local trials use loopback HTTP.
The editor's hosting address is independent of the publication service.

## Browser SDK

The browser shell is exported from `desen`, and the headless web engine from
`desen/engine`. The npm prerelease suffix identifies the distribution release;
`desen --version` reports the Cargo product version. `desen --engine-version`
reports the separate language/runtime compatibility revision.

The canonical browser runtime contains `index.html`, `desen.js`,
`engine.js`, `worker-engine.js`, `worker.js`, `keys.js`,
`wire.js`, `http.js`, `store.js`, `navigation.js`, `file-save.js`, `release.js` and
`desen_shell_web.wasm`. The SDK and the browser runtime served by the CLI must carry the same bytes.
Binary wire format version 4 carries the engine protocol. Keep its JavaScript
modules and Wasm together; the wire version is separate from the engine version
and the C ABI export names.

From the source repository, `sh npm/desen/release.sh` builds, tests and writes a
local tarball under `target/npm-release/`. It also prepares the standalone release
under `tools/distribution/storage/`. Uploading to npm or deploying the public server is a
separate step. A package prepared locally is not a published npm release.
