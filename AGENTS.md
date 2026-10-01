# Working on Desen

A handover for coding agents. Read it fully before you change anything.

## What Desen is

Designers design in the Desen editor; a design is a package of `.dsn` files in the Desen language. A zero-dependency Rust engine runs it on every platform; developers only fill `bindings.json`. The MVP editor, the playground (`playground.desen/`), is itself a Desen design that runs on the engine and edits the open project through the editor's commands (`run-command`). A designer, or an agent, must be able to build the editor, or a better one, inside the editor.

- `crates/`: `desen-core` (parse, check, compile, runtime, layout, paint, editor), `desen-render-cpu`, `desen-shell`, `desen-shell-web` (JS page in `crates/desen-shell-web/web/`), `desen-shell-macos`, `desen-cli`.
- `docs/` (Turkish): the normative spec is `docs/language/01…10` and `docs/language/schema/`. `mvp.md` describes the playground, `mvp-subset.md` what this engine build implements (anything else is refused with R7403), `performance.md` the performance roadmap, `decisions.md` the decisions, `build-log.md` the log, `lessons.md` past mistakes, `founder-questions.md` the founder's questions, `mvp1-human-run.md` the founder's manual run.

## State (2026-10-01)

MVP 1 and its page/template, example-environment, automatic-culling and no-default corrections are merged on `main`. MVP 2 (backend through `bindings.json`, the typed value builder, system files, the numbered console) is on the branch `claude/determined-thompson-r6mvhd`; it carries the earlier Codex work with the repairs recorded in `docs/build-log.md` and is not merged. The founder's own trials (H0, then H4, in `docs/mvp2-human-run.md`) are still open. Current evidence and acceptance records live in `docs/build-log.md`, `docs/founder-questions.md`, `docs/engine-default-audit.md`, `docs/mvp1-human-run.md` and `docs/mvp2-human-run.md`, not in this handover.

The MVP 1 bar, set by the founder:
- (a) A new empty project rebuilds the whole editor using only the playground UI, then the rebuilt editor rebuilds itself. `crates/desen-shell-web/tests/playground_rebuild*` verifies canonical source and execution.
- (b) The editor opened in itself is an ordinary design: independent templates, named examples, authored selection/Properties templates, and Layers naming each instance's template.

Preserve the founder's existing human-run `[X]` marks. Any newly added steps require separate acceptance. Keep unsupported features explicit in `docs/mvp-subset.md`. Missing property relationships use ordinary engine diagnostics; add no editor-specific control or popup behavior. Lazy mounting and the performance oracle remain the separate roadmap in `docs/performance.md`. The local MVP 1 plan is `.work/mvp1-self-build-plan.md` in the primary checkout, outside git.

Known limits: the `in-use` example still omits selection because its Properties panel mounts a large tree; automatic layout culling alone does not finish lazy mounting. Keyboard shortcuts, saving and opening other projects remain later editor work.

## Page workspaces

- `pages/<name>.dsn` starts with `page <name>`, optional `placements`, then zero or more independent top-level `thing` trees. A page is not a thing, scope, runtime parent or launch screen.
- New project and + Page create an empty page. + Thing adds a plain root. `structure.screen: true` marks a page root as a screen and writes no geometry or entry. Templates remain independent reusable definitions in `templates/<name>.dsn`, whose single root has `structure.template: true`. + Template creates and opens that definition; an instance references it with `structure.instance`. `set-entry` chooses a launch screen separately.
- `place` writes finite canvas x/y coordinates in page metadata. It does not change runtime geometry. Each root has its own scope; root names are independent of page names. Root and page rename are separate operations.
- `expand` takes the canonical root identity `pages/<page>.dsn#<thing>` or `templates/<name>.dsn#<name>` and returns a list of canvas roots, including every ordinary top-level `each` copy. A launched screen keeps its virtual runtime identity `screens/<screen>.dsn#<screen>`; that is not a source file path.
- Each `structure.example` can carry `environment: desen::Environment`. Its viewport belongs to that example; the scope can override it. `expand` resolves root fill/percentage sizes against that viewport without editing source geometry. Never derive an authored drawing's viewport from the editor window or workspace. With no explicit viewport, root fill, percentage root sizes and viewport reads report R7005; no replacement size is chosen. Running applications still use their real window.
- The package reader imports legacy `screens/` files into pages; `templates/` remains canonical and separate. `format-package` emits both pages and template definitions. Template previews start at the editor presentation offset (40, 40), without authored geometry or page placement. CLI `fmt` formats files in place and does not move legacy directories. The editor's entire interface remains authored in `.dsn`; there is no editor-specific UI backend or new server.

## The founder's principles (non-negotiable)

- Nothing on the canvas that the designer did not make: no editor-owned box, frame, layer or preview window around the designer's things.
- No test of a thing's name or role and no special case for the canvas or any editor part, in the engine or in the playground. The editor is an ordinary design.
- Opening a project is an act of the running editor, never a static value.
- No code whose only job is a behavior the structure already gives (for example "nothing is saved" or "a reload loses edits").
- No invented values standing in for real ones. Neither canvas drawing nor the product engine supplies a fixed headless environment; host data and explicit example data are the sources. An explicitly authored example viewport is design data, not a fallback for an unspecified screen.
- The engine must not supply defaults for missing design values, including colors, typography, geometry or behavior. The founder subsequently clarified that an absent numeric effect such as padding may contribute zero to calculation; this does not author a property or choose a color, font or mode. On 2026-09-29 the founder requested a documentation-only audit before implementation: `docs/property-controls.md`, `docs/property-catalog.md`, `docs/property-relationships.md` and `docs/engine-default-audit.md`. Absent properties remain `none`; observed false/zero values come from their producer, never from schema defaults. The founder also approved shared interaction constants when platform click/caret/wheel settings are unavailable; these never supply design values. Future backend creation functions will explicitly author the required properties to make design convenient; that is not permission to invent values in the engine or build those functions now. Keep authored template/token/parameter values distinct from engine fallbacks.
- No hacks or patches, also not because time or resources are short. Common needs become general language features.
- Performance comes from the architecture, generally and automatically, never from a per-component setting or a loosened budget.
- Read the normative spec before calling a behavior intended. No spec text may contradict another.
- Never remove or disable something the founder asked for.

Before merging anything, check it against the mistakes already made (details in `docs/lessons.md`): an editor-owned box or frame; a name or role test; an act written as a static value; code for a behavior the structure gives; an invented value; a spec text contradicting another; a removed feature; a shortcut taken because resources were short. When unsure, ask the founder before merging, not after.

## Working with the founder

- They write in Turkish and test by hand. Answer in plain, short Turkish; keep docs short.
- Decide technical details yourself; bring product, UX and vision decisions to them with one recommendation.
- Only the founder changes these principles. Attribute a decision to the founder only with their own words, dated and cited; a general approval, "continue" or "apply your recommendations" covers only what the recommendation stated in full. Never write a rule into this file as theirs unless they gave it.
- Log important questions they raise in `docs/founder-questions.md`; topics they park ("şimdilik kalsın") live only there. Record your mistakes as lessons in `docs/lessons.md`.
- They run manual checks on port 8000 (`sh scripts/playground.sh`, http://127.0.0.1:8000/). The founder explicitly requested only port 8000 for this session; do not start another server on 8004 or elsewhere.
- Do not download or install anything without asking. Ask before editing `~/.zshrc`. They run `sudo` themselves (for example the Xcode license after a macOS update).
- Push only with their approval. After merging, delete the merged branch locally and on GitHub and remove its worktree.

## Conventions

- Turkish only in `docs/`. Code, comments, tests, commit messages and file names are English. Match the surrounding code, its naming and comment density.
- Zero dependencies in product crates.
- Canonical form: `cargo fmt`, and `desen fmt` for `.dsn` files.
- Every new test must fail on the base commit.
- One `docs/build-log.md` entry per merged stage, newest first, Turkish, with the time.

## Checks

- Gate: `sh scripts/check.sh` (about 6 minutes on the Mac before the typed replay; the typed replay and the rebuild tests run in release on their own lines and take longer: in a 4-core Linux container the replay took 35 minutes and the three rebuild proofs 11). `DESEN_REPLAY_FROM=N` resumes the typed replay at act N.
- Timing budgets, in release: `cargo test --release -p desen-shell-web --test playground <name> -- --ignored --nocapture` for `playground_switch_times` (≤ 16 ms), `playground_commit_times` (≤ 50 ms) and `playground_times` (reopening the playground ≤ 100 ms). Record current measurements in `docs/build-log.md`; never loosen these budgets.
- macOS app: `cargo run --release -p desen-shell-macos -- --package playground.desen`.

## Shell pitfalls seen here

- zsh applies history modifiers: write `"${commit}:refs/..."`, not `"$commit:refs/..."`.
- Backticks inside a double-quoted `git commit -m` run as commands; use `git commit -F -` with a quoted heredoc.
