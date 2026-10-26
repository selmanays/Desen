#!/usr/bin/env python3
"""Generate this application's developer-owned HTTP bindings."""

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
        "export-project": ("get", "/app/v1/projects/{project}/export-link"),
        "publish": ("post", "/app/v1/projects/{project}/publish"),
        "publish-targets": ("get", "/app/v1/projects/{project}/targets"),
        "set-publish-targets": ("put", "/app/v1/projects/{project}/targets"),
        "publication-archive": ("get", "/app/v1/publications/{owner}/{name}/{version}/archive-file"),
    }
    ai_errors = {**errors, "invalid-input": [400, 409], "unavailable": [502, 503, 504]}
    ai_paths = {
        "ai-providers": ("get", "/app/v1/ai/providers"),
        "ai-connections": ("get", "/app/v1/ai/connections"),
        "ai-usage": ("get", "/app/v1/ai/usage"),
        "ai-auth-start": ("post", "/app/v1/ai/auth"),
        "ai-auth-status": ("post", "/app/v1/ai/auth/{login}/status"),
        "ai-auth-cancel": ("post", "/app/v1/ai/auth/{login}/cancel"),
        "ai-disconnect": ("post", "/app/v1/ai/connections/{connection}/disconnect"),
        "ai-start": ("post", "/app/v1/ai/designs"),
        "ai-status": ("post", "/app/v1/ai/designs/{job}/status"),
        "ai-applied": ("post", "/app/v1/ai/designs/{job}/applied"),
        "ai-cancel": ("post", "/app/v1/ai/designs/{job}/cancel"),
        "ai-release": ("post", "/app/v1/ai/designs/{job}/release"),
        "ai-editor-open": ("post", "/app/v1/ai/editors"),
        "ai-editor-renew": ("post", "/app/v1/ai/editors/{editor}/renew"),
        "ai-editor-close": ("post", "/app/v1/ai/editors/{editor}/close"),
    }
    actions = {name: {method: path, "errors": errors} for name, (method, path) in paths.items()}
    actions.update({name: {method: path, "errors": ai_errors} for name, (method, path) in ai_paths.items()})
    actions["ai-start"]["params"] = {"preference": "header:Prefer"}
    return {
        "desen": 1, "package": "desen/playground", "api": origin,
        "cookies": True, "headers": {"X-Desen-Client": "native"}, "media": [origin],
        "data": {},
        "actions": actions,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=["app"])
    parser.add_argument("output", type=Path)
    parser.add_argument("--origin", default="https://desen.app")
    args = parser.parse_args()
    args.output.write_text(json.dumps(app(args.origin), indent=2) + "\n")
