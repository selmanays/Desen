# Desen Run

This is the publication site's independent consumer repository. `desen.package/` is the published `desen/run-site` interface; `bindings.json` and `deployment.json` own its connections and hosting. Editable design/history belong to the App account project and use real Save/Publish followed by normal pull.

## Run and check

From this directory, run with an installed Desen CLI. No framework source build is needed:

```sh
DESEN_CLI=/absolute/path/desen sh scripts/run.sh
```

The default UI port is 8000. Reuse the active UI server or stop it before this standalone run; do not open a second UI port. Additional arguments are forwarded to ordinary `desen run`.

The consumer CLI tests have their own Rust workspace in `tests/`. Install the locked local SDK archive for their shared tools, then run their own gate:

```sh
DESEN_SDK_ARCHIVE=/absolute/path/desen-source-sdk-CONTENT_HASH.tar.gz python3 -B scripts/bootstrap-sdk.py
DESEN_CLI=/absolute/path/desen sh scripts/check.sh
```

These tests run the supplied installed executable. Cargo output belongs to this repository's `target/`; no parent checkout is discovered. `desen-source.lock.json` pins the SDK, `desen-source.json` records installation and `.desen/sdk` is the managed reference alias. Use `bootstrap-sdk.py --verify` or selected lock fields rather than printing the full large inventory. Never edit an installed SDK.

The registry is a separate shared service, not this site's private backend. Same-host portfolio orchestration lives outside this application and receives explicit roots/profiles. See [the development vault](docs/README.md). A prepared source copy or successful check is not public deployment or human acceptance.
