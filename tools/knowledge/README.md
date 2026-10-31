# Knowledge tools

The repository's documentation remains ordinary Markdown. `check.py` uses only the Python standard library to check vault entries, the `type`/`status`/`scope` metadata, plain introductions, local links/headings, and the current task/source/test map. It never rewrites language rules or claims semantic correctness.

```sh
python3 -B tools/knowledge/check.py
python3 -B -m unittest discover -s tools/knowledge/tests
```

The canonical map data is `map.json`; regenerate its Markdown view after ownership changes:

```sh
python3 -B tools/knowledge/check.py --write-map
```

Both metadata and link scans prune each application's or service's runtime `storage/` and `artifacts/` roots, the distribution tool's runtime roots, and hidden local state. Trial projects follow the same ownership rule. Authored topics such as `docs/storage/`, source modules named `storage`, and `tools/storage/` remain documentation inputs. Saved account projects and their history never become vault documents.

`--json` reports all findings, including unavailable local proof references under storage/artifacts/build roots. Those references are reported separately because they are deliberately not present in a fresh source clone; ordinary missing docs/code links still fail. Historical records cannot be the map's current authority.

Missing proof links in a source owner's direct `target/`, `.local/` and `.private/` areas are also reported as unavailable evidence, without claiming a successful verification. This uses the same application/trial/service/delivery ownership boundaries as storage pruning and needs no Cargo manifest. A `target` or `storage` topic below ordinary source/docs directories remains an ordinary required link; document scanning still prunes only its existing runtime roots.

An application's `.desen/sdk` and exact dependency-bundle links are resolved through that owner's `desen-source.lock.json`. Before SDK installation, file/directory existence is checked against its validated inventory; unknown paths, traversal, malformed locks and links to a retired pin fail. `--json` reports these as `inventory_verified_sdk_links`. Content-dependent heading/line checks remain explicitly listed in `unverified_sdk_fragments` until installation. With an installed SDK, target bytes/hash and real heading/line anchors are checked; a missing or modified installed file is an error. The maintenance gate therefore needs no application SDK installation and never downloads one.

For a base-commit regression run, set `DESEN_KNOWLEDGE_ROOT` to a clean source snapshot. The tests check that snapshot's actual documentation, rather than mocking their expected metadata or links. The checker's `--root` accepts the same source directory.

`obsidian.py` targets the actual registered vault by path and verifies its identity before forwarding to the installed official CLI. The returned absolute path must identify the same physical directory, so a verified relocation alias remains valid without admitting a different vault or changing global registrations. It changes neither the shell profile nor global PATH. Scopes are `core`, `app`, `docs`, `run`, `tasks`, and `release-card`.

Follow the mandatory per-message workflow in [the documentation standard](../../docs/documentation.md#agent-erişimi). At the start of each incoming message/agent turn, before implementation, check the relevant vault's status. With `open-ready`, use an actual scoped read/search for the task's knowledge; status alone is not document use. With `closed`, read the relevant Markdown directly. Before replying, keep the affected owned knowledge synchronized with verified changes and distinguish completed evidence from pending checks. Do not treat `--path`, a stored `open: true` registration, or a previous message's status as current Obsidian usage.

```sh
python3 -B tools/knowledge/obsidian.py core status
```

The JSON result and exit code distinguish process state from vault/CLI access:

| `status` | Exit | Meaning and next step |
| --- | --- | --- |
| `open-ready` | `0` | A real Obsidian main process exists and the CLI confirmed the selected vault's exact path; use scoped CLI commands. |
| `closed` | `0` | The OS process inventory confirms no Obsidian process; the CLI was not invoked. Use the selected vault's Markdown. |
| `open-unavailable` | `1` | Obsidian is running, but CLI discovery, registration, identity or response failed. Report the error; do not describe it as closed or a successful Markdown fallback. |
| `unknown` | `2` | Process state could not be determined safely. Report the error; do not claim that the app is closed. |

Process detection uses read-only `ps` on macOS/Linux and `tasklist` on Windows, with bounded waits. Helper-only or generic Electron processes are ambiguous and return `unknown`; the wrapper never invokes the CLI in that state. `status` does not open Obsidian, change vault registrations, or prepare navigation. Other commands retain their explicit read/search/navigation behavior:

```sh
python3 -B tools/knowledge/obsidian.py core search query=template
python3 -B tools/knowledge/obsidian.py app read file=README
python3 -B tools/knowledge/obsidian.py core base:query path=knowledge.base "view=Güncel belgeler" format=json
```

The Base query returns the real indexed metadata table. Other views are
`Planlananlar`, `Tarihsel kayıtlar`, `Kararlar`, `Açık işler`, and
`Kabul bekleyenler`. Open work and pending acceptance use the optional `work`
and `acceptance` properties on the authoritative note; planned documents are
not automatically active work, and passing tests do not grant human acceptance.
The checker validates these property values. Use `path=knowledge.base` for the
Base file. Search and Base queries use the same path-validated vault selection
as reads.

After opening the six repository vaults in Obsidian on a new computer, add their home links to a selected vault's Bookmarks pane:

```sh
python3 -B tools/knowledge/obsidian.py core navigation
```

Repeat with `app`, `docs`, `run`, `tasks`, and `release-card` to prepare their panes too. The wrapper verifies the registered local paths and uses the official CLI's bookmark commands. Existing URLs are preserved; repeating the command adds no duplicate. A conflicting title pointing elsewhere is reported before changes. These links contain this computer's absolute paths and belong only to ignored `.obsidian/bookmarks.json`; they are not portable source links and must not enter shared documentation or proof output.

For a new vault, the CLI may print `No bookmarks found.` even when JSON was requested. Navigation accepts that response only after a separate `bookmarks total` command confirms exactly zero without an error. Unknown responses, errors and conflicting counts stop preparation before any bookmark is added.

No MCP or third-party dependency is required for basic local access. See [the documentation standard](../../docs/documentation.md) for ownership and evidence rules.
