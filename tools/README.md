# Specialist development tools

These tools implement focused development, generation and delivery tasks.
Repository-wide workflow entry commands live in [scripts/](../scripts/README.md).

| Area | Responsibility |
| --- | --- |
| [development/](development/README.md) | Explicit application portfolios, owner-version orchestration and module-conflict resolution |
| [deployment/](deployment/) | General runtime preparation and process/proxy supervision |
| [distribution/](distribution/README.md) | Standalone CLI packaging and delivery |
| [knowledge/](knowledge/README.md) | Vault access, metadata, links and the source map |
| [workspace/](workspace/README.md) | Source SDK archives, installation and independence checks |
| [storage/](storage/README.md) | Explicit data migration, build inventories and evidence snapshots |
| [performance/](performance/README.md) | General browser performance diagnostics |
| [unicode/](unicode/README.md) | Unicode source data, tables and conformance fixtures |
| `markdown/`, `counting-allocator/` | Markdown preparation and development-only allocation measurement |
| `gen_schema.py`, `gen_diagnostics.py`, `gen_math_reference.py`, `font_reference.py` | Standalone generators and the font reference oracle |

Choose the source owner first, then reuse its existing topic directory. A
standalone single-file tool without an existing family may live directly here;
related modules, commands or tool-owned tests/data form a topic directory.
Tool-local build/check/release commands stay with their family. Application-only
tools live inside their application, independent of a parent or sibling checkout.

The full rule and move checklist are in [the placement standard](../docs/engineering.md#scripts-ve-tools-yerleşimi).
Do not add empty folders, redundant wrappers, or second implementations just to
match a tree. Installed SDK sources and their old lock inventories are immutable;
`gen_schema.py` remains at its exported path for the current SDK interface.

`font_notices.py` verifies immutable bundled font/license sources and generates the full native/browser `THIRD-PARTY-NOTICES.txt`; run it with `--check` for byte equality.
