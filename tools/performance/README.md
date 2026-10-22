# Browser performance diagnostics

The JavaScript modules here observe general WebShell behavior: presentation,
scrolling and worker transport. They are development tools; product budgets and
engine behavior remain governed by the core performance specification.

`web-presentation.mjs` exports `measurePresentation(shell, inputAt, frames)` for a
visible browser tab. It temporarily observes the supplied shell's tick and
presentation callbacks, returns timing distributions, and restores the callbacks
in `finally`. It does not choose an application or provide an acceptance verdict.

Reuse this area for related browser performance diagnostics. Repository workflow
entry commands belong in [scripts/](../../scripts/README.md); see the
[placement standard](../../docs/engineering.md#scripts-ve-tools-yerleşimi).
