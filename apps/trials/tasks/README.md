# Tasks trial

Tasks is an independent reference application for contract/binding behavior and general editor commands. It owns its package, API, bindings, tests and SDK pin. Its language source includes capabilities beyond the current runtime subset; passing API tests alone does not establish a fully supported interface. See the pinned [engine scope](.desen/sdk/docs/engine-scope.md).

- [`docs/`](docs/README.md): this trial's Turkish Obsidian vault and documentation entry.
- `tasks.desen/`: reference design and contract; the existing directory name is compatible.
- `bindings.json`, `bindings-alt.json`: developer-owned mappings for two API shapes.
- `api/`: standard-library Python backend with in-memory business data.
- `tests/`: this trial's Rust workspace and consumer CLI tests.
- `desen-source.lock.json`, `scripts/bootstrap-sdk.py`: pinned offline SDK installation.

From this repository root:

```sh
DESEN_SDK_ARCHIVE=/absolute/path/desen-source-sdk-CONTENT_HASH.tar.gz python3 -B scripts/bootstrap-sdk.py
DESEN_CLI=/absolute/path/desen sh scripts/check.sh
```

The gate uses the supplied installed CLI, its own Rust tests and API tests. Output belongs to this repository's `target/`; it never discovers or builds a parent checkout. Use `bootstrap-sdk.py --verify` or selected lock metadata instead of printing the large inventory. `.desen/sdk` is a managed alias; installed SDK files stay immutable.

Start the API and the ordinary CLI runtime from separate terminals when testing supported behavior:

```sh
sh scripts/run.sh api
DESEN_CLI=/absolute/path/desen sh scripts/run.sh tasks
```

The API listens on loopback 8787; the UI uses 8000. Stop another active UI server before this run. The API accepts `--shape alt`, `--delay-ms`, and `--fail-list`; use `tasks --alt` for the alternate binding. The unfinished editor/designed stages remain explicitly unavailable.

Backend interchange requires unchanged interface behavior with only the binding changed. No-code authoring requires the same general commands/options for designer and agent. A fixture's existence proves neither claim. This repository has no collection-level parent gate.
