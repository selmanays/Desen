# Development tools

This family owns explicit application portfolios, cross-owner version checks
and the source module-conflict helper. Repository-wide maintenance starts at
[`scripts/check-maintenance.sh`](../../scripts/check-maintenance.sh).

## Local application portfolios

`portfolio.py` composes explicitly supplied application repositories behind one
local origin. It does not discover a parent checkout, application names or sibling
directories. Each application's normal launcher and gate remain independent.

First generate the base application's own development configuration. Supply its
configuration, the installed CLI and each additional repository explicitly:

```sh
python3 -B tools/development/portfolio.py \
  --base-config /absolute/editor/target/desen-app/dev.json \
  --site /absolute/documentation \
  --site /absolute/website \
  --cli /absolute/bin/desen \
  --output /absolute/portfolio/launch.json
DESEN_WEB_ROOT=/absolute/runtime/web \
  python3 -B tools/deployment/dev.py /absolute/portfolio/launch.json
```

The selected web directory must contain the WASM/JavaScript runtime matching
the selected CLI. A normally installed CLI bundle can find its bundled web assets;
a locally built CLI needs the explicit `DESEN_WEB_ROOT` path when those assets live
elsewhere. The supervisor passes this environment to every child process.

Each additional repository owns its `deployment.json`, package, bindings and
optional content builder. Generated bindings and content stay in that
repository's `target/development/`. Profile paths must remain inside their owner;
ports and mounted paths must be distinct. The base configuration explicitly
selects any shared service or storage roots. Starting the portfolio requires the
configured ports to be free; stop the existing supervisor before replacing it.

The portfolio's unit checks use temporary repositories and content builders:

```sh
python3 -B -m unittest discover -s tools/development/tests
```

The framework's gate has no portfolio or application dependency. Repository-wide
documentation, storage and source-export maintenance checks run separately with
`sh scripts/check-maintenance.sh`.

`resolve_mod_conflicts.py` is a source-development tool for resolving conflict
blocks containing only Rust module declarations. It leaves other conflict blocks
unresolved and exits unsuccessfully. Use it on explicitly selected files; it is
not part of an automatic merge policy. Tool placement follows the
[shared standard](../../docs/engineering.md#scripts-ve-tools-yerleşimi).
