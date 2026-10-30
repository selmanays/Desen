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

## Six-case native / actual Wasm trace

`cargo run --offline --locked --release -p desen-shell-web --example architecture_trace -- NEW_TRACE_DIR`
exports the exact shared native architecture fixtures: list and rich-list at
1,000/10,000 entries, derived at10,000/100,000. It uses the real Engine and
CPU WebShell, seed7,800×600, ten genuine control clicks, the same16-tick
settle bound and actual written-state/quiet checks. The output holds only
encoded messages/native outputs and actual complete-pixel SHA256/dimensions,
not copied window RGBA buffers. No product feature or shipping ABI is added.

After the owning final gate built the SAME final Wasm, run:

```sh
node tools/performance/architecture-wasm.mjs target/wasm32-unknown-unknown/release/desen_shell_web.wasm NEW_TRACE_DIR/trace.json NEW_RESULT.json
```

The operator replays all six cases three times through the actual shipping
Wasm C ABI in one instance, requiring exact native output wire and pixels.
It reports C-ABI call timing distributions and actual linear-memory size.
These timings include WebShell/CPU rendering and differ from the native
core-only `architecture_metrics` span; memory is not allocator requested bytes
or RSS. Native Work/allocator/oracle controls remain in the native release
test and are not fabricated or exported through a new Wasm API. No timing
threshold, private-state equivalence or physical browser/phone acceptance is
implied. Keep final source/profile/toolchain/program/Wasm/input hashes and
actual exits with each run. Existing output paths are never overwritten.
