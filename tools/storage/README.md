# Local durable-data relocation

`relocate.py` moves stopped services' existing durable data without changing ownership, project IDs or history bytes. It does not import projects, create history, or decide retention policy. Runtime data belongs to its source owner:

| Owner | Durable state | Private operator file |
| --- | --- | --- |
| Desen App | `apps/desen-app/storage/` | `apps/desen-app/.private/authoring-cookie.jar` |
| Shared registry | `services/registry/storage/` | `services/registry/.private/registry-token` |
| CLI distribution | `tools/distribution/storage/` | — |

`local-layout.json` maps legacy `target/` locations to these owner roots. `owner-layout.json` corrects the former repository-level `storage/` layout, including the App cookie jar. Use only the plan matching the actual source locations; the tool never selects account identities or changes the contents of a store.

Inspect the plan without mutation:

```sh
python3 -B tools/storage/relocate.py tools/storage/local-layout.json
python3 -B tools/storage/relocate.py tools/storage/owner-layout.json
```

Applying requires explicit `--apply`, `--backup`, `--receipt`, and `--service-config` arguments. The configured listeners must be stopped. Check that prerequisite in a separate successful tool call before proceeding; a failed earlier shell command must never be followed by a mutation.

The tool records each file's relative name, byte length and SHA-256, verifies a backup before moving any source, and verifies the destination. It rejects symlinks, paths outside the workspace, overlapping destination roots, conflicting source/destination data, or an unmatched previous receipt. Owner `.private/` directories are separate from each complete store so receipt verification remains repeatable; private files keep their existing permissions. A matching receipt permits repeat verification. Failure rolls moved locations back in reverse order. Logs contain fingerprints, not file contents.

Byte equality is separate from the store's semantic validation of every revision, object hash and source/head relationship. Use the backend's offline history-preserving `adopt-project` operation for saved designer projects; App folder import starts a new account project's history.

```sh
python3 -B -m unittest discover -s tools/storage/tests
```

See [the App storage guide](../../apps/desen-app/docs/deployment.md) and [the ownership decision](../../docs/decisions/source-and-knowledge-architecture.md). After new writes, rollback preserves the newest storage and reverts code/configuration; it does not reactivate an old data backup.

## Explicit product-version migration

`migrate_versions.rs` is the separately authorized operator for renumbering owned development publications and saved designs. It reads verified recovery copies and replays every revision through `Store::create`, `create_named`, and `write`; it never writes history metadata by hand. Revision IDs, parent order, times, non-version labels, binary assets and engine compatibility remain intact. Product manifests, qualified owned pins, historical Desen delivery examples, publication labels and archive hashes follow the explicit catalog. Third-party versions remain unchanged.

Keep byte-for-byte originals in each owner's private recovery directory. A distinct read copy feeds the operator; only a sibling `staged/` directory receives transformed stores. The operator refuses an existing output and provides `--self-test` for source, metadata, asset, archive/hash and overwrite checks. The exact compiler/library inputs and pinned executable for the October migration are recorded in its evidence directory; that preparation is not a public product release.

After replay, `checkpoint_versions.rs` appends one explicitly labelled Store checkpoint to each staged designer project without changing its source. Existing revision IDs and times remain available; the new head makes an editor holding an old pre-migration revision fail its optimistic Save check. Registry histories do not receive a checkpoint. Checkpoint receipts distinguish the original head from the staged head and the additional migration revision.

`activate_version_migration.py PRIVATE_PLAN --prepare READY_JSON` verifies originals, backups, every staged historical object and the zero-major policy, then creates a private activation plan and a public summary containing tree inventory hashes. Activation requires the matching ready receipt and stopped configured listeners:

```sh
python3 -B tools/storage/activate_version_migration.py /absolute/private/activation-plan.json \
  --activate --ready /absolute/evidence/ready.json \
  --receipt /absolute/evidence/activation.json \
  --service-config /absolute/development/portfolio.json
```

All original and staged fingerprints are checked before the first rename. Original live trees are retained under `retired-live/`; an ordinary failure reverses completed renames. A private journal records activation or rollback. Never activate an old backup after new user writes. Source mappings and dated receipts describe this authorized conversion; previous successful checks are not represented as having tested rewritten bytes.

## Build evidence

Build output and historical evidence have separate size inventories:

```sh
python3 -B tools/storage/audit_target.py > artifacts/target-sizes.json
```

The audit includes the framework's root `target/`, each independent consumer's direct `target/` under `apps/<owner>/` or `apps/trials/<owner>/`, and retired evidence in `artifacts/legacy-target/`. Consumer discovery checks the direct source/package/deployment markers; it does not recursively discover outputs in installed SDKs or arbitrary source folders. The audit reads file metadata without following symlinks or removing files. Logical lengths, allocated blocks and unique inodes are reported separately; live builds and APFS compression or snapshots can change actual free space. An audit is not a deletion plan.

The 2026-10-21 cleanup moved historical `target/<path>` evidence to `artifacts/legacy-target/<path>`. Its complete SHA-256 manifest is `artifacts/20261021-source-architecture/target-retirement-manifest.jsonl.gz`; path map, inactivity check, execution script and receipts are under the same directory as `target-*` and `archive_target.py`. Preserved Cargo helper executables and logs are listed in `retained-cache-tools.json`. The original receipt's manifest hash identifies the gzip-decoded bytes; `target-manifest-compression.json` records both compressed and original hashes, byte comparison and record counts. The receipt distinguishes relocation from cache reclamation. Current Cargo outputs and active builds remain in their owning workspace's `target/`; application runtime builds belong to that application's own `target/`.

Query the manifest without creating another large decoded copy:

```sh
gzip -dc artifacts/20261021-source-architecture/target-retirement-manifest.jsonl.gz | rg '"status": "delete_cache"'
```

## Verified local evidence backup

`backup_evidence.py` creates a separate, explicitly selected evidence snapshot. Stop writers to the source first. The default command only inventories and plans; the destination's parent must already exist as an ordinary directory outside the source. Create that parent with private permissions, then select a new final destination for each snapshot:

```sh
python3 -B tools/storage/backup_evidence.py snapshot \
  --source /absolute/project/artifacts \
  --destination /absolute/DesenBackups/evidence-20261022
python3 -B tools/storage/backup_evidence.py snapshot \
  --source /absolute/project/artifacts \
  --destination /absolute/DesenBackups/evidence-20261022 --apply
python3 -B tools/storage/backup_evidence.py verify /absolute/DesenBackups/evidence-20261022
```

The default apply mode calls macOS's native `clonefile(2)` for each regular file: APFS copy-on-write cloning either succeeds or reports an error, without a silent full-copy fallback. It deliberately does not use `cp -c`, whose documented behavior can fall back to an ordinary copy. `--copy-mode copy` explicitly requests an ordinary portable copy, useful for small fixtures; it is not an automatic recovery from failed cloning. A clone is a separate file whose later edits and deletion do not change the source. A snapshot on the same physical disk does **not** protect against disk loss, device theft or a failure of that filesystem; no Time Machine or remote backup is configured by this tool.

The private `0700` snapshot contains `data/`, a `0600` manifest and a `0600` verification receipt. The manifest records every regular file's SHA-256, length and mode, directory modes, and symlinks as their original inert link text. Historical absolute, external or dangling links are preserved without following them: the bytes of their outside targets are not included. Source/destination path components cannot themselves be symlinks. Special files are rejected. The verifier hashes the actual snapshot and checks its inventory and manifest receipt; it does not require the source to remain available.

Apply compares source contents and file identities before and after copying, verifies the copied bytes, modes and link text, then exclusively renames the completed private staging directory to its final name. An existing destination is never replaced. A caught failure leaves a private `.<name>.partial-*` directory and `failure.json`; it is not a successful backup and is not automatically deleted. Verification detects accidental corruption; these local receipts are not signed proof against an attacker who can rewrite both data and manifest. Writers must remain stopped during the operation; this is not a transactional snapshot of an actively changing service. The tool never deletes source data or older backups, schedules jobs, changes global settings, or chooses a retention policy.

### Retaining evidence without repeated full copies

Keep committed code in Git and push validated commits only within the founder's approved repository and branch. Git does not preserve ignored proof executables, account projects, designer history or private runtime data. Those retain their own verified recovery paths.

After one verified base snapshot, package only newly closed evidence and the source commit/patch needed to bind it. An incremental snapshot must name and retain its required base; it is not a standalone full backup. Do not copy a growing evidence tree or a build cache again at every checkpoint.

An old snapshot may be retired only after checking its entire actual inventory, hashes, bytes, modes and link text, and verifying an exact retained superset. Preserve its original manifest and receipt in a separate catalog and record how its cutoff is reconstructed. Check that no process uses the exact removal roots. Unique evidence and user-data snapshots are not redundant merely because their names or dates look old. Record actual volume free space before and after cleanup: APFS shared blocks mean logical duplicate bytes are not physical bytes reclaimed. Historical receipts remain immutable; a separate retirement record explains a deliberately removed path.
