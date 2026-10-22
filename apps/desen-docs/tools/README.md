# Docs tools

This directory owns specialist site tooling. `content.py` packages public Markdown as JSON string responses while preserving the source text:

```sh
python3 -B tools/content.py content target/development/content
```

`deployment.json` selects the builder for the normal `scripts/run.sh` workflow. Content regressions live in `tests/test_content.py`; runtime preparation and its configured builder are checked in `tests/test_runtime.py`. `scripts/check.sh` runs both.

Keep setup, launch and check workflows in `scripts/`. Reuse an existing tool family when one fits; a standalone module may live directly here. Create a subdirectory only when related modules, tests, data or documentation need one. Follow the [local placement rules](../AGENTS.md#scripts-and-tools-placement) before adding files. This repository does not discover parent or sibling source trees.
