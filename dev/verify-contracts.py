#!/usr/bin/env python3
"""Cross-repository contract verification suite for Streamerz.

Verifies compatibility across sibling repositories when present:
1. Extension protocol schema and manifest CSP rules (streamerz-extension)
2. Kick VPS relay routes, env vars, deployment files and copy rules (streamerz-web/vps-relay)
3. Add-ons: each repository's release key is pinned here and its releases speak this Streamerz's protocol
4. Web Studio format-1 .streamerz overlay packages against desktop importer rules (streamerz-web)

Missing sibling repositories are skipped gracefully (useful in isolated CI) unless
--strict-missing is passed. Any contract mismatch fails strictly with a non-zero exit code.
"""

from __future__ import annotations

import argparse
import base64
from dataclasses import dataclass, field
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from typing import Any
import zipfile

ROOT = Path(__file__).resolve().parent.parent

MAX_ARCHIVE_BYTES = 128 * 1024 * 1024

EXPECTED_STUDIO_KINDS = (
    "clock",
    "goal",
    "now-playing",
    "starting-soon",
    "alert-card",
    "multi-chat",
    "camera-frame",
)

# Exact 36 setting kinds from src/groups.rs and docs/OVERLAYS.md.
VALID_SETTING_KINDS = frozenset({
    "text",
    "lines",
    "integer",
    "number",
    "slider",
    "boolean",
    "choice",
    "color",
    "font",
    "duration",
    "file",
    "platforms",
    "action",
    "list",
    "date",
    "time",
    "datetime",
    "range",
    "percent",
    "position",
    "size",
    "animation",
    "easing",
    "gradient",
    "textStyle",
    "sound",
    "event",
    "reward",
    "gift",
    "usergroup",
    "scene",
    "source",
    "code",
    "json",
    "button",
    "hidden",
})

# Exact 6 overlay permissions from src/overlays.rs and docs/OVERLAYS.md.
VALID_PERMISSIONS = frozenset({
    "chat.read",
    "alerts.read",
    "chat.send",
    "actions.run",
    "values.write",
    "voice.speak",
})

WINDOWS_RESERVED_STEMS = frozenset({
    "con", "prn", "aux", "nul",
    *(f"com{i}" for i in range(1, 10)),
    *(f"lpt{i}" for i in range(1, 10)),
})

VAR_NAME_RE = re.compile(r"^[A-Za-z0-9_]{1,64}$")
BAD_FILENAME_CHARS = set('<>:"|?*\\')
DASH_CHARS = ("\u2014", "\u2013")


@dataclass
class CheckResult:
    name: str
    status: str  # "PASS", "FAIL", "SKIP"
    details: str = ""
    errors: list[str] = field(default_factory=list)


def _candidate_repo_roots(root: Path = ROOT) -> list[Path]:
    """Return candidate parent folders that may hold sibling repositories."""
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


def find_sibling_repo(
    repo_name: str,
    preferred_subpaths: tuple[str, ...] = (),
    env_var: str | None = None,
    override: Path | None = None,
    root: Path = ROOT,
) -> Path | None:
    """Locate a sibling repository, supporting normal checkouts and git worktrees."""
    if override is not None:
        return override if override.is_dir() else None
    if env_var:
        env_val = os.environ.get(env_var, "").strip()
        if env_val:
            p = Path(env_val)
            return p if p.is_dir() else None

    candidates = [parent / repo_name for parent in _candidate_repo_roots(root) if (parent / repo_name).is_dir()]
    if not candidates:
        return None
    for subpath in preferred_subpaths:
        for cand in candidates:
            if (cand / subpath).exists():
                return cand
    return candidates[0]


# --- 1. Extension Protocol Contract ---


def validate_extension_protocol(schema: Any, desktop_protocol: int = 2) -> list[str]:
    """Validate streamerz-extension/protocol/v2.schema.json structure and message contracts."""
    errors: list[str] = []
    if not isinstance(schema, dict):
        return ["Schema root must be a JSON object"]

    if not isinstance(schema.get("$schema"), str) or not schema["$schema"]:
        errors.append("Schema missing $schema declaration")
    defs = schema.get("$defs")
    if not isinstance(defs, dict):
        return [*errors, "Schema missing $defs object"]

    # Protocol version bounds
    proto_def = defs.get("protocol")
    if not isinstance(proto_def, dict) or proto_def.get("type") != "integer" or int(proto_def.get("minimum", 0)) < 1:
        errors.append("$defs.protocol must be an integer with minimum >= 1")

    # Required message definitions and expected op values
    required_ops = {
        "hello": "hello",
        "helloAck": "hello_ack",
        "helloRefused": "hello_refused",
        "ping": "ping",
        "pong": "pong",
        "desktopState": "desktop_state",
    }
    for def_name, expected_op in required_ops.items():
        msg_def = defs.get(def_name)
        if not isinstance(msg_def, dict):
            errors.append(f"Missing required message definition: $defs.{def_name}")
            continue
        props = msg_def.get("properties")
        if not isinstance(props, dict):
            errors.append(f"$defs.{def_name} missing properties")
            continue
        op_prop = props.get("op")
        if not isinstance(op_prop, dict) or op_prop.get("const") != expected_op:
            errors.append(f"$defs.{def_name}.properties.op.const must be {expected_op!r}")

    # Specific field checks on hello, helloAck, helloRefused, pong
    hello = defs.get("hello")
    if isinstance(hello, dict):
        req_fields = set(hello.get("required") or [])
        missing = {"op", "token", "protocol", "version", "features"} - req_fields
        if missing:
            errors.append(f"$defs.hello missing required fields: {', '.join(sorted(missing))}")
        props = hello.get("properties") or {}
        if (props.get("protocol") or {}).get("const") != desktop_protocol:
            errors.append(f"$defs.hello.properties.protocol.const must be {desktop_protocol}")
        token_prop = props.get("token") or {}
        if token_prop.get("type") != "string" or not token_prop.get("pattern"):
            errors.append("$defs.hello.properties.token must be a pattern-constrained string")
        version_prop = props.get("version") or {}
        if version_prop.get("type") != "string" or not version_prop.get("pattern"):
            errors.append("$defs.hello.properties.version must be a pattern-constrained string")
        if hello.get("additionalProperties") is not False:
            errors.append("$defs.hello must set additionalProperties: false")

    hello_ack = defs.get("helloAck")
    if isinstance(hello_ack, dict):
        req_fields = set(hello_ack.get("required") or [])
        missing = {"op", "protocol", "minimum", "maximum", "features"} - req_fields
        if missing:
            errors.append(f"$defs.helloAck missing required fields: {', '.join(sorted(missing))}")

    hello_refused = defs.get("helloRefused")
    if isinstance(hello_refused, dict):
        req_fields = set(hello_refused.get("required") or [])
        if not {"op", "reason"}.issubset(req_fields):
            errors.append("$defs.helloRefused must require op and reason")
        reason_enum = set(((hello_refused.get("properties") or {}).get("reason") or {}).get("enum") or [])
        if not {"protocol", "pairing"}.issubset(reason_enum):
            errors.append("$defs.helloRefused.properties.reason.enum must include 'protocol' and 'pairing'")
        if hello_refused.get("additionalProperties") is not False:
            errors.append("$defs.helloRefused must set additionalProperties: false")

    pong = defs.get("pong")
    if isinstance(pong, dict):
        req_fields = set(pong.get("required") or [])
        if not {"op", "seq"}.issubset(req_fields):
            errors.append("$defs.pong must require op and seq")

    # Direction unions must wire all core messages
    to_desktop_refs = {
        item.get("$ref")
        for item in ((defs.get("toDesktop") or {}).get("anyOf") or [])
        if isinstance(item, dict)
    }
    for name in ("hello", "ping"):
        if f"#/$defs/{name}" not in to_desktop_refs:
            errors.append(f"$defs.toDesktop.anyOf missing $ref #/$defs/{name}")

    to_ext_refs = {
        item.get("$ref")
        for item in ((defs.get("toExtension") or {}).get("anyOf") or [])
        if isinstance(item, dict)
    }
    for name in ("helloAck", "helloRefused", "pong", "desktopState"):
        if f"#/$defs/{name}" not in to_ext_refs:
            errors.append(f"$defs.toExtension.anyOf missing $ref #/$defs/{name}")

    return errors


def validate_manifest_csp(manifest: Any, label: str) -> list[str]:
    """Validate an extension manifest enforces strict CSP (script-src 'self')."""
    errors: list[str] = []
    if not isinstance(manifest, dict):
        return [f"{label}: manifest must be a JSON object"]
    mv = manifest.get("manifest_version")
    csp = manifest.get("content_security_policy")
    if mv == 3:
        if not isinstance(csp, dict) or not isinstance(csp.get("extension_pages"), str):
            return [f"{label}: MV3 manifest must declare content_security_policy.extension_pages"]
        policy = csp["extension_pages"]
    elif mv == 2:
        if not isinstance(csp, str):
            return [f"{label}: MV2 manifest must declare string content_security_policy"]
        policy = csp
    else:
        return [f"{label}: unsupported manifest_version {mv!r}"]

    if "script-src 'self'" not in policy:
        errors.append(f"{label}: CSP must include \"script-src 'self'\" (got: {policy!r})")
    for forbidden in ("'unsafe-inline'", "'unsafe-eval'"):
        if forbidden in policy:
            errors.append(f"{label}: CSP must not allow {forbidden} (got: {policy!r})")
    return errors


def check_extension_contract(extension_dir: Path | None) -> CheckResult:
    if extension_dir is None:
        return CheckResult("extension-protocol", "SKIP", "streamerz-extension sibling repo not found")

    errors: list[str] = []
    schema_path = extension_dir / "protocol" / "v2.schema.json"
    if not schema_path.is_file():
        errors.append(f"Missing protocol schema: {schema_path}")
    else:
        try:
            schema = json.loads(schema_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            errors.append(f"Failed to parse {schema_path}: {exc}")
        else:
            errors.extend(validate_extension_protocol(schema, desktop_protocol=2))

    src_dir = extension_dir / "src"
    manifests = sorted(src_dir.rglob("manifest*.json")) if src_dir.is_dir() else []
    if not manifests:
        errors.append(f"No extension manifest files found under {src_dir}")
    for path in manifests:
        rel = str(path.relative_to(extension_dir))
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            errors.append(f"{rel}: invalid JSON ({exc})")
            continue
        errors.extend(validate_manifest_csp(data, rel))

    if errors:
        return CheckResult("extension-protocol", "FAIL", f"{len(errors)} issue(s) in {extension_dir}", errors)
    return CheckResult(
        "extension-protocol",
        "PASS",
        f"v2.schema.json + {len(manifests)} manifest(s) verified",
    )


# --- 2. Kick VPS Relay Contract ---


def _parse_env_example(text: str) -> set[str]:
    names: set[str] = set()
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        m = re.match(r"^([A-Z][A-Z0-9_]+)=", stripped)
        if m:
            names.add(m.group(1))
    return names


def _extract_server_env_vars(server_text: str) -> set[str]:
    """Extract env var names read inside readConfig() in server.mjs."""
    names: set[str] = set()
    # Scope to readConfig block when present
    start = server_text.find("export function readConfig")
    end = server_text.find("\n}", start) if start != -1 else -1
    block = server_text[start : end + 2] if start != -1 and end != -1 else server_text
    for m in re.finditer(r'\b(?:need|number)\(\s*"([A-Z][A-Z0-9_]+)"', block):
        names.add(m.group(1))
    for m in re.finditer(r"\benv\.([A-Z][A-Z0-9_]+)\b", block):
        names.add(m.group(1))
    return names


def validate_vps_relay(relay_dir: Path) -> list[str]:
    """Validate Kick VPS relay routes, dashes, env vars, Dockerfile and systemd unit."""
    errors: list[str] = []
    server_path = relay_dir / "server.mjs"
    env_path = relay_dir / ".env.example"
    docker_path = relay_dir / "Dockerfile"
    service_path = relay_dir / "streamerz-kick-relay.service"

    for required in (server_path, env_path, docker_path, service_path):
        if not required.is_file():
            errors.append(f"Missing required relay file: {required.name}")

    if server_path.is_file():
        server_text = server_path.read_text(encoding="utf-8")
        # Required literal routes
        for route in ("/api/v1/kick/events", "/api/v1/relay/status", "/api/v1/relay/test", "/healthz"):
            if f'"{route}"' not in server_text and f"'{route}'" not in server_text:
                errors.append(f"server.mjs missing route: {route}")

        # Verify FEED regex or explicit paths cover both /events/<id> and /follows/<id>
        feed_match = re.search(r"const\s+FEED\s*=\s*/((?:\\.|[^/\n])+)/([a-z]*)\s*;", server_text)
        if feed_match:
            pattern = feed_match.group(1).replace(r"\/", "/")
            try:
                feed_re = re.compile(pattern)
                for sample in ("/api/v1/desktop/kick/events/12345", "/api/v1/desktop/kick/follows/12345"):
                    if not feed_re.match(sample):
                        errors.append(f"server.mjs FEED regex does not match {sample}")
            except re.error as exc:
                errors.append(f"server.mjs FEED regex invalid: {exc}")
        else:
            for route in ("/api/v1/desktop/kick/events/", "/api/v1/desktop/kick/follows/"):
                if route not in server_text:
                    errors.append(f"server.mjs missing feed route: {route}")

        # Cross-check env vars in readConfig against .env.example
        if env_path.is_file():
            env_vars = _parse_env_example(env_path.read_text(encoding="utf-8"))
            server_vars = _extract_server_env_vars(server_text)
            missing_in_example = sorted(server_vars - env_vars)
            if missing_in_example:
                errors.append(f".env.example missing env vars used by server.mjs: {', '.join(missing_in_example)}")

            docker_text = docker_path.read_text(encoding="utf-8") if docker_path.is_file() else ""
            if docker_text:
                for key in ("HOST", "PORT", "DATA_DIR"):
                    if f"{key}=" not in docker_text:
                        errors.append(f"Dockerfile missing ENV {key}")
                    if key not in env_vars:
                        errors.append(f".env.example missing {key} referenced by Dockerfile")
                if "/healthz" not in docker_text:
                    errors.append("Dockerfile missing /healthz HEALTHCHECK")
                if "server.mjs" not in docker_text:
                    errors.append("Dockerfile does not reference server.mjs")

            service_text = service_path.read_text(encoding="utf-8") if service_path.is_file() else ""
            if service_text:
                if "EnvironmentFile=" not in service_text:
                    errors.append("streamerz-kick-relay.service missing EnvironmentFile=")
                if "DATA_DIR=" not in service_text:
                    errors.append("streamerz-kick-relay.service missing DATA_DIR=")
                elif "DATA_DIR" not in env_vars:
                    errors.append(".env.example missing DATA_DIR referenced by systemd service")
                if "server.mjs" not in service_text:
                    errors.append("streamerz-kick-relay.service does not execute server.mjs")

    # Zero em/en dashes across all text files in vps-relay/
    skip_dirs = {"node_modules", "data", ".git"}
    for path in sorted(relay_dir.rglob("*")):
        if not path.is_file():
            continue
        if any(part in skip_dirs for part in path.relative_to(relay_dir).parts):
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except UnicodeDecodeError:
            continue
        for lineno, line in enumerate(text.splitlines(), 1):
            if any(dash in line for dash in DASH_CHARS):
                rel = path.relative_to(relay_dir)
                errors.append(f"{rel}:{lineno}: contains forbidden em/en dash")

    return errors


def check_vps_relay_contract(web_dir: Path | None) -> CheckResult:
    if web_dir is None:
        return CheckResult("kick-vps-relay", "SKIP", "streamerz-web sibling repo not found")
    relay_dir = web_dir / "vps-relay"
    if not relay_dir.is_dir():
        return CheckResult("kick-vps-relay", "SKIP", f"vps-relay folder not present in {web_dir}")

    errors = validate_vps_relay(relay_dir)
    if errors:
        return CheckResult("kick-vps-relay", "FAIL", f"{len(errors)} issue(s) in {relay_dir}", errors)
    return CheckResult("kick-vps-relay", "PASS", "routes, env vars, Dockerfile, systemd unit and copy clean")


# --- 3. Web Studio -> Desktop Overlay Format-1 Contract ---


def valid_file_name(segment: str) -> bool:
    if not segment or segment in (".", "..") or len(segment) > 128:
        return False
    if segment.endswith(" ") or segment.endswith("."):
        return False
    if any(ord(ch) < 32 or ch in BAD_FILENAME_CHARS for ch in segment):
        return False
    stem = segment.split(".", 1)[0].lower()
    if stem in WINDOWS_RESERVED_STEMS:
        return False
    return True


def valid_file_path(name: str) -> bool:
    if not isinstance(name, str) or not name or len(name) > 255:
        return False
    if "\\" in name or "\x00" in name or name.startswith("/") or name.endswith("/"):
        return False
    parts = name.split("/")
    if len(parts) > 8:
        return False
    return all(valid_file_name(part) for part in parts)


def validate_format1_zip(
    zip_bytes: bytes,
    required_files: tuple[str, ...] = ("index.html", "overlay.css", "overlay.js"),
) -> list[str]:
    """Validate a format-1 .streamerz archive against Streamerz desktop importer rules."""
    errors: list[str] = []
    try:
        zf = zipfile.ZipFile(io.BytesIO(zip_bytes), "r")
    except (zipfile.BadZipFile, OSError) as exc:
        return [f"Invalid ZIP archive: {exc}"]

    with zf:
        entries: dict[str, bytes] = {}
        seen_lower: set[str] = set()
        total_size = 0

        for info in zf.infolist():
            arc_name = info.filename
            if info.is_dir():
                continue
            if "\\" in arc_name or arc_name.startswith("/") or "\x00" in arc_name:
                errors.append(f"Unsafe archive entry path: {arc_name!r}")
                continue
            parts = arc_name.split("/")
            if any(part in ("", ".", "..") for part in parts):
                errors.append(f"Path traversal or empty segment in archive entry: {arc_name!r}")
                continue
            lower = arc_name.lower()
            if lower in seen_lower:
                errors.append(f"Duplicate archive entry (case-insensitive): {arc_name!r}")
                continue
            seen_lower.add(lower)

            if arc_name not in ("template.json", "actions.json"):
                if not arc_name.startswith("files/"):
                    errors.append(f"Unexpected archive entry outside files/: {arc_name!r}")
                    continue
                inner = arc_name[len("files/") :]
                if not valid_file_path(inner):
                    errors.append(f"Invalid file path inside files/: {inner!r}")
                    continue

            data = zf.read(info)
            total_size += len(data)
            if total_size > MAX_ARCHIVE_BYTES:
                errors.append("Archive unpacked size exceeds 128 MiB limit")
                return errors
            entries[arc_name] = data

    # template.json
    if "template.json" not in entries:
        return [*errors, "Missing template.json"]
    try:
        about = json.loads(entries["template.json"].decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        return [*errors, f"template.json is not valid UTF-8 JSON: {exc}"]
    if not isinstance(about, dict):
        return [*errors, "template.json root must be a JSON object"]

    if about.get("format") != 1:
        errors.append(f"template.json format must be 1 (got {about.get('format')!r})")

    name = about.get("name")
    if not isinstance(name, str) or not name.strip() or len(name.strip()) > 200:
        errors.append("template.json name must be a non-empty string (<= 200 chars)")

    meta = about.get("meta")
    if not isinstance(meta, dict):
        errors.append("template.json missing meta object")
        return errors

    # meta.files
    meta_files = meta.get("files")
    declared_file_names: set[str] = set()
    if not isinstance(meta_files, list):
        errors.append("meta.files must be an array")
    else:
        seen_meta_files: set[str] = set()
        for idx, item in enumerate(meta_files):
            fname = item.get("name") if isinstance(item, dict) else None
            if not isinstance(fname, str) or not valid_file_path(fname):
                errors.append(f"meta.files[{idx}] has invalid file name: {fname!r}")
                continue
            low = fname.lower()
            if low in seen_meta_files:
                errors.append(f"Duplicate entry in meta.files: {fname!r}")
                continue
            seen_meta_files.add(low)
            declared_file_names.add(fname)
            if f"files/{fname}" not in entries:
                errors.append(f"Declared file missing from archive: files/{fname}")

    for req_file in required_files:
        key = f"files/{req_file}"
        if key not in entries:
            errors.append(f"Required overlay file missing: {key}")
        else:
            try:
                content = entries[key].decode("utf-8")
                if not content.strip():
                    errors.append(f"Required overlay file is empty: {key}")
            except UnicodeDecodeError:
                errors.append(f"Required overlay file is not valid UTF-8: {key}")

    # meta.template.pages
    tpl = meta.get("template")
    if not isinstance(tpl, dict):
        errors.append("meta.template must be an object")
    else:
        pages = tpl.get("pages")
        if not isinstance(pages, list) or not pages:
            errors.append("meta.template.pages must be a non-empty array")
        else:
            for idx, page in enumerate(pages):
                if not isinstance(page, dict):
                    errors.append(f"meta.template.pages[{idx}] must be an object")
                    continue
                pfile = page.get("file")
                if not isinstance(pfile, str) or f"files/{pfile}" not in entries:
                    errors.append(f"meta.template.pages[{idx}].file missing in files/: {pfile!r}")
                for dim in ("width", "height"):
                    val = page.get(dim)
                    if not isinstance(val, int) or isinstance(val, bool) or val <= 0 or val > 7680:
                        errors.append(f"meta.template.pages[{idx}].{dim} must be a positive integer (got {val!r})")

    # meta.variables
    variables = meta.get("variables")
    if variables is not None:
        if not isinstance(variables, list):
            errors.append("meta.variables must be an array")
        else:
            seen_vars: set[str] = set()
            for idx, var in enumerate(variables):
                if not isinstance(var, dict):
                    errors.append(f"meta.variables[{idx}] must be an object")
                    continue
                vname = var.get("name")
                if not isinstance(vname, str) or not VAR_NAME_RE.match(vname):
                    errors.append(f"meta.variables[{idx}] has invalid name: {vname!r}")
                elif vname in seen_vars:
                    errors.append(f"Duplicate variable in meta.variables: {vname!r}")
                else:
                    seen_vars.add(vname)
                label = var.get("label")
                if not isinstance(label, str) or not label.strip():
                    errors.append(f"Variable {vname!r} has no label")
                vkind = var.get("kind")
                if not isinstance(vkind, str) or vkind not in VALID_SETTING_KINDS:
                    errors.append(f"Variable {vname!r} has invalid kind: {vkind!r}")
                elif vkind == "choice":
                    opts = var.get("options")
                    if not isinstance(opts, list) or not opts:
                        errors.append(f"Choice variable {vname!r} must have non-empty options")
                elif vkind in ("slider", "range"):
                    vmin = var.get("min")
                    vmax = var.get("max")
                    if (
                        not isinstance(vmin, (int, float))
                        or isinstance(vmin, bool)
                        or not isinstance(vmax, (int, float))
                        or isinstance(vmax, bool)
                        or vmin >= vmax
                    ):
                        errors.append(f"{vkind} variable {vname!r} must have numeric min < max")
                    vstep = var.get("step")
                    if vstep is not None and (
                        not isinstance(vstep, (int, float)) or isinstance(vstep, bool) or vstep <= 0
                    ):
                        errors.append(f"{vkind} variable {vname!r} must have positive numeric step")

    # meta.permissions
    perms = meta.get("permissions")
    if perms is not None:
        if not isinstance(perms, list):
            errors.append("meta.permissions must be an array")
        else:
            seen_perms: set[str] = set()
            for perm in perms:
                if not isinstance(perm, str) or perm not in VALID_PERMISSIONS:
                    errors.append(f"Invalid permission in meta.permissions: {perm!r}")
                elif perm in seen_perms:
                    errors.append(f"Duplicate permission in meta.permissions: {perm!r}")
                else:
                    seen_perms.add(perm)

    # actions.json
    if "actions.json" not in entries:
        errors.append("Missing actions.json")
    else:
        try:
            actions = json.loads(entries["actions.json"].decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            errors.append(f"actions.json is not valid UTF-8 JSON: {exc}")
        else:
            if not isinstance(actions, dict) or not isinstance(actions.get("data"), dict):
                errors.append("actions.json must be an object containing a data object")
            else:
                data = actions["data"]
                for key in ("actions", "commands", "timers"):
                    if key in data and not isinstance(data[key], list):
                        errors.append(f"actions.json data.{key} must be an array")

    return errors


def check_studio_format1_contract(web_dir: Path | None) -> CheckResult:
    if web_dir is None:
        return CheckResult("studio-format1", "SKIP", "streamerz-web sibling repo not found")
    templates_js = web_dir / "src" / "lib" / "templates.js"
    if not templates_js.is_file():
        return CheckResult("studio-format1", "SKIP", f"templates.js not found in {web_dir}")
    if not (web_dir / "node_modules" / "fflate").is_dir():
        return CheckResult("studio-format1", "SKIP", f"node_modules/fflate not installed in {web_dir}")

    node_script = (
        "import { readFileSync } from 'node:fs';"
        "import { KINDS, FONT_FILES, createDraft, buildManifest, packageOverlay } from './src/lib/templates.js';"
        # The fonts the site puts in every package.
        "const fonts = Object.fromEntries(FONT_FILES.map((name) => [name, readFileSync('public/studio-fonts/' + name)]));"
        "const out = { kinds: KINDS, packages: {} };"
        "for (const kind of KINDS) {"
        "  const draft = createDraft(kind);"
        "  const zip = packageOverlay(draft, fonts);"
        "  out.packages[kind] = {"
        "    manifest: buildManifest(draft),"
        "    zipBase64: Buffer.from(zip).toString('base64')"
        "  };"
        "}"
        "process.stdout.write(JSON.stringify(out));"
    )
    try:
        proc = subprocess.run(
            ["node", "--input-type=module", "-e", node_script],
            cwd=web_dir,
            capture_output=True,
            text=True,
            timeout=30,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        return CheckResult("studio-format1", "FAIL", "Failed to execute Node template generator", [str(exc)])

    if proc.returncode != 0:
        err_msg = (proc.stderr or proc.stdout or f"exit {proc.returncode}").strip()
        return CheckResult("studio-format1", "FAIL", "Node template generator failed", [err_msg])

    try:
        payload = json.loads(proc.stdout)
    except json.JSONDecodeError as exc:
        return CheckResult("studio-format1", "FAIL", "Invalid JSON from Node template generator", [str(exc)])

    errors: list[str] = []
    kinds = payload.get("kinds") or []
    packages = payload.get("packages") or {}

    missing_kinds = [k for k in EXPECTED_STUDIO_KINDS if k not in kinds]
    if missing_kinds:
        errors.append(f"templates.js missing expected Studio template kinds: {', '.join(missing_kinds)}")

    validated_count = 0
    for kind in kinds:
        entry = packages.get(kind)
        if not isinstance(entry, dict) or not isinstance(entry.get("zipBase64"), str):
            errors.append(f"{kind}: missing zipBase64 payload")
            continue
        zip_bytes = base64.b64decode(entry["zipBase64"])
        pkg_errors = validate_format1_zip(zip_bytes)
        for err in pkg_errors:
            errors.append(f"[{kind}] {err}")
        validated_count += 1

    if errors:
        return CheckResult("studio-format1", "FAIL", f"{len(errors)} issue(s) across {validated_count} template(s)", errors)
    return CheckResult("studio-format1", "PASS", f"{validated_count} Studio templates validated against format-1 rules")


# --- 4. Add-ons Contract ---


def validate_addons(repos: dict[str, Path], root: Path = ROOT) -> list[str]:
    """The keys and versions each add-on's repository releases with are the ones Streamerz accepts."""
    errors: list[str] = []
    pinned = json.loads((root / "assets/component-keys.json").read_text(encoding="utf-8"))
    source = (root / "src/addons.rs").read_text(encoding="utf-8")
    for addon, repo in repos.items():
        key = (repo / "release-key.pub").read_text(encoding="utf-8").strip()
        if key not in pinned.get(addon, {}).values():
            errors.append(f"{addon}: release-key.pub is not pinned in assets/component-keys.json")
        block = re.search(rf'id: "{re.escape(addon)}",.*?protocol: (\d+)', source, re.S)
        if block is None:
            errors.append(f"{addon}: not in src/addons.rs")
            continue
        spoken = int(block[1])
        if addon == "obs-module":
            text = (repo / "scripts/component.py").read_text(encoding="utf-8")
            limits = re.search(r'PROTOCOL = \{"min": (\d+), "max": (\d+)\}', text)
            header = (repo / "src/streamerz.h").read_text(encoding="utf-8")
            version = re.search(r"VERSION = (\d+);", header)
            if limits and version and int(version[1]) != int(limits[2]):
                errors.append(f"{addon}: the module answers version {version[1]} and its releases say {limits[2]}")
        else:
            text = (repo / "src/tiktok/protocol.js").read_text(encoding="utf-8")
            one = re.search(r"PROTOCOL = (\d+)", text)
            limits = one and re.match(r"(\d+)-(\d+)", f"{one[1]}-{one[1]}")
        if not limits or not int(limits[1]) <= spoken <= int(limits[2]):
            errors.append(f"{addon}: Streamerz speaks protocol {spoken}, its releases don't")
    return errors


def check_addons_contract(obs_dir: Path | None, extension_dir: Path | None) -> CheckResult:
    found = {"obs-module": obs_dir, "browser-extension": extension_dir}
    repos = {addon: path for addon, path in found.items() if path is not None}
    if len(repos) < len(found):
        missing = ", ".join(sorted(set(found) - set(repos)))
        return CheckResult("add-ons", "SKIP", f"sibling repo not found for {missing}")
    try:
        errors = validate_addons(repos)
    except OSError as exc:
        errors = [str(exc)]
    if errors:
        return CheckResult("add-ons", "FAIL", f"{len(errors)} issue(s)", errors)
    return CheckResult("add-ons", "PASS", "release keys pinned, protocols agree")


# --- 5. Face filters ---


def validate_face(repo: Path, root: Path = ROOT) -> list[str]:
    """The looks, the places and the words of the face filters are the same on both sides."""
    ours = (root / "crates/streamerz-common/src/faces.rs").read_text(encoding="utf-8")
    table = ours[ours.index("\nlooks! {"):ours.index("COLOURED")]
    looks = {name: line[0] for line in re.findall(r'^    "(\w+)": (.+);$', table, re.M) for name in re.findall(r'"(\w+)"', line[1])}
    made = {}
    for path in (repo / "face/looks").glob("*.json"):
        look = json.loads(path.read_text(encoding="utf-8"))
        made[look["id"]] = look["group"]
    errors = [f"{name}: {looks.get(name)} here, {made.get(name)} in the module" for name in sorted(looks.keys() | made.keys())
              if looks.get(name) != made.get(name)]
    face = (root / "src/core/face.rs").read_text(encoding="utf-8")
    places = re.findall(r'"(\w+)"', re.search(r"PLACES: &\[&str\] = &\[(.*?)\];", face, re.S)[1])
    theirs = re.findall(r'\{"(\w+)", \{\d', (repo / "face/look.h").read_text(encoding="utf-8"))
    if sorted(places) != sorted(theirs):
        errors.append(f"places: {sorted(set(places) ^ set(theirs))}")
    words = [(word, int(bit)) for word, bit in re.findall(r'\("(\w+)", (\d+), \d+, "Obs', face)]
    names = re.findall(r'"(\w+)"', re.search(r"names\[\] = \{(.*?)\}", (repo / "face/tracking.h").read_text(encoding="utf-8"))[1])
    if words != [(word, 1 << at) for at, word in enumerate([*names, "found", "lost"])]:
        errors.append(f"words: {words} here, {names} in the module")
    return errors


def check_face_contract(obs_dir: Path | None) -> CheckResult:
    if obs_dir is None or not (obs_dir / "face/looks").is_dir():
        return CheckResult("face-filters", "SKIP", "sibling repo not found, or without the face filters")
    try:
        errors = validate_face(obs_dir)
    except (OSError, TypeError, KeyError, ValueError) as exc:
        errors = [f"can't be read: {exc}"]
    if errors:
        return CheckResult("face-filters", "FAIL", f"{len(errors)} issue(s)", errors)
    return CheckResult("face-filters", "PASS", "looks, places and words agree")


def run_all_contracts(
    web_dir: Path | None = None,
    extension_dir: Path | None = None,
    strict_missing: bool = False,
    obs_dir: Path | None = None,
) -> list[CheckResult]:
    resolved_ext = find_sibling_repo(
        "streamerz-extension",
        preferred_subpaths=("protocol/v2.schema.json",),
        env_var="STREAMERZ_EXTENSION_DIR",
        override=extension_dir,
    )
    resolved_web = find_sibling_repo(
        "streamerz-web",
        preferred_subpaths=("vps-relay/server.mjs", "node_modules/fflate", "src/lib/templates.js"),
        env_var="STREAMERZ_WEB_DIR",
        override=web_dir,
    )
    resolved_obs = find_sibling_repo(
        "streamerz-obs",
        preferred_subpaths=("scripts/component.py",),
        env_var="STREAMERZ_OBS_DIR",
        override=obs_dir,
    )
    # If preferred web_dir has vps-relay but not node_modules, keep them cleanly resolvable.
    results = [
        check_extension_contract(resolved_ext),
        check_vps_relay_contract(resolved_web),
        check_studio_format1_contract(resolved_web),
        check_addons_contract(resolved_obs, resolved_ext),
        check_face_contract(resolved_obs),
    ]
    if strict_missing:
        for res in results:
            if res.status == "SKIP":
                res.status = "FAIL"
                res.errors.append(f"Strict mode: {res.details}")
    return results


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Verify cross-repository contracts for Streamerz.")
    parser.add_argument("--web-dir", type=Path, default=None, help="Path to streamerz-web repository")
    parser.add_argument("--extension-dir", type=Path, default=None, help="Path to streamerz-extension repository")
    parser.add_argument("--strict-missing", action="store_true", help="Fail instead of skipping if a sibling repo is absent")
    parser.add_argument("--json", action="store_true", help="Print machine-readable JSON output")
    args = parser.parse_args(argv)

    results = run_all_contracts(
        web_dir=args.web_dir,
        extension_dir=args.extension_dir,
        strict_missing=args.strict_missing,
    )

    passed = sum(1 for r in results if r.status == "PASS")
    failed = sum(1 for r in results if r.status == "FAIL")
    skipped = sum(1 for r in results if r.status == "SKIP")

    if args.json:
        print(
            json.dumps(
                {
                    "passed": passed,
                    "failed": failed,
                    "skipped": skipped,
                    "checks": [
                        {"name": r.name, "status": r.status, "details": r.details, "errors": r.errors}
                        for r in results
                    ],
                },
                indent=2,
            )
        )
    else:
        for r in results:
            print(f"[{r.status}] {r.name}: {r.details}")
            for err in r.errors:
                print(f"  - {err}")
        print(f"SUMMARY passed={passed} failed={failed} skipped={skipped}")

    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
