# Desen registry deployment bundle

This bundle contains the registry binary for the Rust host shown in its parent
folder, example Linux service/proxy configuration, and file checksums. Build it
on the target operating system and architecture with `sh services/registry/release.sh`.
A macOS binary cannot serve as the Linux deployment artifact.

The registry is a stateful service. `--root` needs a persistent filesystem; back up
that complete directory, including publication history and registered app builds.
A restart keeps the same publications and exact binding registrations. Keep the
registry token in a separate file readable only by the service account. Never
include the token, bindings or live registry data in this bundle or a web folder.
The current service uses one operator token; account and per-owner authorization
are a separate product stage.

The example service binds to `127.0.0.1:8000`. A trusted HTTPS reverse proxy is the
only public entry point. Set `--public-url https://REGISTRY_DOMAIN/` on the registry
so publication receipts advertise the externally reachable address. Without it,
receipts use the actual loopback listener address. Replace `REGISTRY_DOMAIN`, supply its real TLS certificate,
and keep the backend unavailable from the internet. The proxy supplies the
loopback Host header and removes Origin because the public host boundary belongs
to that proxy. Publication and app-build registration still require the bearer
token. This example supports CLI distribution; browser cross-origin release
polling needs a separately configured CORS policy. When the proxy serves the
registry together with the app pages on one origin and forwards `Origin`, start
the registry with `--origin <that origin>` (written as browsers send it); requests
with that exact `Origin` pass the host guard, every other one is still refused,
and publication still requires the token. The local launcher does this for
`http://127.0.0.1:8000`.

Installation requires a target host, DNS name, persistent disk, TLS certificate,
service account, token and an approved deployment. Those resources are not
created by this bundle. The service and nginx examples are reviewable templates;
validate their paths and permissions on the selected host before enabling them.

Standalone CLI files are built separately with `sh tools/distribution/build.sh`.
The local output belongs to `tools/distribution/storage/`, separately from
`services/registry/storage/` and `services/registry/.private/registry-token`.
Copy the prepared CLI files to `/opt/desen-distribution/storage/`
and add `--cli-releases /opt/desen-distribution/storage` to the service command.
The example unit contains this flag. Keep the versioned artifacts immutable and
read-only; they are separate from live publication data and credentials. Only
explicit installer, manifest, checksum and archive paths are served.

Endpoints:

- `GET /install.sh`: standalone installer.
- `GET /releases/<version>/manifest.json`, `SHA256SUMS` and target `.tar.gz`: standalone release files.
- `POST /v1/publications`: authenticated immutable publication.
- `GET /v1/packages/owner/name[?version=x.y.z]`: verified published source.
- `POST /v1/builds`: authenticated `{identity, engine, bindings}` registration.
- `POST /v1/releases`: `{identity, engine, bindingsHash}` compatible release lookup.

GitHub repository connection, automatic PRs for missing bindings, browser/native
launch-time polling, and user accounts are not implemented by this local service.

Configuration references: [nginx proxy headers](https://nginx.org/en/docs/http/ngx_http_proxy_module.html#proxy_set_header),
[systemd service execution](https://github.com/systemd/systemd/blob/main/man/systemd.exec.xml).
