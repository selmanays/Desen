# Working on Desen

A handover for coding agents. Read it fully before you change anything.

## What Desen is

Designers design in the Desen editor; a design is a package of `.dsn` files in the Desen language. A zero-dependency Rust engine runs it on every platform; developers only fill `bindings.json`. The MVP editor, the playground (`playground.desen/`), is itself a Desen design that runs on the engine and edits the open project through the editor's commands (`run-command`). A designer, or an agent, must be able to build the editor, or a better one, inside the editor.

- `crates/`: `desen-core` (parse, check, compile, runtime, layout, paint, editor), `desen-render-cpu`, `desen-shell`, `desen-shell-web` (JS page in `crates/desen-shell-web/web/`), `desen-shell-macos`, `desen-cli`.
- `docs/` (Turkish): the normative spec is `docs/language/01…10` and `docs/language/schema/`. `mvp.md` describes the playground, `mvp-subset.md` what this engine build implements (anything else is refused with R7403), `performance.md` the performance roadmap, `decisions.md` the decisions, `build-log.md` the log, `lessons.md` past mistakes, `founder-questions.md` the founder's questions, `mvp1-human-run.md` the founder's manual run.

## State (2026-09-29)

MVP 1 and its Stage 12 layout correction are merged on `main`. The page workspace correction passed a local gate, then the founder identified a wrong product decision: templates had been folded into pages. The independent-template correction is verified locally on `codex/page-workspaces`: all gate checks, the three full UI rebuild tests and the timing budgets pass. Templates remain separate reusable definitions; pages remain empty or multi-root workspaces. The subsequent viewport correction is also verified locally: each example owns its screen environment, and the editor window no longer sizes the drawing. The complete gate, three UI rebuild tests, browser resize check and release timing budgets passed. Its bar, set by the founder:
- (a) Starting from a new empty project, only the playground's UI rebuilds the whole editor. Proven by `crates/desen-shell-web/tests/playground_rebuild*`: the playground rebuilds itself through its own UI (the current step count is printed by the test), byte for byte with `playground.desen/` apart from comments, and the rebuilt editor rebuilds itself again.
- (b) The editor opened in itself reads like a design on a Figma canvas: every independent root shows its named examples side by side, with a selectable thing/example title (`structure.example`, 03 §6), the selection frame and the Properties panel are templates, Layers names an instance's template and dims what no example draws.

On 2026-09-29 the founder completed all 58 short-run steps and 18 visual checks in `docs/mvp1-human-run.md`, reporting no errors. The live agent run also passed: from a new project on port 8000, the agent built `tool-button` with its three examples and the screen's toolbar through visible UI input, then verified canvas selection and an instance's `active` argument. The full editor rebuild remains the separate automated proof. The live result is kept in the browser; no direct project-file or application-state writes were used. Preserve the founder's checked boxes. On 2026-09-29 the founder accepted the completed pre-MVP 2 corrections and authorized starting MVP 2. The verified page/template, example-environment, automatic-culling and no-default corrections are the MVP 2 baseline. Git/GitHub synchronization remains authorized; each subsequent stage must satisfy its documented gate before merging. After the founder approves, delete the `mvp1-plan` branch (the MVP 1 plan; a local copy is `.work/mvp1-self-build-plan.md`, not in git). MVP 2 is described in `docs/mvp-2.md`.

The pre-MVP 2 automatic-culling correction removes only `scroll.virtualization`, as authorized by the founder. Every scroller now uses the existing S7 each-copy domain. Empty estimates and nested measurements have regressions; web playground (57), macOS playground (3), and layout (94, one timing test ignored) pass. The no-default correction now removes schema/runtime/projection fallbacks, uses schema `requires` metadata for R7019, and explicitly authors the playground presentation. The full gate, all three UI self-rebuild tests, and live web/macOS border checks passed. The later lazy-mount roadmap remains separate. Missing property relationships must be ordinary engine warnings through the existing diagnostic path; add no editor-specific control or popup behavior.

Known limits, each with its reason in the docs: the `in-use` example has no selection until scrollers cull off-screen content (performance.md roadmap step 4); the toolbar's Delete button moves to the Delete/Backspace key in the intuitive-UI phase (needs keyboard shortcuts in this engine); no save, no opening other projects.

## Page workspaces

- `pages/<name>.dsn` starts with `page <name>`, optional `placements`, then zero or more independent top-level `thing` trees. A page is not a thing, scope, runtime parent or launch screen.
- New project and + Page create an empty page. + Thing adds a plain root. `structure.screen: true` marks a page root as a screen and writes no geometry or entry. Templates remain independent reusable definitions in `templates/<name>.dsn`, whose single root has `structure.template: true`. + Template creates and opens that definition; an instance references it with `structure.instance`. `set-entry` chooses a launch screen separately.
- `place` writes finite canvas x/y coordinates in page metadata. It does not change runtime geometry. Each root has its own scope; root names are independent of page names. Root and page rename are separate operations.
- `expand` takes the canonical root identity `pages/<page>.dsn#<thing>` or `templates/<name>.dsn#<name>` and returns a list of canvas roots, including every ordinary top-level `each` copy. A launched screen keeps its virtual runtime identity `screens/<screen>.dsn#<screen>`; that is not a source file path.
- Each `structure.example` can carry `environment: desen::Environment`. Its viewport belongs to that example; the scope can override it. `expand` resolves root fill/percentage sizes against that viewport without editing source geometry. Never derive an authored drawing's viewport from the editor window or workspace. With no explicit viewport, root fill is fit and viewport reads/percentage root sizes report R7005. Running applications still use their real window.
- The package reader imports legacy `screens/` files into pages; `templates/` remains canonical and separate. `format-package` emits both pages and template definitions. Template previews start at the editor presentation offset (40, 40), without authored geometry or page placement. CLI `fmt` formats files in place and does not move legacy directories. The editor's entire interface remains authored in `.dsn`; there is no editor-specific UI backend or new server.

## The founder's principles (non-negotiable)

- Nothing on the canvas that the designer did not make: no editor-owned box, frame, layer or preview window around the designer's things.
- No test of a thing's name or role and no special case for the canvas or any editor part, in the engine or in the playground. The editor is an ordinary design.
- Opening a project is an act of the running editor, never a static value.
- No code whose only job is a behavior the structure already gives (for example "nothing is saved" or "a reload loses edits").
- No invented values standing in for real ones. Neither canvas drawing nor the product engine supplies a fixed headless environment; host data and explicit example data are the sources. An explicitly authored example viewport is design data, not a fallback for an unspecified screen.
- The engine must not supply defaults for missing design values, including colors, typography, geometry or behavior. The founder subsequently clarified that an absent numeric effect such as padding may contribute zero to calculation; this does not author a property or choose a color, font or mode. On 2026-09-29 the founder requested a documentation-only audit before implementation: `docs/property-controls.md`, `docs/property-catalog.md`, `docs/property-relationships.md` and `docs/engine-default-audit.md`. The working branch now keeps absent properties as `none` throughout resolution and supported projection. The founder also approved shared interaction constants when platform click/caret/wheel settings are unavailable; these never supply design values. Future backend creation functions will explicitly author the required properties to make design convenient; that is not permission to invent values in the engine or build those functions now. Keep authored template/token/parameter values distinct from engine fallbacks.
- No hacks or patches, also not because time or resources are short. Common needs become general language features.
- Performance comes from the architecture, generally and automatically, never from a per-component setting or a loosened budget.
- Read the normative spec before calling a behavior intended. No spec text may contradict another.
- Never remove or disable something the founder asked for.

Before merging anything, check it against the mistakes already made (details in `docs/lessons.md`): an editor-owned box or frame; a name or role test; an act written as a static value; code for a behavior the structure gives; an invented value; a spec text contradicting another; a removed feature; a shortcut taken because resources were short. When unsure, ask the founder before merging, not after.

## Working with the founder

- They write in Turkish and test by hand. Answer in plain, short Turkish; keep docs short.
- Decide technical details yourself; bring product, UX and vision decisions to them with one recommendation.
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

- Gate: `sh scripts/check.sh` (about 6 minutes on the Mac; the rebuild tests run in release on their own line).
- Timing budgets, in release: `cargo test --release -p desen-shell-web --test playground <name> -- --ignored --nocapture` for `playground_switch_times` (≤ 16 ms), `playground_commit_times` (≤ 50 ms) and `playground_times` (reopening the playground ≤ 100 ms). The Mac measures about 5.82, 46.98 and 24.95 ms after the pre-MVP 2 correction.
- macOS app: `cargo run --release -p desen-shell-macos -- --package playground.desen`.

## Shell pitfalls seen here

- zsh applies history modifiers: write `"${commit}:refs/..."`, not `"$commit:refs/..."`.
- Backticks inside a double-quoted `git commit -m` run as commands; use `git commit -F -` with a quoted heredoc.
