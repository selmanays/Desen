# Repository workflows

This directory contains developer-facing commands for this repository:

| Command | Scope |
| --- | --- |
| `sh scripts/check.sh` | Framework product gate, independent of applications |
| `sh scripts/check-maintenance.sh` | Optional monorepo documentation, ownership and shared-tool maintenance gate |
| `python3 -B scripts/preflight.py` | Inspect the framework's installed build prerequisites without installing anything |
| `python3 -B scripts/check-versions.py` | Enforce this owner's development-product version policy |

Owner-local prerequisite and version guards may implement their own checks here.
The version guard is also shipped as an independent file in consumer repositories;
their normal operation must not discover this checkout.

Specialist generators, diagnostics and operators belong in [tools/](../tools/README.md).
A tool family's own build/check/release command stays with that family. File
extension and length do not determine ownership. Before adding or moving a file,
follow [the placement standard](../docs/engineering.md#scripts-ve-tools-yerleşimi),
inspect existing owners, and update callers and current documentation together.
Keep historical evidence and installed SDKs immutable.
