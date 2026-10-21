# Install Desen

The standalone **Rust CLI** includes the command and its browser runtime. Desen is in development; active product versions start with **0.** until an official major release is explicitly requested. The current source prepares distribution **0.1.0-dev.17**, with CLI product version **0.1.0**. Using the standalone CLI requires no Node, npm, Python or Rust toolchain.

## Standalone installer

After the selected development archive has been prepared and activated by its maintainer, download the installer and select its version explicitly. Source preparation alone does not make an archive publicly available; verify the published manifest for your platform first.

```sh
curl --fail --show-error --silent https://desen.run/install.sh -o /tmp/desen-install.sh
sh /tmp/desen-install.sh --version 0.1.0-dev.17
```

The installer verifies the archive checksum, installs the CLI and runtime under `~/.local`, and links `~/.local/bin/desen`. If that directory is outside your shell's PATH, add it for the current terminal:

```sh
export PATH="$HOME/.local/bin:$PATH"
desen --version
```

`desen --version` reports the CLI product version, such as `desen 0.1.0`. `desen --engine-version` reports the separate language/runtime compatibility revision, such as `desen-engine 1.0.0`; that compatibility number does not announce an official product release. The `dev.17` suffix identifies this development delivery. Keep the PATH setting in your shell configuration if you want it in new terminals.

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

For a development environment that already has Node 22 or newer, after a matching package has been made available on the development channel:

```sh
npm install --global desen@dev
```

npm is an optional adapter and browser SDK; the Rust CLI also runs without Node or npm. Select a published npm version explicitly when you need a matching browser runtime. The standalone release above and the npm channel are published separately.

Continue with [Workflow](https://desen.run/docs/workflow) to connect a build and receive design updates.
