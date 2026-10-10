# Desen

The Desen engine and developer CLI, with no runtime package dependencies. The
checker and formatter use the Rust core compiled to WebAssembly. Node 22 or later
is required.

Install the command once with `npm install --global desen@beta`. This makes
`desen` available directly in the terminal. The browser SDK can separately be
added to an application with `npm install desen@beta`. Its prerelease
suffix identifies the npm release; `desen --version` reports the bundled engine
version. Publication uses the `beta` tag until a stable release is approved.

After publishing, Desen App shows a command the designer can copy and send to
the developer. Run that single command from the developer repository:

```sh
desen pull owner/name
```

No binding setup or build registration is required for the first pull. It
verifies the archive hash, package identity, version and engine,
then writes `desen.package/` and its sibling `bindings.json` directly in the repository root. Start the pulled design:

```sh
desen run
```

Open the HTTP address printed in the terminal. The command finds the same
package as `check`, serves the installed npm web engine on loopback port 8000,
and reads its sibling `bindings.json` when present. Use `--port 3000` if
another application occupies port 8000; `--package dir` selects a package
explicitly and `--bindings file` selects another binding file. Source and
bindings are read again when the page reloads. The developer repository is
not exposed as a static directory and no source files are generated or changed.

The initial design can render before endpoints are connected. Fill the binding
endpoints in that JSON file to run backend actions. Missing connections remain
engine diagnostics; the CLI never chooses an API address. The published source
belongs to the designer.

```sh
desen check --bindings bindings.json
DESEN_REGISTRY_TOKEN=... desen register --registry https://registry.example.com/
desen pull --registry https://registry.example.com/
```

`--registry` takes precedence over `DESEN_REGISTRY`; without either, the publication service is `https://desen.run/`. The editor web site is independent. The environment variable
remains available for build automation. Local development may use loopback
HTTP; a command containing `127.0.0.1` reaches only the machine running it.
The command selects the newest publication for a first pull, and the newest
compatible release for an existing registered build; it does not pin a version.

For another design in the same repository, choose its source folder explicitly:

```sh
desen pull owner/another --package products/another/desen.package
desen register --package products/another/desen.package
desen run --package products/another/desen.package
```

Each selected folder uses its own adjacent `bindings.json`. Existing nested
folders from earlier CLI versions are updated in place. A different identity
at the selected destination stops the pull without replacing existing
files. Duplicate copies require an explicit `--package` selection.

Run updates from the repository root. An update cannot replace the terminal's
working directory or one of its parents; select the source with `--package`
from outside it. Reading a package and pulling unchanged files still work there.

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
The native CLI currently provides `check`, `fmt` and the static-file `serve`
utility. Remote distribution and `run` use this npm CLI.
