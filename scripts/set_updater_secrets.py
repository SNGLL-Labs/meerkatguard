#!/usr/bin/env python3
"""Upload the Tauri updater signing keypair to GitHub Actions secrets.

Reads the private key from ~/.meerkatguard-updater/meerkatguard.key
(override with MEERKATGUARD_UPDATER_KEY) and the password from
MEERKATGUARD_UPDATER_PASSWORD. Secrets are sent via stdin to `gh` —
the key material itself is never printed, committed, or logged.

Usage:
  set MEERKATGUARD_UPDATER_PASSWORD=...   (cmd) / $env:... (powershell)
  python scripts/set_updater_secrets.py owner/repo
  (or set GH_REPO=owner/repo — no personal default is shipped)
"""
import os, pathlib, subprocess, sys

REPO = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("GH_REPO", "")
if not REPO or "/" not in REPO:
    sys.exit("usage: python scripts/set_updater_secrets.py owner/repo  (or set GH_REPO=owner/repo)")
key_path = pathlib.Path(
    os.environ.get("MEERKATGUARD_UPDATER_KEY")
    or (pathlib.Path.home() / ".meerkatguard-updater" / "meerkatguard.key")
)
password = os.environ.get("MEERKATGUARD_UPDATER_PASSWORD", "")
if not password and (pathlib.Path.home() / ".meerkatguard-updater" / "password.txt").exists():
    password = (pathlib.Path.home() / ".meerkatguard-updater" / "password.txt").read_text(encoding="utf-8").strip()
if not key_path.exists():
    sys.exit(f"signing key not found: {key_path}")
if not password:
    sys.exit("MEERKATGUARD_UPDATER_PASSWORD env var is required")

def set_secret(name: str, value: str) -> None:
    r = subprocess.run(
        ["gh", "secret", "set", name, "--repo", REPO],
        input=value, text=True, capture_output=True,
    )
    if r.returncode != 0:
        sys.exit(f"failed to set {name}: {r.stderr.strip()}")
    print(f"set secret {name} on {REPO}")

set_secret("TAURI_SIGNING_PRIVATE_KEY", key_path.read_text(encoding="utf-8"))
set_secret("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", password)
print("done — keep the local .key file + password backed up in a password manager")
