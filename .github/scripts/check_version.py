#!/usr/bin/env python3
"""The version must be the same in package.json, Cargo.toml and tauri.conf.json, and CHANGELOG.md
must have an entry for it. Prints the version (used by the auto-tag workflow); exits 1 otherwise."""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DESK = ROOT / "apps" / "desktop"

pkg = json.loads((DESK / "package.json").read_text(encoding="utf-8"))["version"]
conf = json.loads((DESK / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))["version"]
cargo_text = (DESK / "src-tauri" / "Cargo.toml").read_text(encoding="utf-8")
m = re.search(r'(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"', cargo_text)
cargo = m.group(1) if m else ""

errors = []
if not re.fullmatch(r"\d+\.\d+\.\d+", conf):
    errors.append(f"tauri.conf.json version {conf!r} is not X.Y.Z")
if len({pkg, conf, cargo}) != 1:
    errors.append(f"versions differ: package.json={pkg} Cargo.toml={cargo} tauri.conf.json={conf}")
changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
if not re.search(rf"(?m)^## {re.escape(conf)}\b", changelog):
    errors.append(f"CHANGELOG.md has no '## {conf}' entry")
lock = json.loads((DESK / "package-lock.json").read_text(encoding="utf-8"))
if lock.get("version") not in (None, pkg):
    errors.append(f"package-lock.json version {lock.get('version')} != package.json {pkg}")

if errors:
    print("\n".join(errors), file=sys.stderr)
    sys.exit(1)
print(conf)
