# Desen App

Desen App is the designer-facing editor, formerly Playground. It is both the product we are developing and an ordinary Desen design used to prove the architecture. A designer must be able to create this editor, or a better application, using the same editor.

- `project/`: the saved app design, with `desen.package/` sources and sibling `history/`. The running app starts empty; Open project selects this project folder. Save design changes through the app's real Save now flow to keep source and history together; never generate or edit history files by hand.
- `docs/`: product versions, property input catalogue and manual checks.
- `scripts/web.sh`, `scripts/macos.sh`: launch the app using the reusable platform shells.
- `tests/`: the `desen-app-tests` development crate and app-specific acceptance tests.

Engine, shell and CLI implementations live in `../crates/`. Normal product builds do not import this directory. General document editing commands remain engine features; app UI and workflow are authored in `.dsn` files.

App acceptance tests are development consumers of the general engine and shells. The macOS native smoke fixture and UI expectations live under `tests/fixtures/` and `tests/native/`; the shell's test driver includes them only when the explicitly enabled `app-tests` test feature is used. This host test context is separate from normal product compilation.

This directory is a source boundary within the root Git repository. It does not create a separate Git history or choose a license. Existing package identity `desen/playground`, screen name `playground`, and test function names retain their authored or compatibility identities.

Run from the repository root: `sh app/scripts/web.sh` or `sh app/scripts/macos.sh`. New project creates an empty draft; its first Save project selects an empty folder and writes `desen.package/` with sibling `history/`. Open project opens a saved project, including `app/project/`, with its durable history; later changes save to the same location. Standalone source package import is also supported. Session undo stays in memory; History provides durable revisions and named save points. Publish distributes a saved revision without its designer history. Product details: [version 1](docs/version-1.md), [version 2](docs/version-2.md), [manual checks](docs/human-run.md).
