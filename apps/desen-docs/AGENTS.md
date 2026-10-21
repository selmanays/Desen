# Working on Desen Docs

All active Desen-owned product versions must stay `0.MINOR.PATCH` until the founder explicitly requests a major release for that product; never assign `1.0.0`, `1.0.0-dev` or higher on your own. Start new products at `0.1.0`, use patch for fixes and minor for features/breaking changes only when a new delivery is needed, and document incompatibility. Never bump per agent turn, commit or Save. Products version independently. Run `python3 -B scripts/check-versions.py` from this root; the local gate includes it and needs no parent checkout. Preserve immutable history/published evidence, third-party versions, language/schema/protocol numbers and arbitrary semver test data. Cargo `--release` is an optimization profile; local Publish is not public-release authorization.

This file governs local commands and ownership. Read the [local knowledge map](docs/README.md), pinned [language rules](.desen/sdk/docs/language/README.md), [scope](.desen/sdk/docs/engine-scope.md), and [lessons](.desen/sdk/docs/lessons.md). The SDK's AGENTS.md is an upstream workspace snapshot, not this repository's path or gate instructions. No parent checkout or sibling application is required. Editable design/history use App account storage, real Save/Publish and normal pull.

Preserve the founder's model: ordinary designs use general features, never name/role or canvas special cases or editor-owned frames. Pages are empty or multi-root, templates independent, and Screen roots have authored bounds rather than fill/device guesses. Opening a project is an action; structure-supplied behavior needs no extra code. Do not invent values, take resource shortcuts, weaken performance budgets, contradict the spec or remove a requested feature. Product/UX decisions go to the founder.

Public copy is English; development knowledge is Turkish. Site content/layout, bindings, profile, scripts and tests belong here. Shared language/runtime changes go upstream, never into the installed SDK. General reference links use `.desen/sdk`, whose source authority remains the pinned upstream version.

Use the installed executable through `DESEN_CLI`. `scripts/run.sh` starts this site and `scripts/check.sh` checks its own scope; output belongs to its own `target/`. Install a new local SDK delivery with `scripts/bootstrap-sdk.py`; verify it with `--verify` or inspect selected lock metadata. Do not dump the large lock inventory. Do not discover a parent source tree, build the framework as a runtime prerequisite, or add site-specific behavior to the engine.

Keep preparation, successful automated checks, public release and human acceptance separate. Reuse port 8000 for UI checks; never start a competing UI server or mark human checkboxes from agent tests.

Answer in short, plain Turkish. Do not download new dependencies, push or deploy without the applicable approval; existing local SDK installation is explicit setup. Keep actual errors and proof limitations visible.
