# Desen App

Desen App is the designer-facing editor built as an ordinary Desen design. This directory is an independent application repository: its published interface, backend, workspace, tests and documentation live together. A designer must be able to build this editor, or a better product, using the same editor.

| Source | Responsibility |
| --- | --- |
| `desen.package/`, `bindings.json` | Published interface and developer-owned connections |
| `src/`, `Cargo.toml`, `Cargo.lock` | Account/project backend and its own Cargo workspace |
| `tests/`, `tests/acceptance/` | Backend and App acceptance tests, including consumer CLI tests |
| `scripts/` | App setup, launch and check workflows with their small local prerequisites |
| [`tools/`](tools/README.md) | Specialist App tooling, including the generated property catalogue |
| `desen-source.lock.json`, `scripts/bootstrap-sdk.py` | Requested SDK pin and offline installer |
| `.desen/` | Installed immutable SDK and local provenance; excluded from Git |
| `storage/`, `.private/`, `.local/` | App-owned data, secrets and local development services; excluded from Git |
| `target/` | This application's regenerable build output |
| [`docs/`](docs/README.md) | Turkish App knowledge vault |

The editable App design and durable history belong to its account backend in `storage/`. Edit through the running App, use real Save now and Publish, then normal `desen pull` into this consumer repository. The consumer contains no designer history and is not a second authoring copy. Folder import creates a new account project; history-preserving migration is separate.

## Set up and check

Run from this directory. The SDK archive is an existing local delivery; installation needs no parent Desen checkout or download:

```sh
DESEN_SDK_ARCHIVE=/absolute/path/desen-source-sdk-CONTENT_HASH.tar.gz python3 -B scripts/bootstrap-sdk.py
sh scripts/check.sh
```

The lock identifies the archive by hash, byte count and file inventory. `desen-source.json` records installation; `.desen/sdk` is the installer-managed documentation/tool alias. Cargo pins the actual content-addressed source path. Use `python3 -B scripts/bootstrap-sdk.py --verify` to check installation; do not dump the large lock or edit installed SDK files. A shared feature is fixed upstream and consumed through a new verified pin.

The App gate checks its own backend, Python helpers, generated property catalogue and release acceptance tests. It builds the pinned CLI into its own `target/` and gives consumer tests `DESEN_CLI`; the framework gate does not include these tests. Its full independent gate and normal release runtime passed locally again on 22 October 2026; the [dated App result](docs/deployment.md#22-ekim-mimari-denetim-kapanışı) records the current source pin and runtime verification separately from earlier checks and human acceptance.

## Run

```sh
sh scripts/web.sh
sh scripts/macos.sh
```

The web launcher exposes App, account API and its local development registry on port 8000. The native editor uses the same services. Reuse the active 8000 server for manual checks. Try demo uses the shared editor template with an in-memory document. See [accounts](docs/accounts.md) and [human checks](docs/human-run.md).

App data defaults to `storage/`; the authoring cookie jar belongs in `.private/authoring-cookie.jar`. Its development registry/token live in `.local/registry/storage/` and `.local/registry/.private/registry-token`; CLI delivery lives in `.local/distribution/storage/`. `DESEN_APP_STORAGE_ROOT`, `DESEN_REGISTRY_STORAGE_ROOT`, `DESEN_DISTRIBUTION_STORAGE_ROOT` and `DESEN_REGISTRY_TOKEN_FILE` explicitly select other owned services. Defaults never discover a parent checkout or sibling application. Shared-host portfolio orchestration is external and receives explicit roots/profiles.

Installed framework reference: [upstream workspace snapshot](.desen/sdk/AGENTS.md), [language](.desen/sdk/docs/language/README.md), [current scope](.desen/sdk/docs/engine-scope.md). They describe this SDK pin; do not edit them as a second spec. This repository's own AGENTS.md governs local commands; upstream workspace commands are contextual snapshots. Existing `desen/playground` identities and compatibility test names remain. Licensing, public deployment, npm upload and separate Git repository publication are separate decisions.
