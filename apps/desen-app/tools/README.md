# App tools

This directory owns specialist App tooling. `gen-property-controls.py` reads the locked SDK's normative schema and generates the App's property-control catalogue:

```sh
python3 -B tools/gen-property-controls.py
python3 -B tools/gen-property-controls.py --check
```

Run from the App root after installing its locked SDK. The generator reads local SDK paths through `scripts/paths.py`; it never discovers a parent checkout or changes installed SDK sources. Its generated document is `docs/property-controls.md`, and `scripts/check.sh` verifies it.

Keep setup, launch and check workflows in `scripts/`. Reuse an existing tool family when one fits; a standalone module may live directly here. Create a subdirectory only when related modules, tests, data or documentation need one. Follow the [local placement rules](../AGENTS.md#scripts-and-tools-placement) before adding files.
