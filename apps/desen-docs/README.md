# Desen Docs

This is the documentation site's independent developer repository. It consumes `desen/run-docs` through normal `desen pull`; editable design and history belong to its App account project. The site uses the installed Desen CLI and its own content service. It never builds a parent framework checkout.

- `desen.package/`, `bindings.json`: published interface and developer-owned `read-document` HTTP mapping.
- `content/`: public English Markdown; the endpoint returns a JSON string containing the document.
- `scripts/`: local setup, runtime preparation, launch and check workflows.
- [`tools/`](tools/README.md): specialist tooling, including Markdown-to-JSON content packaging; `tests/` checks these helpers and runtime preparation.
- `deployment.json`: this site's origin, ports, base path, bindings and content profile.
- `desen-source.lock.json`, `scripts/bootstrap-sdk.py`: pinned offline reference/tool SDK.
- [`docs/`](docs/README.md): the Turkish development vault.

## Check and run

From this directory, use an installed CLI; these checks do not compile the framework:

```sh
DESEN_CLI=/absolute/path/desen sh scripts/check.sh
```

The check covers the real package/bindings and Python helpers. The original four content tests remain; runtime preparation has its own regressions.

Install the locked local SDK archive once for the reference docs and shared loopback proxy, then launch this site:

```sh
DESEN_SDK_ARCHIVE=/absolute/path/desen-source-sdk-CONTENT_HASH.tar.gz python3 -B scripts/bootstrap-sdk.py
DESEN_CLI=/absolute/path/desen sh scripts/run.sh
```

The public local origin is `http://127.0.0.1:8000`; the default site is `/docs/`. The installed CLI serves the interface upstream on 8084, and this repository builds JSON content served upstream on 8085. The pinned general proxy exposes both on 8000. Generated files stay in this repository's `target/development/`; the developer's source bindings remain unchanged. Stop the existing UI server before this separate local run; never start another UI port. `scripts/run.sh --prepare-only` prepares the files without starting services.

`desen-source.json` records SDK installation, `.desen/sdk` is a managed alias, and installed sources stay immutable. Verify with `python3 -B scripts/bootstrap-sdk.py --verify`; inspect selected lock fields instead of printing its large file inventory. Ordinary CLI package checks do not require compiling SDK source.

Design edits still use real App Save/Publish and normal pull. Public content deployment follows this repository's hosting profile; preparation is not public deployment or human acceptance. No Docs-specific renderer belongs in the engine.
