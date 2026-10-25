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
`tools/distribution/storage/` (or `$DESEN_DISTRIBUTION_STORAGE_ROOT`, with an optional explicit output argument) contains `install.sh` and immutable
`releases/<version>/` archives, manifests and checksums. A release contains the
native `bin/desen`, its `web/` runtime and release metadata. Build tools belong to
the source repository; developers installing the archive do not need them.

Desen remains in development: product versions start with `0.` until the founder
explicitly authorizes a stable release. The source distribution is
`0.4.0-dev.1`; it is a local preparation target, not a claim of public availability.
Its base version matches `desen --version`, the Cargo product version (`0.4.0`), while
`desen --engine-version` reports the independent language/runtime compatibility
revision. Compatibility, archive-format and protocol revisions do not announce
a stable product release. Older locally prepared archives retain their original
identity and do not verify this new development release.

The [versioning standard](../../docs/versioning.md) governs all agents and active
Desen-owned product metadata. Original evidence remains preserved by hash;
human-facing historical labels may be normalized only through the explicitly
authorized operator migration and its provenance catalog.

The [historical development-delivery catalog](release-records/0.1.0-dev.8.json)
records the normalized `0.1.0-dev.8` label and the original verified hashes. Its
original files remain in the distribution owner's private recovery backup. This
catalog entry is not a new build or an installable reissue.

The source release is selected by `tools/distribution/VERSION`. Public activation
and human acceptance require their own dated receipts; a prepared source archive
does not prove either. Archives are prepared and verified per target. The current
source target is `aarch64-apple-darwin`; preparation and verification of
`0.4.0-dev.1` require their own receipts. A `x86_64-unknown-linux-gnu` archive needs its own build, checksum and
verification receipt for this exact delivery before it may appear in its manifest.
Older Linux verification does not verify these new bytes. Each target contains
the matching browser runtime. HTTPS commands use the operating system's libcurl
provider. Other targets likewise require their own verified archive.

## Serve and install

Give the registry `--cli-releases /path/to/cli-release`. The HTTPS reverse proxy
serves the installer and versioned files through the registry's existing routes.
After separately approved public activation, the installation command is:

```sh
curl --fail --show-error --silent https://desen.run/install.sh -o /tmp/desen-install.sh
sh /tmp/desen-install.sh --version 0.4.0-dev.1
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

The example selects an explicit distribution release; verify its published
manifest before installation. The [optional npm package source](../../npm/desen/README.md)
uses its own `package.json` version for the adapter and browser SDK. Source,
prepared archives and published channels have separate states. The source adapter contains no second implementation of
pulling, registration or serving.
