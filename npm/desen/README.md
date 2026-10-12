# Desen: optional npm adapter and browser SDK

The main developer tool is the [standalone Rust CLI](../../tools/distribution/README.md).
It supports `pull`, `register`, `run`, `check` and `fmt` without Node or npm.

This npm package remains an optional installation channel and browser SDK:

```sh
npm install --global desen@beta
# or, for the browser SDK in an application:
npm install desen@beta
```

The published npm release is `1.0.0-beta.7` and contains an older browser
runtime. New Markdown, secure-entry masking and reactive-clock behavior are
available in standalone `1.0.0-beta.12`. This source prepares the beta12 native
adapter and browser SDK; they have not been uploaded to npm. Standalone beta12
is live; performance budgets still fail and the full UI acceptance gate is
unfinished.

The npm channel requires Node 22+. The beta12 launcher prepared in this source
calls the same native Rust executable. It uses the bundled matching target,
an explicitly selected `DESEN_BINARY`, or a matching standalone command on PATH.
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

The browser shell is exported from `desen`, and the headless web engine from
`desen/engine`. The npm prerelease suffix identifies the distribution release;
`desen --version` reports the actual engine version.

From the source repository, `sh npm/desen/release.sh` builds, tests and writes a
local tarball under `target/npm-release/`. It also prepares the standalone release
under `target/cli-release/`. Uploading to npm or deploying the public server is a
separate step. A package prepared locally is not a published npm release.
