# Working on Desen

A handover for coding agents. Read it fully before you change anything.

## Mandatory Obsidian workflow — every session and user turn

This is a required working procedure for all agents, including Codex and Claude. Tool availability alone does not satisfy it; do not wait for the founder to request Obsidian again.

Before each response or edit, complete this turn with fresh successful calls in order: status/vault identity → vault README or source map → topic search → authoritative note content. Search-result filenames are not a document read. Even when the previous message already loaded the note, execute a new focused read in this turn. If the README/source map itself is the authority, read its relevant section again after search; the initial navigation read does not satisfy that final step. Never report a note reviewed without that successful read.

1. At the start of every session and every new user message, before substantive work or an answer, check the actual Obsidian state with `python3 -B tools/knowledge/obsidian.py <scope> status`. Scopes are `core`, `app`, `docs`, `run`, `tasks`, `release-card`. Recheck on follow-ups; a prior successful turn, `--path` output or registered `open:true` is not current access evidence.
2. When Obsidian is open, use its official CLI or an already connected Obsidian MCP to verify the correct vault, discover the topic, and read the relevant authority. Start from that vault's README/source map, search the topic, then read the current rule/scope/decision before editing. Use `python3 -B tools/knowledge/obsidian.py <scope> search query=<topic>` and `... <scope> read path=<note.md>`. Keep reads focused; re-read the relevant note/section on a follow-up rather than dumping all logs.
3. For every code, configuration, test or documentation change, review the affected notes before editing and keep the owning vault current in the same change. While Obsidian is open, update vault notes through its CLI/MCP, then read them back through Obsidian and inspect the real Git diff and links. Generated documents or atomic bulk transformations may use their normal producer/file tools, with actual Obsidian reads before and after. Source code and entry files outside vaults use normal file tools. A question or change with no documentation impact requires review, not an artificial edit or a duplicate daily log.
4. Direct Markdown access is a fallback when the application is actually closed, not an optional replacement while it is open. If it is open but inaccessible, try the existing CLI/connected MCP and report the actual failure; do not silently relabel it closed or claim Obsidian was used. Continue necessary file work with an explicit unavailable-access note when required, and do not report the Obsidian workflow as verified until real access succeeds. Do not install a plugin or change global settings without the applicable approval.
5. Before finishing, read updated notes through Obsidian, check links/the appropriate maintenance gate, and give one short documentation receipt: consulted/updated note paths plus `Obsidian: CLI`, `MCP`, or the actual fallback reason. Never infer model compliance from a successful tool setup or claim an unperformed read/write. An ongoing chat that loaded older instructions must explicitly re-read its applicable AGENTS.md; fresh chats use their normal instruction-file loading.

Applications use their own `docs/` vault and local AGENTS.md. Their native CLI workflow is self-contained and must not depend on this monorepo wrapper or an installed SDK's snapshot of these instructions. The full current policy is [the documentation standard](docs/documentation.md#zorunlu-agent-iş-akışı).

## Product and source boundaries

**Desen** is the reusable language and execution infrastructure. **Desen App** (formerly Playground) is the designer-facing editor built with it. A designer must be able to create that editor, or a better product, inside the app; an agent does the same through the general authoring pipeline (API/CLI), never through the App UI. IDE and App must share one agent pipeline ([decision](docs/decisions/shared-agent-pipeline.md); implemented in stages).

Start with [the knowledge map](docs/README.md) and [the task/source/test map](docs/source-map.md). Read only the rule, implementation scope and decision relevant to the task; dated logs are evidence for their own revisions, not a current backlog. [Documentation standards](docs/documentation.md) govern updates.

- `apps/desen-app/`: a consumer repository containing the published `desen.package/`, sibling `bindings.json`, App account/project server in `src/`, its scripts and docs. `tests/acceptance/` owns the `desen-app-tests` development crate, fixtures and App acceptance tests.
- `apps/desen-docs/` and `apps/desen-run/`: independent consumer packages, bindings and application-specific preparation/deployment. Public English documentation content belongs to `apps/desen-docs/content/`; each application's development vault is its own `docs/`.
- `apps/trials/`: independent proof designs with their bindings, API if needed and checks. A trial is not a special engine mode.
- `crates/`: reusable language, engine, renderer, shells, CLI and general store. Product builds must not embed or depend on any app package or its tests. The engine's `editor` module is the general document editing model, not App UI.
- `services/registry/`: shared publication and distribution. `tools/distribution/`: standalone CLI delivery. `npm/desen/`: optional CLI adapter and browser SDK. Standalone `pull`, `register` and `run` require neither Node nor npm.
- `docs/`: the core Turkish Obsidian vault, normative language spec (`language/01…10`, `language/schema/`), architecture and shared decisions. Shared tools and checks belong to `tools/` and `scripts/`.

Applications own independent workspaces, lock files, gates and `target/` directories. They must not discover or build a parent checkout. Source SDK dependencies are installed from a pinned archive; `desen-source.lock.json` is the requested pin and `desen-source.json` records installation. The installer-managed `.desen/sdk` alias is a local documentation/tool entry, while Cargo keeps the content-addressed dependency path. Do not edit an installed SDK. Framework crates and their gates must not include application-owned sources or tests, even through optional `#[path]` imports. Consumer CLI checks belong to their consumers; generic native shell fixtures belong to the shells.

Portfolio development is optional external orchestration with explicit application roots/profiles. An application does not know sibling directories or an `apps/applications.json` registry. The App uses its own storage and local development registry/distribution by default; an external portfolio may explicitly configure the already-owned shared services. Do not move user data merely to establish code independence.

The source designer project and the developer consumer package have separate lifecycles. Editable account projects belong to the App backend's `apps/desen-app/storage/`; each saved project has `desen.package/` and sibling `history/`. Real Save now records its source and durable history; Publish selects a saved revision; normal `desen pull` puts that immutable published source and separate bindings in the consumer repo. Developer pulls never contain designer history. Never create or modify history by hand, or edit the consumer copy as a second independent design source. An explicit operator migration preserves the existing history; Open project is source import into a new account project, not history migration.

Durable data follows its source owner: shared registry data in `services/registry/storage/`, its token in `services/registry/.private/registry-token`, and CLI deliveries in `tools/distribution/storage/`. The App's local authoring cookie jar belongs in `apps/desen-app/.private/authoring-cookie.jar`. Configure the three independent roots with `DESEN_APP_STORAGE_ROOT`, `DESEN_REGISTRY_STORAGE_ROOT`, and `DESEN_DISTRIBUTION_STORAGE_ROOT`; do not recreate one shared root or use the old `DESEN_STORAGE_ROOT`. A standalone App's development registry belongs in its `.local/registry/{storage,.private/registry-token}` and development delivery in `.local/distribution/storage`; pinned SDK sources stay immutable. The earlier temporary repository-root `storage/` has been relocated, verified and removed; its recovery backup and receipts are preserved. Never recreate it as an application data root.

The running App starts with its designed login, then the account's projects. Selecting an existing account project opens its durable history. New project and folder import start an editing session. Try demo opens a separate Page using the same editor template and an in-memory document, with no account or file operations. The App edits through general `run-command` and atomic `run-commands`. Account Save/history/export/publication are contract actions of the App backend; engine and shell do not know accounts or the App. The backend uses the general store. Folder import and bootstrap authoring use general system.store capabilities; session undo stays in memory.

This is one Git repository with extractable application source boundaries; extraction and licensing remain separate decisions ([current ownership](docs/decisions/source-and-knowledge-architecture.md)). The App's published consumer package bootstraps its launch without first publishing itself. Existing `desen/playground` package identities and compatibility test names do not imply another product. The local launcher exposes UI, account API and registry on port 8000. Acceptance and pending human checks live in `apps/desen-app/docs/`; root docs do not duplicate them. Public deployment and npm upload remain separate approval steps.

## The founder's principles (non-negotiable)

- A page is an empty or multi-root workspace; screen roles are authored on its roots; templates stay independent reusable definitions.
- A Screen root has no parent to fill: its size cannot be `fill`. Infinite workspaces never use the device or camera size as the design size; each drawing uses its own authored size and reads its own settled bounds as its viewport.
- Nothing on the canvas that the designer did not make: no editor-owned box, frame, layer or preview window around the designer's things.
- No test of a thing's name or role and no special case for the canvas or any editor part, in the engine or in the app. The editor is an ordinary design.
- Opening a project is an act of the running editor, never a static value.
- No code whose only job is a behavior the structure already gives (for example "nothing is saved" or "a reload loses edits").
- No invented values standing in for real ones (a fixed 1280×800 screen size was one; it is gone).
- No hacks or patches, also not because time or resources are short. Common needs become general language features.
- Performance comes from the architecture, generally and automatically, never from a per-component setting or a loosened budget.
- Read the normative spec before calling a behavior intended. No spec text may contradict another.
- Never remove or disable something the founder asked for.

Before merging anything, check it against the mistakes already made (details in `docs/lessons.md`): an editor-owned box or frame; a name or role test; an act written as a static value; code for a behavior the structure gives; an invented value; a spec text contradicting another; a removed feature; a shortcut taken because resources were short. When unsure, ask the founder before merging, not after.

## Working with the founder

- They write in Turkish and test by hand. Answer in plain, short Turkish; keep docs short.
- Decide technical details yourself; bring product, UX and vision decisions to them with one recommendation.
- Log important questions they raise in `docs/founder-questions.md`; topics they park ("şimdilik kalsın") live only there. Record your mistakes as lessons in `docs/lessons.md`.
- They run manual checks on port 8000 (`sh apps/desen-app/scripts/web.sh`, http://127.0.0.1:8000/); use that same server for agent checks; do not start another port.
- The founder delegated verified, locally generated Desen SDK archive installations for this project on 31 October 2026; do not ask for each SDK archive again. Keep archive/source verification, immutable installed SDKs and independent consumer pins. Other downloads or installations still require approval. Ask before editing `~/.zshrc`. They run `sudo` themselves (for example the Xcode license after a macOS update).
- Push only with their approval. After merging, delete the merged branch locally and on GitHub and remove its worktree.

## Conventions

- All active Desen-owned product versions (framework, CLI/SDK/npm, services and reference apps) must use `0.MINOR.PATCH` until the founder explicitly requests a major release for that product. Never assign `1.0.0`, `1.0.0-dev` or a higher major on your own. Start new products at `0.1.0`; increment patch for fixes or minor for features/breaking changes, only when a new delivery is needed, never per agent turn/commit/Save. Independent products need not share a version. Follow [the versioning standard](docs/versioning.md) and run `python3 -B scripts/check-versions.py` from the owning root; preserve immutable history/evidence, third-party versions, schema/protocol numbers and arbitrary semver test data. Cargo `--release` is an optimization profile, not public release authorization.
- Repository `docs/` and `apps/desen-app/docs/` are Turkish. The founder approved English for public site copy and `apps/desen-docs/content/`. Code, comments, tests, commit messages and file names are English. Match the surrounding code, its naming and comment density.
- Zero external dependencies in engine, runtime and CLI product crates. Only the App backend in `apps/desen-app/` may use vetted authentication libraries, as explicitly approved by the founder.
- Canonical form: `cargo fmt`, and `desen fmt` for `.dsn` files.
- Every new test must fail on the base commit.
- One `docs/build-log.md` entry per merged stage, newest first, Turkish, with the time.

## Placement of scripts and tools

Choose the source owner before the directory. Application-only work belongs inside that application's repository; shared framework work belongs here. Before adding a file, inspect the owner's README, existing directories and the source map. Follow [the placement standard](docs/engineering.md#scripts-ve-tools-yerleşimi), not a personal directory preference.

- `scripts/` owns repository-facing setup, launch, check and maintenance workflows, plus their small owner-local prerequisite/version guards. It may contain real control logic; do not create a wrapper just to move that logic elsewhere. Framework and monorepo maintenance remain separate commands.
- `tools/` owns specialist implementations such as generators, SDK packaging, diagnostics and storage operators. Reuse an existing topic directory. A standalone single-file tool without an existing family may live directly in `tools/`; introduce `tools/<topic>/` when related modules, tool-owned tests/data or multiple commands form a family. Language, extension and line count do not decide placement.
- A tool family's own build/check/release commands stay with that family. Put its tests and supporting assets with their owner; application integration tests may stay in the application's test suite. Do not create empty folders or duplicate implementations to satisfy a tree shape.
- For a move, update executable callers, imports, defaults, profiles, current README/AGENTS/docs, generators and source-map inputs together. Verify the owning workflows. Preserve dated evidence and immutable installed SDKs/locks; change a future export recipe only when its actual interface changes.

## Checks

- Framework gate: `sh scripts/check.sh`: formatting, debug lints/core tests, framework workspace tests in release, platform/web/CLI checks. Applications are excluded. All assertions stay enabled; wait for `check: ok`.
- Monorepo maintenance gate: `sh scripts/check-maintenance.sh` for documentation, source ownership and shared tooling changes. It owns knowledge metadata/link/map checks and portfolio/workspace/storage tool tests. It is separate from the framework and application gates; do not make the standalone framework gate require applications.
- App checks run from its own root after the pinned SDK is installed; its own `scripts/check.sh` is authoritative. App UI: `cargo test -p desen-app-tests --test app_web` from that workspace, not from the framework root.
- Native macOS shell smoke: `DESEN_WINDOW=1 cargo test -p desen-shell-macos --features native-tests --test smoke`. Its generic fixture and expectations live in `crates/desen-shell-macos/tests/`; normal product builds do not include them. iOS development fixtures likewise belong to `crates/desen-shell-ios/tests/`.
- Architecture measurements, in release: `cargo test --release -p desen-core --lib architecture_metrics -- --ignored --nocapture` (`crates/desen-core/src/engine/tests/metrics.rs`). They report time distributions next to deterministic work and memory counts for several authored designs and scales; they set no time limit. Desen App's speed is not tracked: the App is an application made with Desen, not a measure of its architecture. All tests are explained in `docs/tests.md`.
- macOS app: `sh apps/desen-app/scripts/macos.sh`.

## Build storage

- On this storage-constrained development machine, measure actual volume free space before each new Cargo invocation. Do not start below 10 GB; reserve more when the planned outputs require it. Recover space first, preserve ongoing compilers and user data, and report measured volume changes rather than summed APFS allocations. See [the disk reserve workflow](docs/engineering.md#derleme-ve-disk-rezervi).
- Keep ordinary Cargo outputs in their owning workspace's `target/`: the framework's root target and each application's own target are separate. Give isolated proof builds their own scoped build directory. Do not seed an experiment by copying an entire build cache.
- After a completed experiment, preserve source snapshots, patches, logs, hashes and pinned proof executables; remove its regenerable build cache after checking that no compiler or service uses it. On this storage-constrained machine, use `CARGO_INCREMENTAL=0` for diagnostic debug builds. This does not relax any test or product budget.
- Keep permanent accounts/projects, registry state and CLI delivery in their owners' separate storage roots, and credentials in the owner's `.private/`, outside Cargo outputs and Git. Do not put application data in the repository root or in pinned SDK dependencies. Preserve source snapshots, patches, logs, hashes and pinned proof executables under `artifacts/`; manifests record provenance. Never delete `target/` wholesale or assume an old directory is expendable: confirm its migration and that no active compiler/service uses it. Preserve saved projects, history and `.private/recovery/`.
- Before closing a stage with important local evidence, include its artifacts in a verified repository-external snapshot using [the evidence backup workflow](tools/storage/README.md#verified-local-evidence-backup). Use the machine's `.private/evidence-backup.json` destination record when present; never infer a backup from ignored files, an inventory, or Time Machine inclusion alone. Record the snapshot cutoff and actual verification. A local snapshot on the same SSD does not protect against disk loss; do not claim off-device protection.

## Shell pitfalls seen here

- zsh applies history modifiers: write `"${commit}:refs/..."`, not `"$commit:refs/..."`.
- Backticks inside a double-quoted `git commit -m` run as commands; use `git commit -F -` with a quoted heredoc.
