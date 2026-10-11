# From design to running product

Design the screens, templates and interactions in [Desen App](https://desen.app). A published package contains the design and its contracts. Your development project connects those contracts to your backend.

## Pull, connect, run

1. Publish the design from Desen App.
2. Run `desen pull owner/name` in an empty directory.
3. Fill the generated `bindings.json` with your API origin and endpoints.
4. Run `desen check --bindings bindings.json`, then `desen run`.
5. Register the connected build so future pulls can update its source.

```sh
DESEN_REGISTRY_TOKEN=your-token desen register
```

The registry token authorizes registration. It is not an application user's session token. Your backend owns user authentication and business data.

## Keep each part in its place

| Location | Purpose |
| --- | --- |
| `desen.package/` | Published design source and contracts |
| `bindings.json` | Your backend connections, beside the package |
| Designer project's `history/` | Durable saves, beside its source package |

Developer pulls contain source and bindings. Designer history belongs to the original saved project and is not copied into a developer pull. In the designer, Save now writes the design and its history together.

## Receive design updates

After registering, pull again from the same development directory:

```sh
desen pull
```

A registered update replaces the published source and preserves your binding file. A pull refuses to overwrite locally changed source. Return design changes to the designer project and publish a new version.

Read the Bindings tab to connect your contracts.
