# Desen trials

Trials are independent applications used to prove a specific Desen claim. Keep each trial's package, bindings, backend if needed, checks and explanation together. Engine/product code must not identify a trial by name, path or role.

| Trial | Purpose |
| --- | --- |
| [Tasks](tasks/README.md) | Contract/binding interchange and the same general editor commands/options |
| [Release card](release-card/docs/README.md) | Real App authoring, saved history, publication, normal pull and local run |

Each trial owns its `docs/` Obsidian vault and local AGENTS/CLAUDE entry files. Agents use the vault at every session and user turn; the consumer does not require a parent wrapper. Tasks' [knowledge map](tasks/docs/README.md) and Release card's guide keep their evidence and unsupported stages separate.

UI checks share port 8000 with the founder's App checks; do not start another UI port. A trial's explicit API service is a separate backend. Regenerable build output belongs in `target/`; preserved proof belongs in `artifacts/`; private accounts/projects belong in backend-managed storage.

A trial's authored source is a fixture or reference, not a new language rule or a completed product acceptance. The [core scope](../../docs/engine-scope.md), [App roadmap](../desen-app/docs/version-2.md) and [test guide](../../docs/tests.md) define those boundaries.
