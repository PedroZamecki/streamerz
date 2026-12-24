#!/usr/bin/env python3
"""Sync and verify the bundled browser extensions and the bridge protocol with ../streamerz-extension.

Without options it checks that src/tiktok_bridge.rs speaks protocol v2 as the sibling repository's schema
describes it, that the build there matches its checksums, and that assets/tiktok-extension and
assets/moderation-extension are exactly that build. --sync copies the build into assets/ first.

Locates the sibling streamerz-extension repository (supporting git worktrees via
--git-common-dir). When the sibling repository is absent, exits cleanly with a
SKIP message unless --strict-missing is passed.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent


def _candidate_repo_roots(root: Path = ROOT) -> list[Path]:
    roots: list[Path] = [root.parent]
    try:
        proc = subprocess.run(
            ["git", "rev-parse", "--git-common-dir"],
            cwd=root,
            capture_output=True,
            text=True,
            timeout=5,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            common = Path(proc.stdout.strip())
            if not common.is_absolute():
                common = (root / common).resolve()
            else:
                common = common.resolve()
            main_parent = common.parent.parent
            if main_parent not in roots:
                roots.append(main_parent)
    except (OSError, subprocess.SubprocessError):
        pass
    return roots


def find_extension_repo(override: Path | None = None) -> Path | None:
    if override is not None:
        return override if override.is_dir() else None
    env_val = os.environ.get("STREAMERZ_EXTENSION_DIR", "").strip()
    if env_val:
        p = Path(env_val)
        return p if p.is_dir() else None
    candidates = [
        parent / "streamerz-extension"
        for parent in _candidate_repo_roots()
        if (parent / "streamerz-extension").is_dir()
    ]
    for cand in candidates:
        if (cand / "protocol" / "v2.schema.json").is_file():
            return cand
    return candidates[0] if candidates else None


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def verify_desktop_protocol(schema_path: Path) -> list[str]:
    errors: list[str] = []
    bridge_rs = ROOT / "src" / "tiktok_bridge.rs"
    if not bridge_rs.is_file():
        return ["Missing src/tiktok_bridge.rs"]

    try:
        schema = json.loads(schema_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return [f"Failed to read {schema_path}: {exc}"]

    text = bridge_rs.read_text(encoding="utf-8")
    m = re.search(r"const\s+PROTOCOL:\s*u64\s*=\s*(\d+)\s*;", text)
    if not m:
        errors.append("Could not find PROTOCOL constant in src/tiktok_bridge.rs")
    else:
        desktop_proto = int(m.group(1))
        schema_proto = (((schema.get("$defs") or {}).get("hello") or {}).get("properties") or {}).get("protocol", {}).get("const")
        if schema_proto != desktop_proto:
            errors.append(f"Protocol mismatch: v2.schema.json={schema_proto} vs tiktok_bridge.rs={desktop_proto}")

    for op in ("hello_ack", "hello_refused", "pong", "desktop_state"):
        if f'"{op}"' not in text:
            errors.append(f"src/tiktok_bridge.rs missing protocol v2 message {op!r}")

    return errors


def verify_dist_checksums(ext_dir: Path) -> list[str]:
    errors: list[str] = []
    dist_dir = ext_dir / "dist"
    checksums_path = dist_dir / "manifest-checksums.json"
    if not checksums_path.is_file():
        return []
    try:
        data = json.loads(checksums_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return [f"Failed to parse {checksums_path}: {exc}"]
    if not isinstance(data, dict):
        return [f"Unexpected checksums format in {checksums_path}"]

    builds = data.get("builds")
    if isinstance(builds, dict):
        for build_name, files in builds.items():
            if not isinstance(files, dict):
                continue
            for rel, expected in files.items():
                if not isinstance(expected, str):
                    continue
                target = dist_dir / build_name / rel
                if not target.is_file():
                    errors.append(f"Missing dist artifact referenced by manifest-checksums.json: {build_name}/{rel}")
                    continue
                actual = sha256_file(target)
                if actual != expected:
                    errors.append(f"SHA-256 mismatch for {build_name}/{rel}: expected {expected}, got {actual}")

    zips = data.get("zips")
    if isinstance(zips, dict):
        for zip_name, meta in zips.items():
            if not isinstance(meta, dict):
                continue
            expected = meta.get("sha256")
            if not isinstance(expected, str):
                continue
            target = dist_dir / zip_name
            if not target.is_file():
                errors.append(f"Missing dist archive referenced by manifest-checksums.json: {zip_name}")
                continue
            actual = sha256_file(target)
            if actual != expected:
                errors.append(f"SHA-256 mismatch for {zip_name}: expected {expected}, got {actual}")
            expected_size = meta.get("size")
            if isinstance(expected_size, int) and target.stat().st_size != expected_size:
                errors.append(f"Size mismatch for {zip_name}: expected {expected_size}, got {target.stat().st_size}")

    return errors


TIKTOK_DST = ROOT / "assets" / "tiktok-extension"
MOD_DST = ROOT / "assets" / "moderation-extension"
# Files that exist only in the bundled copy: the Firefox manifest comes from the firefox build, which
# also ships its own background page.
FIREFOX_ONLY = {"manifest.firefox.json", "tiktok/background.html"}


def _tree(root: Path) -> dict[str, Path]:
    return {p.relative_to(root).as_posix(): p for p in sorted(root.rglob("*")) if p.is_file()}


def expected_assets(dist: Path) -> dict[Path, dict[str, Path]]:
    """What assets/ should hold, per bundled folder, from a streamerz-extension build."""
    tiktok = _tree(dist / "chromium-tiktok")
    firefox = dist / "firefox-tiktok"
    tiktok["manifest.firefox.json"] = firefox / "manifest.json"
    tiktok["tiktok/background.html"] = firefox / "tiktok" / "background.html"
    return {TIKTOK_DST: tiktok, MOD_DST: _tree(dist / "chromium-moderation")}


def verify_assets(dist: Path) -> list[str]:
    """The bundled extension files are byte for byte the sibling repository's build."""
    errors: list[str] = []
    for needed in ("chromium-tiktok", "firefox-tiktok", "chromium-moderation"):
        if not (dist / needed).is_dir():
            return [f"Missing extension build folder: {dist / needed}"]
    for dst, files in expected_assets(dist).items():
        have = _tree(dst) if dst.is_dir() else {}
        for rel, src in files.items():
            if not src.is_file():
                errors.append(f"Missing in the extension build: {src}")
            elif rel not in have:
                errors.append(f"{dst.name}/{rel} is missing (run dev/sync-extension.py --sync)")
            elif sha256_file(have[rel]) != sha256_file(src):
                errors.append(f"{dst.name}/{rel} differs from the extension build (run dev/sync-extension.py --sync)")
        for rel in sorted(set(have) - set(files)):
            errors.append(f"{dst.name}/{rel} is not part of the extension build")
    chrome = json.loads((TIKTOK_DST / "manifest.json").read_text(encoding="utf-8")) if (TIKTOK_DST / "manifest.json").is_file() else {}
    firefox = json.loads((TIKTOK_DST / "manifest.firefox.json").read_text(encoding="utf-8")) if (TIKTOK_DST / "manifest.firefox.json").is_file() else {}
    if chrome.get("version") != firefox.get("version"):
        errors.append(f"TikTok manifest versions differ: chromium={chrome.get('version')} firefox={firefox.get('version')}")
    return errors


def sync_assets(dist: Path) -> list[str]:
    """Replace the bundled extension folders with the sibling repository's build."""
    errors = []
    for needed in ("chromium-tiktok", "firefox-tiktok", "chromium-moderation"):
        if not (dist / needed).is_dir():
            errors.append(f"Missing extension build folder: {dist / needed}")
    if errors:
        return errors
    for dst, files in expected_assets(dist).items():
        if dst.exists():
            shutil.rmtree(dst)
        for rel, src in files.items():
            if not src.is_file():
                errors.append(f"Missing in the extension build: {src}")
                continue
            target = dst / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, target)
    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Verify or sync Streamerz browser extension protocol and artifacts.")
    parser.add_argument("--extension-dir", type=Path, default=None, help="Path to streamerz-extension repository")
    parser.add_argument("--sync", action="store_true", help="Replace assets/tiktok-extension and assets/moderation-extension with the sibling repository's build")
    parser.add_argument("--strict-missing", action="store_true", help="Fail instead of skipping if sibling repo is absent")
    args = parser.parse_args(argv)

    ext_dir = find_extension_repo(args.extension_dir)
    if ext_dir is None:
        msg = "SKIP: sibling streamerz-extension repository not found"
        if args.strict_missing:
            print(f"FAIL: {msg}", file=sys.stderr)
            return 1
        print(msg)
        return 0

    schema_path = ext_dir / "protocol" / "v2.schema.json"
    if not schema_path.is_file():
        print(f"FAIL: missing {schema_path}", file=sys.stderr)
        return 1

    errors = verify_desktop_protocol(schema_path)
    errors.extend(verify_dist_checksums(ext_dir))
    if args.sync and not errors:
        errors.extend(sync_assets(ext_dir / "dist"))
    if not errors and (ext_dir / "dist").is_dir():
        errors.extend(verify_assets(ext_dir / "dist"))

    if errors:
        for err in errors:
            print(f"FAIL: {err}", file=sys.stderr)
        return 1

    mode = "synced and verified" if args.sync else "verified"
    print(f"PASS: streamerz-extension protocol v2 and artifacts {mode} ({ext_dir})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
