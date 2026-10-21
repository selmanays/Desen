#!/usr/bin/env python3
"""Target a repository documentation vault without relying on its display name."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[2]
VAULTS = {
    "core": ROOT / "docs",
    "app": ROOT / "apps/desen-app/docs",
    "docs": ROOT / "apps/desen-docs/docs",
    "run": ROOT / "apps/desen-run/docs",
}
TITLES = {"core": "Desen · Ana bilgi", "app": "Desen App · Bilgi",
          "docs": "Desen Docs · Bilgi", "run": "Desen Run · Bilgi"}


def configuration():
    if sys.platform == "darwin":
        return Path.home() / "Library/Application Support/obsidian/obsidian.json"
    if sys.platform == "win32":
        return Path(os.environ["APPDATA"]) / "obsidian/obsidian.json"
    return Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "obsidian/obsidian.json"


def registration(vault, registrations):
    matches = [key for key, value in registrations.items()
               if Path(value.get("path", "")).resolve() == vault]
    if len(matches) != 1:
        raise ValueError(f"open {vault} as an Obsidian vault first")
    return matches[0]


def navigation(executable, target, vault, registrations):
    homes = []
    for scope, path in VAULTS.items():
        directory = path.resolve()
        registration(directory, registrations)
        home = directory / "README.md"
        if not home.is_file():
            raise ValueError(f"{scope} vault has no README.md")
        homes.append((TITLES[scope], "obsidian://open?path=" + quote(str(home), safe="")))
    result = subprocess.run([executable, target, "bookmarks", "verbose", "format=json"],
                            cwd=vault, check=True, capture_output=True, text=True)
    bookmarks = json.loads(result.stdout)
    if not isinstance(bookmarks, list):
        raise ValueError("Obsidian did not return a bookmark list")
    pending = []
    for title, url in homes:
        if any(item.get("type") == "url" and item.get("value") == url for item in bookmarks):
            continue
        if any(item.get("title") == title for item in bookmarks):
            raise ValueError(f"bookmark title '{title}' already points elsewhere; update it in Obsidian")
        pending.append((title, url))
    for title, url in pending:
        subprocess.run([executable, target, "bookmark", f"url={url}", f"title={title}"],
                       cwd=vault, check=True, capture_output=True, text=True)
    print(f"navigation: {len(pending)} added, {len(homes) - len(pending)} already present")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scope", choices=VAULTS)
    parser.add_argument("--path", action="store_true", help="Print the vault path without opening Obsidian")
    parser.add_argument("command", nargs="?")
    parser.add_argument("arguments", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    vault = VAULTS[args.scope].resolve()
    if args.path:
        print(vault)
        return 0
    if not args.command:
        parser.error("a CLI command or --path is required")
    executable = os.environ.get("OBSIDIAN_CLI") or shutil.which("obsidian")
    bundled = Path("/Applications/Obsidian.app/Contents/MacOS/obsidian-cli")
    if not executable and bundled.is_file():
        executable = str(bundled)
    if not executable:
        parser.error("enable the official Obsidian CLI; OBSIDIAN_CLI may name its executable")
    try:
        registrations = json.loads(configuration().read_text()).get("vaults", {})
    except (OSError, ValueError) as error:
        parser.error(f"cannot read Obsidian vault registrations: {error}")
    try:
        target = f"vault={registration(vault, registrations)}"
    except ValueError as error:
        parser.error(str(error))
    check = subprocess.run([executable, target, "vault", "info=path"], cwd=vault,
                           capture_output=True, text=True)
    if check.returncode or check.stdout.strip() != str(vault):
        parser.error("Obsidian did not confirm the requested vault path: " + check.stdout.strip())
    if args.command == "navigation":
        if args.arguments:
            parser.error("navigation takes no additional arguments")
        try:
            return navigation(executable, target, vault, registrations)
        except subprocess.CalledProcessError as error:
            parser.error(f"Obsidian bookmark command failed with exit code {error.returncode}")
        except (OSError, ValueError) as error:
            parser.error(f"cannot prepare local navigation: {error}")
    return subprocess.call([executable, target, args.command, *args.arguments], cwd=vault)


if __name__ == "__main__":
    raise SystemExit(main())
