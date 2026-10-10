# Connect your backend

A Desen contract names the data a design reads and the actions it invokes. A separate **binding file** maps those names to your HTTP API. Backend code stays in your development project.

## Declare the contract

For example, this site reads a Markdown document as text:

```desen
action read-document(document: text): text
```

A designed thing starts the read with `invoke read-document(document: $document)`. Its `network.response` handler stores the returned text in local state. Then `parse($markdown, markdown)` returns blocks with text and rich text runs. Ordinary templates choose how those blocks look.

## Supply the connection

Keep `bindings.json` beside `desen.package/`:

```json
{
  "desen": 1,
  "package": "desen/run-site",
  "api": "https://desen.run",
  "actions": {
    "read-document": {
      "get": "/content/{document}.json"
    }
  }
}
```

The document argument fills the path placeholder. The response is a JSON string containing the Markdown source. Desen parses and renders that text inside the design.

## Validate before running

```sh
desen check --bindings bindings.json
desen run --bindings bindings.json
```

Data contracts provide reactive reads; actions perform explicit requests, including this GET. A binding connects a declared contract to an endpoint, while your backend implements its authentication, validation and storage.

The published package carries the contract. Your registered development build keeps its own API connections when new design versions are pulled.

Use the Install or Workflow tabs above to continue.
