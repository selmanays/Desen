# Working on Desen

A handover for coding agents. Read it fully before you change anything.

## Product and source boundaries

**Desen App** (or **app**) is the designer-facing editor, formerly Playground. Its successive versions develop the same product. It is an ordinary Desen design: a designer or an agent must be able to build it, or a better product, inside the app.

- `app/project/`: the app's saved design project, containing its `.dsn` package in `desen.package/` and durable `history/` beside it. The running app starts with its designed login, then lists the account’s projects. Try demo opens a separate Page with the same editor template and an in-memory document; it has no account or file operations. New project, Open project and folder import start an editing session. It edits the document through general `run-command` commands and atomic `run-commands`.
- `app/docs/`: app versions, property controls and the human run. `app/scripts/`: web and macOS launchers. `app/tests/`: the `desen-app-tests` crate and app acceptance tests.
- `crates/`: reusable language, engine, renderer, shells and CLI. Their product builds must not embed or depend on the app package or its tests. Consumer integration tests are development-only. The engine's `editor` module is the general document editing model, not the app UI.
- `docs/`: Turkish normative language spec (`language/01…10`, `language/schema/`), system architecture and shared decisions. `tools/`, `scripts/` and `trials/`: development, shared checks and integration trials.

This is one Git repository with separate source ownership. `services/app/` owns accounts and private cloud projects; `services/registry/` owns publication and distribution; `tools/distribution/` owns standalone Rust CLI delivery; `npm/desen/` owns the optional CLI adapter and browser SDK. Node/npm must not be required for standalone `pull`, `register` or `run`. Repository extraction and licensing are separate future decisions ([source boundary](docs/decisions/app-source-boundary.md)).

The app opens account-owned cloud projects or imports a user-chosen project folder, including its own saved project at `app/project/`. Account saves, history, export and publication are contract actions implemented by `services/app/`; the engine does not know about accounts or the app. Save changes to this design through the app's real Save now flow so source and history stay together; never generate or edit history files by hand. All saved designer projects use `<project>/desen.package/` with sibling `history/`; developer pulls contain source and separate bindings, without designer history. The account backend uses the general store for durable revisions; the authored app uses contract actions. Folder import and bootstrap authoring use general system.store capabilities. Filesystem history stays outside the desen.package source folder; session undo stays in memory. The local launcher exposes UI, account API and registry on port 8000; public deployment and npm upload are separate approval steps. Acceptance criteria and pending manual checks are in `app/docs/version-1.md` and `app/docs/human-run.md`; version 2 is in `app/docs/version-2.md`. Existing `playground` package identities and test function names are compatibility names, not a second product.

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
- They run manual checks on port 8000 (`sh app/scripts/web.sh`, http://127.0.0.1:8000/); use that same server for agent checks; do not start another port.
- Do not download or install anything without asking. Ask before editing `~/.zshrc`. They run `sudo` themselves (for example the Xcode license after a macOS update).
- Push only with their approval. After merging, delete the merged branch locally and on GitHub and remove its worktree.

## Conventions

- Repository `docs/` and `app/docs/` are Turkish. The founder approved English for public site copy and `sites/docs/content/`. Code, comments, tests, commit messages and file names are English. Match the surrounding code, its naming and comment density.
- Zero external dependencies in engine, runtime and CLI product crates. Only the App backend in `services/app/` may use vetted authentication libraries, as explicitly approved by the founder.
- Canonical form: `cargo fmt`, and `desen fmt` for `.dsn` files.
- Every new test must fail on the base commit.
- One `docs/build-log.md` entry per merged stage, newest first, Turkish, with the time.

## Checks

- Gate: `sh scripts/check.sh`: formatting, debug lints and core tests, all workspace tests in release and web/CLI checks. All assertions stay enabled; wait for `check: ok`.
- App UI: `cargo test -p desen-app-tests --test app_web`.
- Native macOS UI smoke: `DESEN_WINDOW=1 cargo test -p desen-shell-macos --features app-tests --test smoke`. Its fixture and UI expectations live in `app/tests/`; normal product builds do not include them.
- Architecture measurements, in release: `cargo test --release -p desen-core --lib architecture_metrics -- --ignored --nocapture` (`crates/desen-core/src/engine/tests/metrics.rs`). They report time distributions next to deterministic work and memory counts for several authored designs and scales; they set no time limit. Desen App's speed is not tracked: the App is an application made with Desen, not a measure of its architecture. All tests are explained in `docs/tests.md`.
- macOS app: `sh app/scripts/macos.sh`.

## Build storage

- Keep ordinary Cargo outputs in the repository's `target/`; launchers use that path. Give isolated proof builds their own `target/<task>/build/`. Do not seed an experiment by copying an entire build cache.
- After a completed experiment, preserve source snapshots, patches, logs, hashes and pinned proof executables; remove its regenerable build cache after checking that no compiler or service uses it. On this storage-constrained machine, use `CARGO_INCREMENTAL=0` for diagnostic debug builds. This does not relax any test or product budget.
- Never delete `target/` wholesale: `app-accounts`, `registry`, `registry-token` and `cli-release` hold local data or delivery state. Preserve saved projects, history and `.private/recovery/`.

## Shell pitfalls seen here

- zsh applies history modifiers: write `"${commit}:refs/..."`, not `"$commit:refs/..."`.
- Backticks inside a double-quoted `git commit -m` run as commands; use `git commit -F -` with a quoted heredoc.
