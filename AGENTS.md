# Working on Desen

Read this handover before changing anything.

## Product and sources

Designers build interfaces in Desen; a design is a package of `.dsn` files. A zero-dependency Rust engine runs it on every platform; developers supply `bindings.json`. The playground (`playground.desen/`) is an ordinary Desen design that edits documents through general typed commands. A designer must be able to build the editor or a more capable product inside Desen. Rebuilding itself through its own UI is one proof of that capability.

- Vision and product decisions: `docs/decisions.md`, `docs/thing-ontology.md`, `docs/mvp.md` and `docs/mvp-2.md`.
- Normative language: `docs/language/01…10` and `docs/language/schema/`. Implemented scope: `docs/mvp-subset.md`; unsupported uses report R7403.
- Current evidence and acceptance: `docs/build-log.md`, `docs/engine-default-audit.md`, `docs/mvp1-human-run.md`. Preserve the founder's human-run `[X]` marks; newly added steps need separate acceptance.
- Architecture/performance: `docs/performance.md`. Founder questions and parked topics: `docs/founder-questions.md`. Mistakes: `docs/lessons.md`. Tradeoff decisions: `docs/decisions/<topic>.md`, linked from `docs/decisions.md`.
- `crates/`: core (language, runtime, layout, editor), CPU renderer, shells and CLI. The entire editor interface stays in `.dsn`; no editor-specific backend or server.

## Principles

- No editor-owned box, frame, layer or preview window around the designer's things. Pages are empty or multi-root workspaces; screens are marked page roots; templates are independent reusable definitions.
- No thing-name or role tests and no canvas/editor special cases in the engine or playground. General needs become general language features.
- Opening a project is an act of the running editor, never a static value. Do not add code for behavior the structure already gives. Missing property relationships use the existing engine diagnostic path, without editor-specific controls or popups.
- Never invent design values or a headless environment. Absent properties remain `none`; real observations supply measured false/zero. Missing numeric effects may contribute zero without authoring a value. Only approved platform interaction constants may fill unavailable click/caret/wheel settings. Template, token, parameter and explicit example data are authored sources.
- Example viewports belong to their examples; runtime applications use their real window. Canvas placement is page metadata, separate from geometry. No hidden root or viewport fallback.
- Performance is general and automatic, never a component setting or a loosened budget. Do not remove requested features or take shortcuts because time or resources are short.
- Read the normative spec before calling behavior intended. No spec statement may contradict another.
- If preserving one principle requires a concession on another, understand Desen’s vision and intended destination from the documents, record the decision and its reasons in a separate `docs/decisions/<topic>.md` linked from `docs/decisions.md`, and continue.
- When a rule changes, find every old statement of that rule in the spec, update them together, and list the changed statements in the commit body.

## Workflow

- Work in single-topic stages. Before each stage merges, a separate agent reviews it independently against all eight past mistake types: editor-owned box/frame; name/role test; act written as static value; code for structurally given behavior; invented value; contradictory spec; removed feature; resource-driven shortcut. Record the review result with the stage's evidence.
- Decide technical details; bring new product/UX/vision decisions to the founder with one recommendation. Log important questions in `docs/founder-questions.md`; parked topics live only there. Record mistakes in `docs/lessons.md`.
- Answer in short, plain Turkish. `docs/` is Turkish; code, comments, tests, commit messages and file names are English.
- Use port 8000 for manual checks (`sh scripts/playground.sh`). Do not start another server on a different port.
- Do not download/install anything without asking. Ask before editing `~/.zshrc`; the founder runs `sudo`.
- Push only with approval. After merging, delete the merged branch locally/remotely and remove its worktree.
- Product crates have zero dependencies. Canonical form is `cargo fmt` and `desen fmt`. Every new regression must fail on the base commit. Add one Turkish, timed `docs/build-log.md` entry per merged stage, newest first.

## Checks

- Gate: `sh scripts/check.sh`; includes the three UI self-rebuild tests in release.
- Release budgets: `cargo test --release -p desen-shell-web --test playground <name> -- --ignored --nocapture`: `playground_switch_times` ≤ 16 ms, `playground_commit_times` ≤ 50 ms, `playground_times` reopening ≤ 100 ms. Record measurements in the build log.
- macOS: `cargo run --release -p desen-shell-macos -- --package playground.desen`.
- Shell: use `"${commit}:refs/..."` in zsh; use `git commit -F` for multiline bodies so backticks cannot execute.
