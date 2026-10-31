# Working on Desen App

## Mandatory Obsidian workflow

Before each response or edit, complete this turn with fresh successful calls in order: status/vault identity → vault README or source map → topic search → authoritative note content. Search-result filenames are not a document read. Even when the previous message already loaded the note, execute a new focused read in this turn. If the README/source map itself is the authority, read its relevant section again after search; the initial navigation read does not satisfy that final step. Never report a note reviewed without that successful read.

- On every new session and every user message, before work, verify this repository's own `docs/` vault identity through the actual CLI or MCP. Read [the local knowledge map](docs/README.md), search the relevant topic and read its authoritative note/rule. For an unchanged topic, reread only its relevant short note/section; never dump all history or logs.
- Select this repository's registered vault by its real directory, then verify the CLI's actual identity. Working directory alone can select another vault after relocation. With Obsidian confirmed running, use the installed CLI or existing macOS bundle:

```sh
(
  set -eu
  cd docs || exit 1
  OBS_CLI="${OBSIDIAN_CLI:-$(command -v obsidian || true)}"
  [ -n "$OBS_CLI" ] || OBS_CLI=/Applications/Obsidian.app/Contents/MacOS/obsidian-cli
  OBS_VAULT_ID="$(python3 - <<'PY'
import json, os, sys
from pathlib import Path
if sys.platform == "darwin":
    config = Path.home() / "Library/Application Support/obsidian/obsidian.json"
elif sys.platform == "win32":
    config = Path(os.environ["APPDATA"]) / "obsidian/obsidian.json"
else:
    config = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "obsidian/obsidian.json"
root = Path.cwd().resolve()
entries = json.loads(config.read_text())["vaults"]
matches = [key for key, entry in entries.items() if entry.get("path") and Path(entry["path"]).resolve() == root]
if len(matches) != 1:
    raise SystemExit("Exactly one vault registration must identify this directory")
print(matches[0])
PY
)"
  OBS_VAULT_PATH="$("$OBS_CLI" "vault=$OBS_VAULT_ID" vault info=path)"
  python3 -c 'import sys; from pathlib import Path; p=Path(sys.argv[1]); assert p.is_absolute() and p.is_dir() and p.samefile(Path.cwd())' "$OBS_VAULT_PATH"
  "$OBS_CLI" "vault=$OBS_VAULT_ID" read path=README.md
  "$OBS_CLI" "vault=$OBS_VAULT_ID" search query="<topic>" format=json
  "$OBS_CLI" "vault=$OBS_VAULT_ID" read path="<authoritative-note>.md"
)
```

- Never select the ambiguous `vault=docs`, discover a parent checkout or use a sibling's wrapper. MCP must confirm this same real vault path. CLI/file existence, configuration flags and previous success are not a current connection check.
- If Obsidian is closed, establish that with an actual process check, explicitly label local Markdown fallback and continue. If it is running but unavailable, repair the existing CLI/MCP route or report the exact error; never silently fall back or claim it was closed. Do not launch or install something just to hide an access failure.
- Every meaningful behavior, contract, path, decision or test-policy change requires updating its canonical document in this vault, actual Obsidian readback and Git diff review. While Obsidian is open, normal vault-note writes must go through the actual CLI/MCP. If documentation meaning did not change, report it reviewed with no update needed; do not manufacture edits.
- While Obsidian is available, direct file tools do not replace its normal document workflow. Code, generated documents and necessary atomic/bulk edits may use their owning tools, with actual CLI/MCP reads before and after the relevant document change. Installed SDK sources/references remain immutable; never edit them or inherit their upstream checkout commands.
- An already open chat that loaded earlier instructions must explicitly reread this local AGENTS.md; a file update is not proof that its existing context was refreshed.
- The local Base views use optional note fields `work` (`open` or `closed`) and `acceptance` (`pending`, `accepted` or `not-required`). Mark only the authoritative note, keep these fields synchronized with its actual state, and never turn all planned notes into active work or grant human acceptance from agent tests.
- End with compact actual evidence: `Docs: <notes read/updated, or reviewed/no update needed>; Obsidian: CLI/MCP` or the observed fallback/error reason. Claim only operations performed this turn.

## Scripts and tools placement

- Choose the source owner first. App-specific work stays in this repository; never discover a parent checkout or sibling application to find tools.
- `scripts/` owns this repository's workflow, setup, launch and check entry commands, including small owner-only guards and prerequisites. A command does not need to be a thin wrapper.
- Specialist reusable implementation belongs in `tools/`: reuse an existing `tools/<topic>/` family, or group a cohesive tool family with its tests, supporting modules, data and documentation. A standalone specialist module with no existing family may live directly in `tools/`; do not create a folder merely because it is a tool. Helpers that only build or check a particular tool stay beside that tool.
- Language, file extension and file length do not decide placement. Do not create empty folders or thin wrappers only to imitate a layout.
- Before adding a file, inspect the existing owners and README, reuse the appropriate area, and read [the local placement summary](docs/README.md#scripts-ve-tools-yerleşimi). When moving a file, update its callers, documentation and owning gate in the same change. Do not edit the installed SDK or use it as this repository's mutable tools directory.

All active Desen-owned product versions must stay `0.MINOR.PATCH` until the founder explicitly requests a major release for that product; never assign `1.0.0`, `1.0.0-dev` or higher on your own. Start new products at `0.1.0`, use patch for fixes and minor for features/breaking changes only when a new delivery is needed, and document incompatibility. Never bump per agent turn, commit or Save. Products version independently. Run `python3 -B scripts/check-versions.py` from this root; the local gate includes it and needs no parent checkout. Preserve immutable history/published evidence, third-party versions, language/schema/protocol numbers and arbitrary semver test data. Cargo `--release` is an optimization profile; local Publish is not public-release authorization. Roadmap “version 1/2” names describe design iterations, not product SemVer.

This file governs local App commands and ownership. Read the [App knowledge map](docs/README.md), the pinned [language rules](.desen/sdk/docs/language/README.md), [scope](.desen/sdk/docs/engine-scope.md), and [lessons](.desen/sdk/docs/lessons.md). The SDK's AGENTS.md is an upstream workspace snapshot; its monorepo paths and gate commands are not instructions for this repository. Install the locked SDK before opening reference links. Work never depends on a parent checkout.

Founder principles apply here: the editor is an ordinary design; use no behavior based on a thing's name/role, canvas special case or editor-owned frame. Pages may be empty or multi-root; templates remain independent. Screen roots cannot fill a parent, and viewport/design bounds come from authored, settled geometry rather than device/camera guesses. Opening a project is a runtime action. Do not code behavior already supplied by structure or invent values. Shared needs become general upstream features; no shortcuts, per-component performance settings or loosened budgets. Read the normative spec, resolve contradictions and never remove a founder-requested feature. Bring product/UX changes to the founder; technical details are yours to resolve.

- `src/` owns accounts, private projects and publication actions. The general engine, shell and store have no App or account special cases.
- `desen.package/` is the published consumer. Edit its account project through the running App, use real Save now and Publish, then normal pull. Never edit designer history or keep a second authoring copy.
- This App owns its Cargo workspace, `Cargo.lock`, tests, `target/`, `storage/`, `.private/` and `.local/`. Runtime data must not enter Git or the installed SDK.
- `desen-source.lock.json` pins the SDK archive and files. Check it with `python3 -B scripts/bootstrap-sdk.py --verify` or read selected version/hash fields; do not print its full large inventory. `desen-source.json` is local installation provenance, not another dependency policy. `.desen/sdk` is a managed alias; never patch the immutable SDK to add an App exception.
- The founder delegated verified, locally generated Desen SDK archive installations for this project on 31 October 2026; do not ask for each SDK archive again. Verify the archive and source provenance, preserve immutable previous SDKs, and update this repository's pin through its installer. This authority does not authorize unrelated downloads or installations.
- App, registry and delivery roots are independently configurable through `DESEN_APP_STORAGE_ROOT`, `DESEN_REGISTRY_STORAGE_ROOT`, and `DESEN_DISTRIBUTION_STORAGE_ROOT`. Defaults are App-local; external portfolio configuration may explicitly select the existing shared owners. Never infer sibling paths or move user data to solve a code boundary.
- Backend tests live in `tests/`; App UI and consumer CLI acceptance live in `tests/acceptance/`. General native shell fixtures belong to the SDK shells. Update the relevant Turkish document with a behavior change; human acceptance stays separate.

From this directory, `sh scripts/check.sh` is the App gate and `sh scripts/web.sh` uses port 8000. Reuse that server. The framework has its own gate and must not import these tests through features or `#[path]`. Current independent proof results are recorded separately; installing a pin alone is not a successful full gate.

App-owned interface copy must be English. Keep Turkish development documentation and preserve the language of user-authored content. Do not infer product UI language from the founder’s conversation language.

Answer the founder in short, plain Turkish. Reuse the active port 8000 server, preserve human acceptance boxes, and do not download new dependencies, push or deploy without the applicable approval. Record actual mistakes and evidence honestly; a previous successful gate is not the current result.
