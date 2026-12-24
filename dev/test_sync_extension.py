"""dev/sync-extension.py copies and checks the bundled extensions against the sibling build."""
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("sync_extension", Path(__file__).with_name("sync-extension.py"))
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


def write(path: Path, text: str):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def fake_dist(root: Path) -> Path:
    dist = root / "dist"
    manifest = json.dumps({"version": "9.9.9"})
    write(dist / "chromium-tiktok" / "manifest.json", manifest)
    write(dist / "chromium-tiktok" / "tiktok" / "background.js", "// worker")
    write(dist / "chromium-tiktok" / "popup" / "popup.html", "<!doctype html>")
    write(dist / "firefox-tiktok" / "manifest.json", manifest)
    write(dist / "firefox-tiktok" / "tiktok" / "background.html", "<!doctype html>")
    write(dist / "chromium-moderation" / "manifest.json", json.dumps({"version": "1.0.0"}))
    write(dist / "chromium-moderation" / "moderation" / "page.js", "// page")
    return dist


class SyncExtension(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.dist = fake_dist(root)
        self.tiktok, self.moderation = root / "assets" / "tiktok-extension", root / "assets" / "moderation-extension"
        for name, value in (("TIKTOK_DST", self.tiktok), ("MOD_DST", self.moderation)):
            patcher = patch.object(sync, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_sync_copies_the_build_and_the_firefox_files_then_verifies(self):
        self.assertEqual(sync.sync_assets(self.dist), [])
        self.assertTrue((self.tiktok / "manifest.firefox.json").is_file())
        self.assertTrue((self.tiktok / "tiktok" / "background.html").is_file())
        self.assertTrue((self.moderation / "moderation" / "page.js").is_file())
        self.assertEqual(sync.verify_assets(self.dist), [])

    def test_a_changed_missing_or_extra_bundled_file_is_reported(self):
        sync.sync_assets(self.dist)
        (self.tiktok / "tiktok" / "background.js").write_text("// edited", encoding="utf-8")
        (self.moderation / "moderation" / "page.js").unlink()
        write(self.tiktok / "old.js", "// stale")
        errors = "\n".join(sync.verify_assets(self.dist))
        self.assertIn("tiktok-extension/tiktok/background.js differs", errors)
        self.assertIn("moderation-extension/moderation/page.js is missing", errors)
        self.assertIn("tiktok-extension/old.js is not part of the extension build", errors)

    def test_sync_replaces_stale_files(self):
        write(self.tiktok / "bridge.js", "// from an older build")
        sync.sync_assets(self.dist)
        self.assertFalse((self.tiktok / "bridge.js").exists())

    def test_a_missing_sibling_repository_skips_unless_strict(self):
        missing = Path(self.tmp.name) / "nowhere"
        self.assertEqual(sync.main(["--extension-dir", str(missing)]), 0)
        self.assertEqual(sync.main(["--extension-dir", str(missing), "--strict-missing"]), 1)


if __name__ == "__main__":
    unittest.main()
