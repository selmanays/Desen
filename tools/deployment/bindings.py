#!/usr/bin/env python3
"""Build developer-owned bindings for the published account App and docs site."""

import argparse
import json
from pathlib import Path


def app(origin):
    errors = {
        "invalid-input": [400, 422], "unauthorized": [401], "forbidden": [403],
        "not-found": [404], "too-large": [413], "rate-limited": [429],
        "unavailable": [503],
    }
    paths = {
        "current-user": ("get", "/app/v1/current-user"),
        "login": ("post", "/app/v1/login"),
        "logout": ("post", "/app/v1/logout"),
        "projects": ("get", "/app/v1/projects"),
        "create-project": ("post", "/app/v1/projects"),
        "open-project": ("get", "/app/v1/projects/{project}"),
        "save-project": ("put", "/app/v1/projects/{project}"),
        "project-history": ("get", "/app/v1/projects/{project}/history"),
        "read-revision": ("get", "/app/v1/projects/{project}/revisions/{revision}"),
        "export-project": ("get", "/app/v1/projects/{project}/export-file"),
        "publish": ("post", "/app/v1/projects/{project}/publish"),
        "publish-targets": ("get", "/app/v1/projects/{project}/targets"),
        "set-publish-targets": ("put", "/app/v1/projects/{project}/targets"),
        "publication-archive": ("get", "/app/v1/publications/{owner}/{name}/{version}/archive-file"),
    }
    return {
        "desen": 1, "package": "desen/playground", "api": origin,
        "cookies": True, "headers": {"X-Desen-Client": "native"},
        "data": {},
        "actions": {name: {method: path, "errors": errors} for name, (method, path) in paths.items()},
    }


def site(origin, docs=False):
    return {
        "desen": 1, "package": "desen/run-docs" if docs else "desen/run-site", "api": origin,
        "data": {},
        "actions": {"read-document": {"get": "/content/{document}.json"}} if docs else {},
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=["app", "run", "docs"])
    parser.add_argument("output", type=Path)
    parser.add_argument("--origin")
    args = parser.parse_args()
    origin = args.origin or ("https://desen.app" if args.kind == "app" else "https://desen.run")
    value = app(origin) if args.kind == "app" else site(origin, args.kind == "docs")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(value, indent=2) + "\n")
