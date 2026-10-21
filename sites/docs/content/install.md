# Install Desen

The standalone **Rust CLI** includes the command and its browser runtime. Release **1.0.0-beta.17** is verified on Apple Silicon macOS and x64 GNU/Linux. Using it requires no Node, npm, Python or Rust toolchain.

## Standalone installer

Download the installer, then select the release explicitly:

```sh
curl --fail --show-error --silent https://desen.run/install.sh -o /tmp/desen-install.sh
sh /tmp/desen-install.sh --version 1.0.0-beta.17
```

The installer verifies the archive checksum, installs the CLI and runtime under `~/.local`, and links `~/.local/bin/desen`. If that directory is outside your shell's PATH, add it for the current terminal:

```sh
export PATH="$HOME/.local/bin:$PATH"
desen --version
```

The command reports the engine version, currently `desen 1.0.0`. The beta suffix identifies the distribution release. Keep the PATH setting in your shell configuration if you want it in new terminals.

## Pull and run

Start in your development repository, outside the package source folder. Use the pull command copied from the designer's publication:

```sh
desen pull owner/name
desen check
desen run
```

The first pull writes `desen.package/` and a sibling `bindings.json` skeleton. It does not require a registered build. `owner/name` is a placeholder for the designer's published identity.

Open the local address printed by `desen run`, normally `http://127.0.0.1:8000/`. The CLI serves the design with its installed browser runtime. If the design calls backend contracts, complete and validate the bindings first; [Bindings](https://desen.run/docs/bindings) shows an example.

For several designs in one repository, choose a distinct source folder:

```sh
desen pull owner/name --package product/desen.package
desen run --package product/desen.package
```

The default binding file is beside the selected package. Use `--bindings` when your project stores it elsewhere. If port 8000 is already in use, select an available port with `desen run --port 8001`.

## Optional npm channel

For a development environment that already has Node 22 or newer:

```sh
npm install --global desen@beta
```

npm is an optional adapter and browser SDK; the Rust CLI also runs without Node or npm. Select a published npm version explicitly when you need a matching browser runtime. The standalone release above and the npm channel are published separately.

Continue with [Workflow](https://desen.run/docs/workflow) to connect a build and receive design updates.
