# Working on Tasks

All active Desen-owned product versions must stay `0.MINOR.PATCH` until the founder explicitly requests a major release for that product; never assign `1.0.0`, `1.0.0-dev` or higher on your own. Start new products at `0.1.0`, use patch for fixes and minor for features/breaking changes only when a new delivery is needed, and document incompatibility. Never bump per agent turn, commit or Save. Products version independently. Run `python3 -B scripts/check-versions.py` from this root; the local gate includes it and needs no parent checkout. Preserve immutable history/published evidence, third-party versions, language/schema/protocol numbers and arbitrary semver test data. Cargo `--release` is an optimization profile; local Publish is not public-release authorization.

This file defines this repository's workflow. Read the pinned [engine scope](.desen/sdk/docs/engine-scope.md) and [language reference](.desen/sdk/docs/language/README.md) when judging supported behavior. The SDK's `AGENTS.md` describes its upstream source workspace; its checkout commands are not this trial's instructions.

This trial owns its source, bindings, API, Rust test workspace, SDK lock and target directory. Do not discover a parent checkout or import other application tests.

Use `DESEN_CLI` for the installed runtime and `sh scripts/check.sh` for this repository's gate. Verify SDK installation with `python3 -B scripts/bootstrap-sdk.py --verify`; do not print the large lock inventory or edit installed SDK files. API business state is in memory; UI and API evidence stay separate. Preserve current unsupported/editor-stage limits and reuse UI port 8000. Engine code must never identify this trial by its name or path.
