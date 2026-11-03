#!/usr/bin/env python3
"""Generate the font attribution and full licenses carried by every runtime."""
import argparse
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FONTS = ROOT / "crates/desen-core/fonts"
OUTPUTS = [FONTS / "THIRD-PARTY-NOTICES.txt",
           ROOT / "crates/desen-shell-web/web/THIRD-PARTY-NOTICES.txt"]


def generate():
    sources = json.loads((FONTS / "sources.json").read_text())
    records = sources["fonts_and_full_licenses"]
    result = ["Desen bundled font notices\n\n",
              "Unmodified Google Sans and Noto fonts: SIL Open Font License1.1.\n",
              "Unmodified Liberation Mono1.04: GPLv2 with font exception and additional terms.\n",
              "Unmodified OpenMoji16.0.0 font/artwork: CC BY-SA4.0.\n",
              "OpenMoji contributors and HfG Schwäbisch Gmünd: https://openmoji.org/\n",
              "https://github.com/hfg-gmuend/openmoji/tree/16.0.0\n",
              "https://creativecommons.org/licenses/by-sa/4.0/\n",
              "Font bytes and embedded original copyright/license tables are unchanged.\n",
              "No endorsement is implied. Full original license texts follow.\n\n"]
    for record in records:
        data = (FONTS / record["file"]).read_bytes()
        if len(data) != record["bytes"] or hashlib.sha256(data).hexdigest() != record["sha256"]:
            raise ValueError(f"font/license source differs: {record['file']}")
        if record["file"].endswith(".ttf"):
            result.append(f"{record['file']}\n  SHA256 {record['sha256']}\n  Source: {record['source']}\n")
    for record in records:
        if record["file"].startswith(("LICENSE.", "COPYING.")):
            result.extend([f"\n===== {record['file']} =====\n\n",
                           (FONTS / record["file"]).read_text().rstrip("\n") + "\n"])
    return "".join(result).encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    data = generate()
    for output in OUTPUTS:
        if args.check:
            if not output.is_file() or output.read_bytes() != data:
                parser.exit(1, f"font notices differ: {output.relative_to(ROOT)}\n")
        else:
            output.write_bytes(data)
    print("font notices: ok")


if __name__ == "__main__":
    main()
