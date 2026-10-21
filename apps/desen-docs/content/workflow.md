# From design to running product

A published Desen package contains the interface source and its contracts. The designer continues to own that source. Your repository supplies the backend connections and runs the package with the Desen engine.

## 1. Design and publish

In [Desen App](https://desen.app), create the screens, reusable templates, state and interactions. Declare the data and actions the design needs from a backend. Save the project, then publish a saved revision. Share the publication's Copy command with the developer.

## 2. Pull the source

Run the copied command from the development repository root:

```sh
desen pull owner/name
```

The public registry is the default. If the copied command includes `--registry`, keep that option for later registration and pulls. Pull verifies the archive hash, package identity, publication version and engine requirement before writing source.

The first pull creates the source and binding skeleton immediately. The design's local interactions can run before a backend is connected. Requests to contracts without working bindings cannot complete successfully.

## 3. Connect and validate

Fill `bindings.json` with your API origin and the endpoints for the declared contracts. Your backend owns user authentication, validation, business logic and storage.

```sh
desen check --bindings bindings.json
desen run
```

The check validates the design and its connections. Run opens a local server using the CLI's installed web runtime; open the printed address in your browser. Keep backend credentials intended for the server on the server. Browser bindings are visible to the application.

## 4. Register and update

Register the build's exact binding file and engine with an authorized registry token:

```sh
export DESEN_REGISTRY_TOKEN=your-registry-token
desen register
desen pull
```

The registry token authorizes build registration. It is separate from an application user's login session. If you use another registry, pass its `--registry` address to both commands.

A later pull selects the newest publication compatible with the registered bindings and engine. It preserves your binding file byte for byte. A newer incompatible design does not replace the last compatible release. After changing bindings, register the build again before requesting its next update.

## Resolve a refused update

Pull refuses to overwrite locally changed source or a binding file that changes during the update. Keep your local work, return interface changes to the designer project, and publish a new version. Run the update from the repository root; the package folder cannot be the terminal's working directory during its atomic replacement.

`desen pull` updates your repository. An installed shell configured with a registry can separately request compatible published designs at startup, using its exact bindings, engine and platform. Preparing or pulling a package does not automatically deploy your backend or product, and automatic GitHub binding PRs are not implemented.

## Keep source, bindings and history separate

| Location | Purpose |
| --- | --- |
| `desen.package/` | Published interface source and contracts |
| `bindings.json` | Your backend connections, beside the package |
| Designer project's `history/` | Durable saves, beside its original source |

Developer pulls do not include designer history. App folder import creates a new account project from the source; the folder's history is retained in the original project. Save now writes new account revisions.

See [Bindings](https://desen.run/docs/bindings) for a complete HTTP example.
