import importlib.util
import io
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
import zipfile

SPEC = importlib.util.spec_from_file_location(
    "streamerz_verify_contracts",
    Path(__file__).with_name("verify-contracts.py"),
)
CONTRACTS = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = CONTRACTS
SPEC.loader.exec_module(CONTRACTS)


def _make_zip(entries: list[tuple[str, bytes]]) -> bytes:
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", compression=zipfile.ZIP_STORED) as zf:
        for name, data in entries:
            zf.writestr(name, data)
    return buf.getvalue()


def _valid_manifest() -> dict:
    return {
        "format": 1,
        "name": "Sample Clock",
        "meta": {
            "description": "Sample clock overlay",
            "variables": [
                {"name": "label", "label": "Label", "kind": "text", "default": "TIME"},
                {"name": "size", "label": "Size", "kind": "slider", "default": 48, "min": 24, "max": 96, "step": 2},
                {"name": "preset", "label": "Preset", "kind": "choice", "default": "glass", "options": ["glass", "minimal"]},
            ],
            "files": [
                {"name": "index.html"},
                {"name": "overlay.css"},
                {"name": "overlay.js"},
            ],
            "permissions": ["alerts.read"],
            "template": {
                "id": "streamerz.web.test",
                "version": "1.0.0",
                "author": "Tester",
                "pages": [{"file": "index.html", "title": "Sample Clock", "width": 460, "height": 180}],
            },
        },
    }


def _valid_format1_zip(manifest: dict | None = None, actions: dict | None = None, extra: list[tuple[str, bytes]] | None = None) -> bytes:
    tpl = manifest if manifest is not None else _valid_manifest()
    act = actions if actions is not None else {"data": {"actions": [], "commands": [], "timers": []}}
    items: list[tuple[str, bytes]] = [
        ("template.json", json.dumps(tpl).encode("utf-8")),
        ("actions.json", json.dumps(act).encode("utf-8")),
        ("files/index.html", b"<!doctype html><html><body><main id='root'></main></body></html>"),
        ("files/overlay.css", b"html,body{margin:0}"),
        ("files/overlay.js", b"'use strict';console.log('ok');"),
    ]
    if extra:
        items.extend(extra)
    return _make_zip(items)


class Format1ContractTests(unittest.TestCase):
    def test_valid_format1_zip_passes(self):
        errors = CONTRACTS.validate_format1_zip(_valid_format1_zip())
        self.assertEqual(errors, [])

    def test_rejects_bad_zip_bytes(self):
        errors = CONTRACTS.validate_format1_zip(b"not-a-zip")
        self.assertTrue(any("Invalid ZIP" in e for e in errors), errors)

    def test_rejects_missing_template_json(self):
        raw = _make_zip([("actions.json", b'{"data":{}}')])
        errors = CONTRACTS.validate_format1_zip(raw)
        self.assertTrue(any("Missing template.json" in e for e in errors), errors)

    def test_rejects_unsupported_format_version(self):
        tpl = _valid_manifest()
        tpl["format"] = 2
        errors = CONTRACTS.validate_format1_zip(_valid_format1_zip(manifest=tpl))
        self.assertTrue(any("format must be 1" in e for e in errors), errors)

    def test_rejects_path_traversal_and_unsafe_paths(self):
        for bad_path in ("files/../evil.js", "/etc/passwd", "files/sub\\evil.js"):
            raw = _valid_format1_zip(extra=[(bad_path, b"bad")])
            errors = CONTRACTS.validate_format1_zip(raw)
            self.assertTrue(errors, f"Expected error for path {bad_path!r}")

    def test_rejects_case_insensitive_duplicate_entries(self):
        raw = _valid_format1_zip(extra=[("files/Index.html", b"<html/>")])
        errors = CONTRACTS.validate_format1_zip(raw)
        self.assertTrue(any("Duplicate archive entry" in e for e in errors), errors)

    def test_rejects_invalid_setting_kind_and_bad_permission(self):
        tpl = _valid_manifest()
        tpl["meta"]["variables"].append({"name": "bad", "label": "Bad", "kind": "non_existent_widget", "default": "x"})
        tpl["meta"]["permissions"].append("root.shell")
        errors = CONTRACTS.validate_format1_zip(_valid_format1_zip(manifest=tpl))
        self.assertTrue(any("invalid kind" in e for e in errors), errors)
        self.assertTrue(any("Invalid permission" in e for e in errors), errors)

    def test_rejects_invalid_page_dimensions_and_missing_declared_file(self):
        tpl = _valid_manifest()
        tpl["meta"]["template"]["pages"][0]["width"] = 0
        tpl["meta"]["files"].append({"name": "missing.png"})
        errors = CONTRACTS.validate_format1_zip(_valid_format1_zip(manifest=tpl))
        self.assertTrue(any("width" in e for e in errors), errors)
        self.assertTrue(any("missing.png" in e for e in errors), errors)

    def test_rejects_broken_actions_json(self):
        raw = _valid_format1_zip(actions={"data": {"actions": "not-a-list"}})
        errors = CONTRACTS.validate_format1_zip(raw)
        self.assertTrue(any("data.actions" in e for e in errors), errors)


class ExtensionProtocolContractTests(unittest.TestCase):
    def test_rejects_missing_defs_and_wrong_protocol(self):
        bad_schema = {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$defs": {
                "protocol": {"type": "integer", "minimum": 0},
                "toDesktop": {"anyOf": []},
                "toExtension": {"anyOf": []},
                "hello": {
                    "type": "object",
                    "required": ["op"],
                    "properties": {"op": {"const": "hello"}, "protocol": {"const": 1}},
                },
            },
        }
        errors = CONTRACTS.validate_extension_protocol(bad_schema, desktop_protocol=2)
        self.assertTrue(any("desktopState" in e for e in errors), errors)
        self.assertTrue(any("helloRefused" in e for e in errors), errors)
        self.assertTrue(any("protocol.const must be 2" in e for e in errors), errors)

    def test_manifest_csp_validation(self):
        good_mv3 = {
            "manifest_version": 3,
            "content_security_policy": {"extension_pages": "script-src 'self'; object-src 'none'"},
        }
        self.assertEqual(CONTRACTS.validate_manifest_csp(good_mv3, "mv3.json"), [])

        bad_mv3 = {
            "manifest_version": 3,
            "content_security_policy": {"extension_pages": "script-src 'self' 'unsafe-eval'"},
        }
        errors = CONTRACTS.validate_manifest_csp(bad_mv3, "mv3.json")
        self.assertTrue(any("'unsafe-eval'" in e for e in errors), errors)

        bad_mv2 = {"manifest_version": 2, "content_security_policy": "default-src *"}
        errors = CONTRACTS.validate_manifest_csp(bad_mv2, "mv2.json")
        self.assertTrue(any("script-src 'self'" in e for e in errors), errors)


class VpsRelayContractTests(unittest.TestCase):
    def test_detects_missing_route_env_var_and_em_dash(self):
        with TemporaryDirectory() as tmp:
            relay = Path(tmp)
            (relay / "server.mjs").write_text(
                'export function readConfig(env) { need("KICK_CLIENT_ID"); need("MISSING_VAR"); }\n'
                'const HOOK = "/api/v1/kick/events";\n'
                '// forbidden dash \u2014 here\n',
                encoding="utf-8",
            )
            (relay / ".env.example").write_text("KICK_CLIENT_ID=\nHOST=127.0.0.1\nPORT=8787\nDATA_DIR=./data\n", encoding="utf-8")
            (relay / "Dockerfile").write_text("FROM node:22-alpine\nENV HOST=0.0.0.0 PORT=8787 DATA_DIR=/data\n", encoding="utf-8")
            (relay / "streamerz-kick-relay.service").write_text("[Service]\nExecStart=/usr/bin/node /opt/server.mjs\n", encoding="utf-8")

            errors = CONTRACTS.validate_vps_relay(relay)
            self.assertTrue(any("/healthz" in e for e in errors), errors)
            self.assertTrue(any("MISSING_VAR" in e for e in errors), errors)
            self.assertTrue(any("em/en dash" in e for e in errors), errors)
            self.assertTrue(any("EnvironmentFile=" in e for e in errors), errors)


class SiblingRepoLiveContractTests(unittest.TestCase):
    def test_missing_siblings_skip_gracefully_and_strict_mode_fails(self):
        with TemporaryDirectory() as tmp:
            missing = Path(tmp) / "does-not-exist"
            results = CONTRACTS.run_all_contracts(web_dir=missing, extension_dir=missing, obs_dir=missing, strict_missing=False)
            self.assertTrue(all(r.status == "SKIP" for r in results), results)

            strict_results = CONTRACTS.run_all_contracts(web_dir=missing, extension_dir=missing, obs_dir=missing, strict_missing=True)
            self.assertTrue(all(r.status == "FAIL" for r in strict_results), strict_results)

    def test_live_sibling_repos_pass_when_present(self):
        results = CONTRACTS.run_all_contracts()
        failures = [r for r in results if r.status == "FAIL"]
        self.assertEqual(
            failures,
            [],
            "\n".join(f"{r.name}: {r.errors}" for r in failures),
        )


class AddonsContractTests(unittest.TestCase):
    def test_a_key_or_protocol_streamerz_does_not_know_is_reported(self) -> None:
        with TemporaryDirectory() as folder:
            repo = Path(folder)
            (repo / "scripts").mkdir()
            (repo / "src").mkdir()
            (repo / "release-key.pub").write_text("another-key\n", encoding="utf-8")
            (repo / "scripts/component.py").write_text('PROTOCOL = {"min": 3, "max": 4}\n', encoding="utf-8")
            (repo / "src/streamerz.h").write_text("constexpr int VERSION = 3;\n", encoding="utf-8")
            errors = CONTRACTS.validate_addons({"obs-module": repo})
            self.assertEqual(len(errors), 3, errors)


class FaceContractTests(unittest.TestCase):
    def test_a_look_a_place_or_a_word_only_one_side_has_is_reported(self) -> None:
        with TemporaryDirectory() as folder:
            repo = Path(folder)
            (repo / "face/looks").mkdir(parents=True)
            (repo / "face/looks/monocle.json").write_text('{"id": "monocle", "group": "glasses"}', encoding="utf-8")
            (repo / "face/look.h").write_text('{"elbow", {10}}', encoding="utf-8")
            (repo / "face/tracking.h").write_text('names[] = {"mouth", "sneeze"};', encoding="utf-8")
            errors = " ".join(CONTRACTS.validate_face(repo))
            for word in ("monocle: None here", "elbow", "sneeze"):
                self.assertIn(word, errors)


if __name__ == "__main__":
    unittest.main()
