# Install Desen

The standalone **Rust CLI** runs without Node, npm, Python or a Rust toolchain. Release **1.0.0-beta.11** includes Apple Silicon macOS and x64 GNU/Linux.

## Standalone installer

```sh
curl --fail --show-error --silent https://desen.run/install.sh -o /tmp/desen-install.sh
sh /tmp/desen-install.sh --version 1.0.0-beta.11
```

The installer verifies the archive checksum. It installs to `~/.local` and links the command at `~/.local/bin/desen`. If that directory is outside your shell's PATH, add it:

```sh
export PATH="$HOME/.local/bin:$PATH"
desen --version
```

## Run a published design

In an empty working directory, use the command copied from the designer's publication:

```sh
desen pull owner/name
desen run
```

Open the local address printed by `desen run`. Connect the design's contracts to your own backend in `bindings.json`.

## Optional npm channel

If your development environment already uses Node 22 or newer, npm can install the command:

```sh
npm install --global desen@beta
```

The npm beta channel is currently **1.0.0-beta.7**. It contains an older runtime; the current standalone runtime is beta11. npm is optional. The browser SDK is also available from the npm package when embedding a design in a JavaScript application.

Continue with Workflow to connect and update a published design.
