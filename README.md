# Desen

Desen lets designers build working interfaces as `.dsn` design packages. **Desen App** is the editor and an ordinary design that proves this architecture by opening and editing its own package.

| Source | Responsibility |
| --- | --- |
| [`app/`](app/README.md) | App design, launchers, product docs and acceptance tests |
| `crates/` | Reusable language, engine, rendering, platform shells and CLI |
| [`docs/`](docs/language/README.md) | Language spec and shared system architecture |
| `tools/`, `scripts/`, `trials/` | Development tools, shared checks and integration trials |

This remains one Git repository. The app uses the general engine model; normal product builds do not include the app's source or tests. Commercial services and licensing are separate decisions.

The developer commands `desen pull`, `register` and `run` are native Rust operations. Standalone installation needs neither Node nor npm; the npm package remains an optional adapter and browser SDK. See [CLI distribution](tools/distribution/README.md).

Saved designer projects contain `desen.package/` and sibling `history/`. The app’s own saved project is `app/project/`; select that folder through Open project. Developer pulls contain source and bindings, without designer history.

Run from the repository root: `sh app/scripts/web.sh` (port 8000), or `sh app/scripts/macos.sh`. Shared gate: `sh scripts/check.sh`. Read [AGENTS.md](AGENTS.md) before changing the project.
