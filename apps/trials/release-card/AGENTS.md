# Working on Release card

## Mandatory Obsidian workflow

Before each response or edit, complete this turn with fresh successful calls in order: status/vault identity → vault README or source map → topic search → authoritative note content. Search-result filenames are not a document read. Even when the previous message already loaded the note, execute a new focused read in this turn. If the README/source map itself is the authority, read its relevant section again after search; the initial navigation read does not satisfy that final step. Never report a note reviewed without that successful read.

- On every new session and every user message, before work, verify this repository's own `docs/` vault identity through the actual CLI or MCP. Read [the local knowledge map](docs/README.md), search the relevant topic and read its authoritative note/rule. For an unchanged topic, reread only its relevant short note/section; never dump all history or logs.
- The native CLI selects the vault by its working directory. From this repository root, with Obsidian confirmed running, use the installed CLI or existing macOS bundle:

```sh
(
  set -eu
  cd docs || exit 1
  OBS_CLI="${OBSIDIAN_CLI:-$(command -v obsidian || true)}"
  [ -n "$OBS_CLI" ] || OBS_CLI=/Applications/Obsidian.app/Contents/MacOS/obsidian-cli
  [ "$("$OBS_CLI" vault info=path)" = "$(pwd -P)" ] || exit 1
  "$OBS_CLI" read path=README.md
  "$OBS_CLI" search query="<topic>" format=json
  "$OBS_CLI" read path="<authoritative-note>.md"
)
```

- Never select the ambiguous `vault=docs`, discover a parent checkout or use a sibling's wrapper. MCP must confirm this same real vault path. CLI/file existence, configuration flags and previous success are not a current connection check.
- If Obsidian is closed, establish that with an actual process check, explicitly label local Markdown fallback and continue. If it is running but unavailable, repair the existing CLI/MCP route or report the exact error; never silently fall back or claim it was closed. Do not launch or install something just to hide an access failure.
- Every meaningful behavior, contract, path, decision or test-policy change requires updating its canonical document in this vault, actual Obsidian readback and Git diff review. While Obsidian is open, normal vault-note writes must go through the actual CLI/MCP. If documentation meaning did not change, report it reviewed with no update needed; do not manufacture edits.
- While Obsidian is available, direct file tools do not replace its normal document workflow. Code, generated documents and necessary atomic/bulk edits may use their owning tools, with actual CLI/MCP reads before and after the relevant document change. Installed SDK sources/references remain immutable; never edit them or inherit their upstream checkout commands.
- An already open chat that loaded earlier instructions must explicitly reread this local AGENTS.md; a file update is not proof that its existing context was refreshed.
- The local Base views use optional note fields `work` (`open` or `closed`) and `acceptance` (`pending`, `accepted` or `not-required`). Mark only the authoritative note, keep these fields synchronized with its actual state, and never turn all planned notes into active work or grant human acceptance from agent tests.
- End with compact actual evidence: `Docs: <notes read/updated, or reviewed/no update needed>; Obsidian: CLI/MCP` or the observed fallback/error reason. Claim only operations performed this turn.

Read the [local guide](docs/README.md). This is an independent CLI consumer with its own `desen.package/`, bindings, scripts and gate; it requires no Rust SDK, parent checkout or sibling application. Use the installed runtime through `DESEN_CLI` and run `sh scripts/check.sh` from this root. Reuse port 8000 for UI checks; never start a competing UI server.

## Scripts and tools placement

- Choose the source owner first. App-specific work stays in this repository; never discover a parent checkout or sibling application to find tools.
- `scripts/` owns this repository's workflow, setup, launch and check entry commands, including small owner-only guards and prerequisites. A command does not need to be a thin wrapper.
- Specialist reusable implementation belongs in `tools/`: reuse an existing `tools/<topic>/` family, or group a cohesive tool family with its tests, supporting modules, data and documentation. A standalone specialist module with no existing family may live directly in `tools/`; do not create a folder merely because it is a tool. Helpers that only build or check a particular tool stay beside that tool.
- Language, file extension and file length do not decide placement. Do not create empty folders or thin wrappers only to imitate a layout.
- Before adding a file, inspect the existing owners and README, reuse the appropriate area, and read [the local placement summary](docs/README.md#scripts-ve-tools-yerleşimi). When moving a file, update its callers, documentation and owning gate in the same change. Do not edit the installed SDK or use it as this repository's mutable tools directory.

All active Desen-owned product versions must stay `0.MINOR.PATCH` until the founder explicitly requests a major release for that product; never assign `1.0.0`, `1.0.0-dev` or higher on your own. Start new products at `0.1.0`, use patch for fixes and minor for features/breaking changes only when a new delivery is needed, and document incompatibility. Never bump per agent turn, commit or Save. Products version independently. Run `python3 -B scripts/check-versions.py` from this root; the local gate includes it and needs no parent checkout. Preserve immutable history/published evidence, third-party versions, language/schema/protocol numbers and arbitrary semver test data. Cargo `--release` is an optimization profile; local Publish is not public-release authorization.

The editable project and its history belong to the App account backend. Change the design through the running App, real Save now and Publish, then normal CLI pull; never hand-edit history or turn the consumer package into a second authoring source. Use general language features, never engine behavior based on this trial's name, role or path. Keep human acceptance separate from automated checks. Answer the founder in short, plain Turkish; do not download dependencies, push or deploy without the applicable approval.
