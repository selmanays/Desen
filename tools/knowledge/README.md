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

`obsidian.py` targets the actual registered vault by path and verifies its identity before forwarding to the installed official CLI. It changes neither the shell profile nor global PATH. Scopes are `core`, `app`, `docs`, and `run`:

```sh
python3 -B tools/knowledge/obsidian.py core search query=template
python3 -B tools/knowledge/obsidian.py app read file=README
python3 -B tools/knowledge/obsidian.py core base:query path=knowledge.base "view=Güncel belgeler" format=json
```

The Base query returns the real indexed metadata table for current documents;
select `Planlananlar` or `Tarihsel kayıtlar` to inspect the other views. Use
`path=knowledge.base` for the Base file. Search and Base queries use the same
path-validated vault selection as reads.

After opening the four repository vaults in Obsidian on a new computer, add their home links to a selected vault's Bookmarks pane:

```sh
python3 -B tools/knowledge/obsidian.py core navigation
```

Repeat with `app`, `docs`, and `run` to prepare their panes too. The wrapper verifies the registered local paths and uses the official CLI's bookmark commands. Existing URLs are preserved; repeating the command adds no duplicate. A conflicting title pointing elsewhere is reported before changes. These links contain this computer's absolute paths and belong only to ignored `.obsidian/bookmarks.json`; they are not portable source links and must not enter shared documentation or proof output.

No MCP or third-party dependency is required for basic local access. See [the documentation standard](../../docs/documentation.md) for ownership and evidence rules.
