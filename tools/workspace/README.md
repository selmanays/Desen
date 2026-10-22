# Independent applications and offline SDK delivery

Applications are already independent source roots. Their versioned `desen-source.lock.json` pins an SDK archive and every installed source file. A new clone bootstraps without the Desen checkout:

```sh
DESEN_SDK_ARCHIVE=/absolute/delivery/desen-source-sdk-<hash>.tar.gz python3 -B scripts/bootstrap-sdk.py
python3 -B scripts/bootstrap-sdk.py --verify
sh scripts/check.sh
```

App's own check script builds its locked CLI into its own `target/`, assigns that executable to `DESEN_CLI`, and runs backend and acceptance tests in the existing product/release profile. Run and Tasks checks accept an explicitly installed CLI:

```sh
DESEN_CLI=/absolute/installed/desen sh scripts/check.sh
```

Follow each repository's README for its complete gate. Focused App CLI tests also require `DESEN_CLI`; they never locate a binary in a parent checkout. `--offline` uses installed tools and the existing Cargo cache, failing when a dependency is unavailable.

The installer checks archive SHA-256, byte count, path safety and the complete file inventory. It writes read-only source files under the application's `.desen/dependencies/` and a relative `.desen/sdk` documentation alias. `--verify` only checks sources and that alias; it fails on a missing or incorrect alias without repairing it. Run the installer without `--verify` to repair the alias. Build outputs stay in that application's `target/`; App registry and distribution development state stay in its `.local/`. No download is performed.

## SDK maintenance

The generic recipe belongs to this tool. Build deterministic archives from reusable source owners, then update an explicitly selected application's lock and existing SDK manifest paths:

```sh
python3 -B tools/workspace/build_sdk.py tools/workspace/sdk-source.json tools/distribution/storage/sdk
python3 -B tools/workspace/pin_sdk.py /absolute/application /absolute/delivery/desen-source-sdk-<hash>.tar.gz
```

The source SDK excludes applications, build caches, owner storage, credentials and regenerable browser Wasm. It contains its source provenance and an SDK-only Cargo workspace/lock. The archive is an ignored local delivery artifact; the application lock is source controlled. The application bootstrap requires only its own files and the selected offline archive.

New deliveries name their dependency directory with the full `installed_sha256`, which includes transformed SDK files and provenance. `source_sha256` identifies the reusable source inputs before those transformations. An unrelated Git commit can change `origin_revision` in provenance while source inputs remain identical; the resulting deliveries therefore need separate immutable directories. Existing locks with the earlier source-hash directory name remain supported and are not rewritten automatically.

Run pin maintenance with that application's builds and edits stopped. The tool verifies the new SDK before changing Cargo paths, the lock, bootstrap or installation receipt. It prepares replacement files and backups first, then uses atomic file replacements; a caught write or alias error restores the previous files and alias. Verified source directories may remain cached after an unsuccessful activation. This is not a claim of multi-file atomicity across an operating-system crash. If rollback itself fails, the error identifies the preserved recovery directory; keep it for recovery before retrying.

## Copying source

```sh
python3 -B tools/workspace/export_app.py /absolute/application /absolute/new/application-copy
```

For current independent applications, the tool copies manifests, lock and installed SDK unchanged. `source-export.json` records this copy separately from `desen-source.json`, which retains SDK installation provenance. Dependency, target and workspace paths escaping the application's root are rejected.

Exact owner roots `storage/`, `.local/`, `.private/` and `artifacts/` are excluded before traversal. Personal Obsidian state and build caches are omitted; shared vault configuration and authored package assets remain source. Export does not publish, deploy, or select a license.

Owner-root checks also compare existing filesystem identities, so case aliases on case-insensitive volumes cannot bypass exclusions. Distinct directories on case-sensitive filesystems remain distinct; directory names are not globally case-folded.

## Migration fixtures

The legacy workspace conversion remains only for migration fixtures without an SDK lock. It pins transitive local dependencies, remaps exported paths and materializes upstream profiles with explicit application keys taking precedence. Current applications do not use this conversion. Its receipts distinguish original inputs, transformed outputs and excluded owner data.

## Tool verification

```sh
python3 -B -m unittest discover -s tools/workspace/tests
```
