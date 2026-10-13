# What is Desen?

Desen is an executable interface design system. A designer creates screens, reusable templates, interactions and state in [Desen App](https://desen.app). The same design runs in the Desen engine. A developer connects its contracts to a backend and runs the published package.

The design is the interface source. It carries the layout and behavior; you do not rebuild the screens in a frontend framework.

## Designer and developer

The designer owns the experience: what appears on screen, how it responds, and which data and actions it needs. Save now keeps the designer project's source and durable revision history together. Publish selects a saved revision and returns a command the developer can copy.

The developer owns the backend connections. Pull creates `desen.package/` and a separate `bindings.json` skeleton. Fill that file with your API origin and endpoint mappings when the design uses a backend, then validate and run the package.

## Start with a published design

1. [Install the standalone CLI](https://desen.run/docs/install).
2. Copy the pull command from the designer's publication and run it from your repository root.
3. Connect any required contracts in `bindings.json` and validate the result.
4. Run `desen run` and open the local address it prints.

```sh
desen pull owner/name
desen check
desen run
```

`owner/name` stands for the package identity supplied by the designer. The public registry at `https://desen.run/` is the default. Keep a copied `--registry` option when a publication uses another registry.

## What each file contains

| Location | Owner and purpose |
| --- | --- |
| `desen.package/` | Designer-owned screens, templates, interactions and contracts |
| `bindings.json` | Developer-owned API connections, beside the package |
| Designer project's `history/` | Durable revisions, beside the designer's source |

Developer pulls contain the published source and binding skeleton. They do not copy the designer's history. Your backend keeps authentication, business data and storage.

## Current release

The standalone release is verified on Apple Silicon macOS and x64 GNU/Linux. Its browser runtime runs a pulled design locally. It needs no Node, npm, Python or Rust toolchain. Windows and mobile distributions are not available yet.

The optional npm beta channel remains beta.7 and carries an older runtime. Use the current standalone release for the workflow in these docs.

Continue with [Install](https://desen.run/docs/install), [Workflow](https://desen.run/docs/workflow), or [Bindings](https://desen.run/docs/bindings).
