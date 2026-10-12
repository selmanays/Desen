# Standalone Desen CLI

`desen pull`, `register`, `run`, `check` and `fmt` are native Rust commands. The
standalone installation requires neither Node, npm, Python nor a Rust toolchain.
The installer uses operating-system shell, curl, tar and SHA-256 tools.

## Prepare the release

From this source repository:

```sh
sh tools/distribution/build.sh
```

`tools/distribution/VERSION` selects the distribution release. The prepared
`target/cli-release/` contains `install.sh` and immutable
`releases/<version>/` archives, manifests and checksums. A release contains the
native `bin/desen`, its `web/` runtime and release metadata. Build tools belong to
the source repository; developers installing the archive do not need them.

The public standalone release is `1.0.0-beta.12`. It is a controlled beta:
performance budgets still fail and the complete UI acceptance gate is unfinished.
Deployment does not imply those checks passed. The distribution contains
`aarch64-apple-darwin` and `x86_64-unknown-linux-gnu` archives in one manifest. Each archive is packaged on
its native platform and contains the same browser runtime. HTTPS commands use
the operating system's libcurl provider. Other targets need their own verified
archive before they are available.

## Serve and install

Give the registry `--cli-releases /path/to/cli-release`. The HTTPS reverse proxy
serves the installer and versioned files through the registry's existing routes.
`desen.run` serves the public distribution over HTTPS:

```sh
curl --fail --show-error --silent https://desen.run/install.sh -o /tmp/desen-install.sh
sh /tmp/desen-install.sh --version 1.0.0-beta.12
```

The installer verifies the selected target and checksum, installs under
`$HOME/.local/lib/desen/<version>/<target>/`, and links `$HOME/.local/bin/desen`.
It leaves existing shell configuration untouched. Add `$HOME/.local/bin` to PATH
if needed. `--prefix /absolute/path` chooses another installation prefix.

A local server on port 8000 can verify the identical flow with
`--server http://127.0.0.1:8000`. HTTP is accepted only for loopback addresses;
public servers use HTTPS.

## Use in a developer repository

```sh
desen pull owner/name
desen run
```

`pull` writes `desen.package/` and sibling `bindings.json`. The designer's copied
command supplies `--registry` for a custom or local publication service. Without
it, `DESEN_REGISTRY` takes precedence over the public `https://desen.run/` default.

After connecting backend endpoints:

```sh
desen check --bindings bindings.json
DESEN_REGISTRY_TOKEN=... desen register
desen pull
```

`run` serves the selected design using its own installed browser engine on
loopback port 8000. Open the printed address. `--package`, `--bindings` and
`--port` select explicit alternatives. `DESEN_WEB_ROOT` is an explicit runtime
asset override for source development, without a repository or App fallback.

Behind an HTTPS reverse proxy, select the public origin explicitly:

```sh
desen run --origin https://preview.example --port 8000
```

The listener stays on loopback. The proxy must preserve the public `Host`;
requests with another `Host` or `Origin` are rejected. The origin accepts HTTPS
or loopback HTTP, without credentials, a path, query or fragment. Scheme and
host case, default ports and IPv6 addresses are normalized. Forwarding headers
cannot override the selected origin. The served bindings are browser-visible
configuration and must not contain operator secrets.
With an explicit origin, ordinary top-level GET navigation from another site
is allowed; cross-site iframe and subresource requests remain denied.

The [optional npm package source](../../npm/desen/README.md) prepares a beta12
adapter for these same native commands and separately exports the browser SDK.
The published npm release remains `1.0.0-beta.7`; this stage does not upload a
new npm package. It contains an older browser runtime; the new Markdown,
secure-entry masking and reactive-clock behavior are available in the beta12
standalone release. Its optional npm adapter and browser SDK are prepared in
source; they have not been uploaded to npm.
The source adapter contains no second implementation of pulling, registration
or serving.
