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

This stage verifies `aarch64-apple-darwin` on macOS. A target is available only
when its archive is built, tested and listed in the manifest. No Linux or Windows
release is claimed by the current macOS build.

## Serve and install

Give the registry `--cli-releases /path/to/cli-release`. The HTTPS reverse proxy
serves the installer and versioned files through the registry's existing routes.
`desen.run` is the planned public distribution address; a public server has not
yet been provisioned. After deployment the installation is:

```sh
curl --fail --show-error --silent https://desen.run/install.sh -o /tmp/desen-install.sh
sh /tmp/desen-install.sh --version 1.0.0-beta.8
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

The [optional npm package](../../npm/desen/README.md) invokes these same native
commands and separately exports the browser SDK. It contains no second
implementation of pulling, registration or serving.
