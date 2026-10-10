# Desen

The Desen engine and developer CLI, with no runtime package dependencies. The
checker and formatter use the Rust core compiled to WebAssembly. Node 22 or later
is required.

The current preview is installed with `npm install desen@beta`. Its prerelease
suffix identifies the npm release; `desen --version` reports the bundled engine
version. Publication uses the `beta` tag until a stable release is approved.

Set `DESEN_REGISTRY` to your publication service's HTTPS URL. Local development
uses `http://127.0.0.1:8000/`.

```sh
desen pull owner/name
```

The first pull verifies the archive hash, package identity, version and engine,
then writes `desen/name.desen/` and `desen/bindings.json`. Fill the binding endpoints
in that JSON file. The published source belongs to the designer.

```sh
desen check --bindings desen/bindings.json
DESEN_REGISTRY_TOKEN=... desen register
desen pull
```

Registration stores the exact binding bytes and the engine version for this app
build. Later pulls select the newest compatible release. A newer publication
that needs another binding keeps the previous release available. Existing
bindings are preserved byte for byte. Modified source and extra package files
stop an update; the previous package remains recoverable if installation fails.
Each app build can pass its own `--bindings path/to/bindings.json`.

`desen check`, `desen fmt` and `desen --version` run locally. The browser shell is
exported from `desen`; the headless browser engine is exported from `desen/engine`.

From the source repository, `sh npm/desen/release.sh` builds, tests and writes a
local npm tarball under `target/npm-release/`. It does not upload the package.
The native CLI currently provides `check`, `fmt` and `serve`; remote distribution
commands use this npm CLI.
