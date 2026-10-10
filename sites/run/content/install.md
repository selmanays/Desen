# Install Desen

The standalone **Rust CLI** runs without Node, npm, Python or a Rust toolchain. Release **1.0.0-beta.9** includes Apple Silicon macOS and x64 GNU/Linux in one manifest.

## Shell installer

Download the installer, then install the current beta:

```sh
curl --fail --show-error --silent https://desen.run/install.sh -o /tmp/desen-install.sh
sh /tmp/desen-install.sh --version 1.0.0-beta.9
```

The installer checks the archive against the release checksum. Its default location is `~/.local`; the command is linked at `~/.local/bin/desen`. Add that directory to your PATH if your shell does not already include it.

```sh
export PATH="$HOME/.local/bin:$PATH"
desen --version
```

## Run a published design

In an empty working directory, pull a package using its published owner and name:

```sh
desen pull owner/name
desen run
```

Open the local address printed by the command. The package and its binding file are read again when you reload the page.

## Optional npm channel

The currently published npm release is **1.0.0-beta.7** and requires Node 22 or newer. It is separate from the standalone beta9 release:

```sh
npm install --global desen@1.0.0-beta.7
```

The published beta7 package carries an older browser runtime. The new Markdown, secure-entry masking and reactive-clock behavior are available in standalone beta9. The beta9 native adapter and browser SDK are prepared in source and have not been uploaded to npm. To embed the published older browser SDK, install `desen@1.0.0-beta.7` in that application's dependencies.

Continue with the Workflow tab above.
