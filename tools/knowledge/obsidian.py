#!/usr/bin/env python3
"""Target a repository documentation vault without relying on its display name."""

import argparse
import csv
import io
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
    "tasks": ROOT / "apps/trials/tasks/docs",
    "release-card": ROOT / "apps/trials/release-card/docs",
}
TITLES = {"core": "Desen · Ana bilgi", "app": "Desen App · Bilgi",
          "docs": "Desen Docs · Bilgi", "run": "Desen Run · Bilgi",
          "tasks": "Tasks · Bilgi", "release-card": "Release card · Bilgi"}


def cli_executable():
    executable = os.environ.get("OBSIDIAN_CLI") or shutil.which("obsidian")
    bundled = Path("/Applications/Obsidian.app/Contents/MacOS/obsidian-cli")
    if not executable and bundled.is_file():
        executable = str(bundled)
    return executable


def process_state():
    if sys.platform in {"darwin", "linux"}:
        command = ["ps", "-axo", "comm="]
    elif sys.platform == "win32":
        command = ["tasklist", "/FO", "CSV", "/NH"]
    else:
        return "unknown", None, "process detection is unsupported on this platform"
    try:
        result = subprocess.run(command, capture_output=True, text=True, errors="replace", timeout=5)
        if result.returncode:
            return "unknown", command[0], "process inventory failed"
        if sys.platform == "win32":
            rows = list(csv.reader(io.StringIO(result.stdout)))
            if not rows or any(len(row) < 2 for row in rows):
                return "unknown", command[0], "process inventory was empty or malformed"
            names = [row[0].casefold() for row in rows]
        else:
            names = [line.strip().replace("\\", "/").rsplit("/", 1)[-1].casefold()
                     for line in result.stdout.splitlines() if line.strip()]
            if not names:
                return "unknown", command[0], "process inventory was empty"
    except (OSError, subprocess.TimeoutExpired, csv.Error) as error:
        return "unknown", command[0], f"cannot inspect processes: {error}"
    if any(name in {"obsidian", "obsidian.exe"} for name in names):
        return "running", command[0], None
    if any(name.startswith(("obsidian helper", "obsidian-helper")) or name in {"electron", "electron.exe"}
           for name in names):
        return "unknown", command[0], "helper or generic Electron processes do not confirm the Obsidian main process"
    return "not-running", command[0], None


def confirms_vault(reported, vault):
    path = Path(reported.strip())
    if not reported.strip() or not path.is_absolute():
        return False
    try:
        return path.is_dir() and path.samefile(vault)
    except (OSError, RuntimeError):
        return False


def status(scope, vault):
    process, method, error = process_state()
    result = {"scope": scope, "vault": str(vault), "process": process,
              "process_check": method, "status": "unknown", "access": None}
    if process == "unknown":
        result["error"] = error
        return result, 2
    if process == "not-running":
        result.update(status="closed", access="markdown")
        return result, 0
    result["status"] = "open-unavailable"
    try:
        executable = cli_executable()
        if not executable:
            raise ValueError("enable the official Obsidian CLI; OBSIDIAN_CLI may name its executable")
        config = json.loads(configuration().read_text())
        registrations = config.get("vaults", {})
        if not isinstance(registrations, dict) or any(not isinstance(value, dict) for value in registrations.values()):
            raise ValueError("invalid Obsidian vault registrations")
        target = f"vault={registration(vault, registrations)}"
        check = subprocess.run([executable, target, "vault", "info=path"], cwd=vault,
                               capture_output=True, text=True, timeout=5)
        if check.returncode or not confirms_vault(check.stdout, vault):
            raise ValueError("Obsidian did not confirm the requested vault path")
    except (OSError, ValueError, TypeError, AttributeError, KeyError, subprocess.TimeoutExpired) as failure:
        result["error"] = f"cannot use Obsidian for the requested vault: {failure}"
        return result, 1
    result.update(status="open-ready", access="obsidian")
    return result, 0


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
    try:
        bookmarks = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        if result.stdout.strip() != "No bookmarks found." or result.stderr.strip():
            raise ValueError("Obsidian did not return a bookmark list") from error
        count = subprocess.run([executable, target, "bookmarks", "total"],
                               cwd=vault, check=True, capture_output=True, text=True)
        if count.stdout.strip() != "0" or count.stderr.strip():
            raise ValueError("Obsidian did not confirm an empty bookmark list") from error
        bookmarks = []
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
    if args.command == "status":
        if args.arguments:
            parser.error("status takes no additional arguments")
        result, code = status(args.scope, vault)
        print(json.dumps(result, ensure_ascii=False))
        return code
    executable = cli_executable()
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
    if check.returncode or not confirms_vault(check.stdout, vault):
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
