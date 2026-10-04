# Working on Desen

A handover for coding agents. Read it fully before you change anything.

## What Desen is

Designers design in the Desen editor; a design is a package of `.dsn` files in the Desen language. A zero-dependency Rust engine runs it on every platform; developers only fill `bindings.json`. The Playground editor (`playground.desen/`) is itself a Desen design that runs on the engine and edits the open project through the editor's commands (`run-command`). Playground versions 1 and 2 are successive versions of this same editor. A designer, or an agent, must be able to build the editor, or a better one, inside the editor.

- `crates/`: `desen-core` (parse, check, compile, runtime, layout, paint, editor), `desen-render-cpu`, `desen-shell`, `desen-shell-web` (JS page in `crates/desen-shell-web/web/`), `desen-shell-macos`, `desen-cli`.
- `docs/` (Turkish): the normative spec is `docs/language/01…10` and `docs/language/schema/`. `playground-v1.md` describes the playground, `engine-scope.md` what this engine build implements (anything else is refused with R7403), `performance.md` the performance roadmap, `decisions.md` the decisions, `build-log.md` the log, `lessons.md` past mistakes, `founder-questions.md` the founder's questions, `playground-v1-human-run.md` the founder's manual run.

## State (2026-09-29)

Playground version 1 is built and merged on `main`. Its bar, set by the founder:
- (a) Starting from a new empty project, only the playground's UI rebuilds the whole editor. Proven by `crates/desen-shell-web/tests/playground_rebuild*`: the playground rebuilds itself through its own UI, byte for byte with `playground.desen/` apart from comments, and the rebuilt editor rebuilds itself again.
- (b) The editor opened in itself reads like a design on a Figma canvas: every template workspace shows its named examples side by side with their names above them (`structure.example`, 03 §6), the selection frame and the Properties panel are independent templates, Layers names an instance's template and dims what no example draws.

Waiting for the founder: the visual review of (b) and the short manual run in `docs/playground-v1-human-run.md`. Not done yet: a live agent run (an agent building part of the editor in the web playground from screenshots only). After the founder approves, delete the `mvp1-plan` branch (the Playground version 1 plan; a local copy is `.work/mvp1-self-build-plan.md`, not in git). Playground version 2 is described in `docs/playground-v2.md`.

Known limits, each with its reason in the docs: the `in-use` example has no selection until scrollers cull off-screen content (performance.md roadmap step 4); the toolbar's Delete button moves to the Delete/Backspace key in the intuitive-UI phase (needs keyboard shortcuts in this engine); no save, no opening other projects.

## The founder's principles (non-negotiable)

- A page is an empty or multi-root workspace; screen roles are authored on its roots; templates stay independent reusable definitions.
- A Screen root has no parent to fill: its size cannot be `fill`. Infinite workspaces never use the device or camera size as the design size; each drawing uses its own authored size and reads its own settled bounds as its viewport.
- Nothing on the canvas that the designer did not make: no editor-owned box, frame, layer or preview window around the designer's things.
- No test of a thing's name or role and no special case for the canvas or any editor part, in the engine or in the playground. The editor is an ordinary design.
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
- They run manual checks on port 8000 (`sh scripts/playground.sh`, http://127.0.0.1:8000/); use that same server for agent checks; do not start another port.
- Do not download or install anything without asking. Ask before editing `~/.zshrc`. They run `sudo` themselves (for example the Xcode license after a macOS update).
- Push only with their approval. After merging, delete the merged branch locally and on GitHub and remove its worktree.

## Conventions

- Turkish only in `docs/`. Code, comments, tests, commit messages and file names are English. Match the surrounding code, its naming and comment density.
- Zero dependencies in product crates.
- Canonical form: `cargo fmt`, and `desen fmt` for `.dsn` files.
- Every new test must fail on the base commit.
- One `docs/build-log.md` entry per merged stage, newest first, Turkish, with the time.

## Checks

- Gate: `sh scripts/check.sh` (about 6 minutes on the Mac; the rebuild tests run in release on their own line).
- Timing budgets, in release: `cargo test --release -p desen-shell-web --test playground <name> -- --ignored --nocapture` for `playground_switch_times` (≤ 16 ms), `playground_commit_times` (≤ 50 ms) and `playground_times` (reopening the playground ≤ 100 ms). The Mac measures about 4.2, 37 and 18 ms today.
- macOS app: `cargo run --release -p desen-shell-macos -- --package playground.desen`.

## Shell pitfalls seen here

- zsh applies history modifiers: write `"${commit}:refs/..."`, not `"$commit:refs/..."`.
- Backticks inside a double-quoted `git commit -m` run as commands; use `git commit -F -` with a quoted heredoc.
