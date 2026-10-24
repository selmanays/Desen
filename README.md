# Desen

Desen is an executable interface design system. Designers own the interface source of App projects; developers connect its contracts to a backend. A developer can also start without the App and generate designs with an agent in their IDE: `desen api` and `desen mcp` work in memory on files the client supplies, or with `--package` open that folder with the work scope and save the verified change set back into it, writing only the files it changes (starting a new package from the IDE is still open). IDE and App are to share one general authoring pipeline ([decision](docs/decisions/shared-agent-pipeline.md), implemented in stages). **Desen App**, the editor, is itself an ordinary Desen application and uses the same published package/bindings workflow offered to developers.

| Source | Responsibility |
| --- | --- |
| [`apps/desen-app/`](apps/desen-app/README.md) | Editor consumer package, account/project server, launchers and App tests |
| [`apps/desen-docs/`](apps/desen-docs/README.md), [`apps/desen-run/`](apps/desen-run/README.md) | Developer documentation and publication site consumers |
| [`apps/trials/`](apps/trials/README.md) | Independent integration/proof applications |
| `crates/` | Reusable language, engine, rendering, platform shells, CLI and store |
| [`docs/`](docs/README.md) | Core knowledge vault: rules, scope, decisions and task/source/test map |
| `services/registry/` | Shared package publication and distribution |
| [`scripts/`](scripts/README.md) | Repository setup, framework gate and separate maintenance workflows |
| [`tools/`](tools/README.md) | Specialist development tools, generators and distribution tooling |
| [`npm/desen/`](npm/desen/README.md) | Optional npm adapter and browser SDK |

Editable account projects and durable designer history belong to the App backend's `apps/desen-app/storage/`. Shared registry data belongs to `services/registry/storage/`; CLI deliveries belong to `tools/distribution/storage/`. A saved project has `desen.package/` beside `history/`; Publish and normal pull produce the application repo's `desen.package/` and separate `bindings.json`, without designer history. Each service owns its data beside its source. `target/` holds regenerable builds and `artifacts/` preserves proof. The data has been moved from the earlier temporary root `storage/` layout and verified; see [ownership](docs/decisions/source-and-knowledge-architecture.md) and [migration evidence](apps/desen-app/docs/deployment.md).

Standalone `desen pull`, `register` and `run` are native Rust commands and need neither Node nor npm. See [CLI distribution](tools/distribution/README.md). This remains one Git repository; licensing and repository extraction are separate decisions.

Applications own their workspaces, dependency locks and build output. They install a pinned SDK where source development needs it; ordinary Desen package consumers use the installed CLI. An application must work without its parent checkout. See the [App's own setup and checks](apps/desen-app/README.md). Optional [portfolio development](tools/development/README.md) is an external tool given explicit application roots, rather than an App startup mode.

## Development prerequisites and checks

The full framework gate requires Python 3.11+, Node.js 22+, and Rustup with the Rust version, `rustfmt`, `clippy` and all three targets declared in [`rust-toolchain.toml`](rust-toolchain.toml): WebAssembly, iOS simulator and iOS device. These are development requirements; the standalone native CLI does not need them. Provision missing tools separately before running the gate. Native Apple applications and live platform checks also require the appropriate Xcode developer tools and accepted license.

Rust's commands must be on the current shell's PATH. If Rustup is already installed in its default location, `. "$HOME/.cargo/env"` activates that installation for this shell without editing its profile. From this repository root:

```sh
python3 -B scripts/preflight.py
sh scripts/check.sh
```

Preflight only inspects installed tools, components and targets. The gate sets `RUSTUP_AUTO_INSTALL=0` and stops before generators or builds if prerequisites are missing; it never installs them. See [the test guide](docs/tests.md) for scope and platform evidence limits.

Application checks belong to each application. Documentation, ownership and shared maintenance changes also require `sh scripts/check-maintenance.sh`, a separate monorepo maintenance gate. Its Python/link checks need Python 3.11+ but no installed application SDK; SDK file links are checked against their versioned lock inventories, with unavailable heading/line checks reported separately. Agents must follow the [mandatory Obsidian workflow](docs/documentation.md#zorunlu-agent-iş-akışı) on every session and user message. Read [AGENTS.md](AGENTS.md) before changing the project; use [the source map](docs/source-map.md) to find the relevant rule, code and check. Direct independence, separate gates and normal release runtime were verified locally on 21 October 2026; [the dated result](docs/decisions/source-and-knowledge-architecture.md#21-ekim-2026-yerel-doğrulama) records their evidence and limits.
