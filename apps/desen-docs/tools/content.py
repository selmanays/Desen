#!/usr/bin/env python3
"""Package Markdown sources as JSON text responses for Desen data contracts."""

import argparse
import json
from pathlib import Path
import tempfile


def build_content(source: Path, output: Path) -> list[Path]:
    if not source.is_dir():
        raise ValueError(f"Content source is not a directory: {source}")
    documents = []
    for document in sorted(source.rglob("*.md")):
        if document.is_symlink():
            raise ValueError(f"Content source must be a regular file: {document}")
        relative = document.relative_to(source).with_suffix(".json")
        markdown = document.read_bytes().decode("utf-8")
        documents.append((relative, json.dumps(markdown, ensure_ascii=False) + "\n"))
    # Validate every source before replacing any previously generated response.
    for relative, payload in documents:
        destination = output / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        temporary = None
        try:
            with tempfile.NamedTemporaryFile(
                mode="w", encoding="utf-8", dir=destination.parent, delete=False
            ) as response:
                temporary = Path(response.name)
                response.write(payload)
            temporary.chmod(0o644)
            temporary.replace(destination)
        finally:
            if temporary is not None:
                temporary.unlink(missing_ok=True)
    return [relative for relative, _ in documents]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="directory containing Markdown source files")
    parser.add_argument("output", type=Path, help="directory for generated JSON responses")
    arguments = parser.parse_args()
    try:
        written = build_content(arguments.source, arguments.output)
    except (OSError, UnicodeError, ValueError) as error:
        parser.exit(1, f"Content build failed: {error}\n")
    print(f"Built {len(written)} Markdown responses in {arguments.output}")


if __name__ == "__main__":
    main()
