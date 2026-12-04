"""Publishing failures must remain retryable. Never contacts a store."""
import importlib.util
from pathlib import Path
import unittest
import sys
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("extension_publish", Path(__file__).with_name("publish-extensions.py"))
publisher = importlib.util.module_from_spec(spec)
with patch("sys.path", list(sys.path)):
    spec.loader.exec_module(publisher)


class PublishCache(unittest.TestCase):
    def test_only_successful_publishing_updates_the_cache(self):
        for results in [(True, True, True), (False, True, True), (True, False, True), (True, True, False)]:
            with self.subTest(results=results), patch("sys.argv", ["publish-extensions.py"]), \
                    patch.object(publisher, "compute_hash", return_value=("new", {"bridge.js": "digest"})), \
                    patch.object(publisher, "load_cache", return_value={}), \
                    patch.object(publisher, "save_cache") as save, \
                    patch("subprocess.run"), \
                    patch.object(publisher, "publish_chrome", return_value=results[0]), \
                    patch.object(publisher, "publish_edge", return_value=results[1]), \
                    patch.object(publisher, "publish_firefox", return_value=results[2]), \
                    patch.object(publisher, "release_firefox", return_value=True):
                self.assertEqual(publisher.main(), 0 if all(results) else 1)
                self.assertEqual(save.call_count, int(all(results)))

    def test_unchanged_successful_content_does_not_package_or_publish(self):
        with patch("sys.argv", ["publish-extensions.py"]), \
                patch.object(publisher, "compute_hash", return_value=("same", {})), \
                patch.object(publisher, "load_cache", return_value={"combined_hash": "same", "version": publisher.firefox_version()[1]}), \
                patch("subprocess.run") as package, patch.object(publisher, "publish_chrome") as publish, \
                patch.object(publisher, "release_firefox", return_value=True) as release:
            self.assertEqual(publisher.main(), 0)
            package.assert_not_called()
            publish.assert_not_called()
            # A signed Firefox file missing from its release is still attached.
            release.assert_called_once()


    def test_changed_bytes_require_a_new_version_even_with_force(self):
        cache = {"combined_hash": "old", "version": publisher.firefox_version()[1]}
        with patch("sys.argv", ["publish-extensions.py", "--force"]), \
                patch.object(publisher, "compute_hash", return_value=("new", {})), \
                patch.object(publisher, "load_cache", return_value=cache), \
                patch.object(publisher, "save_cache") as save, \
                patch("subprocess.run") as package, \
                patch.object(publisher, "publish_chrome") as publish:
            self.assertEqual(publisher.main(), 1)
            save.assert_not_called()
            package.assert_not_called()
            publish.assert_not_called()

    def test_unchanged_legacy_cache_records_its_version_after_release(self):
        cache = {"combined_hash": "same"}
        version = publisher.firefox_version()[1]
        with patch("sys.argv", ["publish-extensions.py"]), \
                patch.object(publisher, "compute_hash", return_value=("same", {})), \
                patch.object(publisher, "load_cache", return_value=cache), \
                patch.object(publisher, "save_cache") as save, \
                patch.object(publisher, "release_firefox", return_value=True):
            self.assertEqual(publisher.main(), 0)
            save.assert_called_once_with({"combined_hash": "same", "version": version})

    def test_edge_initial_submission_is_not_success(self):
        import tempfile
        from urllib.error import HTTPError

        with tempfile.TemporaryDirectory() as folder:
            bundle = Path(folder) / "extension.zip"
            bundle.write_bytes(b"fixture")
            error = HTTPError("https://example.invalid/extension", 404, "Not Found", {}, None)
            with patch.dict("os.environ", {
                    "EDGE_CLIENT_ID": "client", "EDGE_API_KEY": "key", "EDGE_PRODUCT_ID": "product"}), \
                    patch("urllib.request.urlopen", side_effect=error) as request:
                self.assertFalse(publisher.publish_edge(bundle))
                request.assert_called_once()


class FirefoxRelease(unittest.TestCase):
    def xpi(self, version="1.4.0", signed=True, addon="tiktok-bridge@streamerz.app"):
        import io, json, zipfile
        out = io.BytesIO()
        with zipfile.ZipFile(out, "w") as z:
            z.writestr("manifest.json", json.dumps({"version": version, "browser_specific_settings": {"gecko": {"id": addon}}}))
            if signed:
                z.writestr("META-INF/mozilla.rsa", b"sig")
        return out.getvalue()

    def test_only_the_signed_file_of_this_version_is_released(self):
        ok = publisher.signed_xpi_ok
        self.assertTrue(ok(self.xpi(), "tiktok-bridge@streamerz.app", "1.4.0"))
        self.assertFalse(ok(self.xpi(signed=False), "tiktok-bridge@streamerz.app", "1.4.0"))
        self.assertFalse(ok(self.xpi(version="1.3.0"), "tiktok-bridge@streamerz.app", "1.4.0"))
        self.assertFalse(ok(self.xpi(addon="other@x"), "tiktok-bridge@streamerz.app", "1.4.0"))
        self.assertFalse(ok(b"<html>not found</html>", "tiktok-bridge@streamerz.app", "1.4.0"))

    def test_the_release_never_becomes_the_apps_latest(self):
        calls = []
        def gh(*args, check=True):
            calls.append(args)
            from types import SimpleNamespace
            return SimpleNamespace(returncode=1 if args[:2] == ("release", "view") else 0, stdout="{}")
        with patch.dict("os.environ", {"AMO_JWT_ISSUER": "i", "AMO_JWT_SECRET": "s", "GH_TOKEN": "t"}), \
                patch.object(publisher, "gh", side_effect=gh), \
                patch.object(publisher, "signed_xpi", return_value=self.xpi(version=publisher.firefox_version()[1])), \
                patch.object(publisher, "DIST_DIR", Path(__import__("tempfile").mkdtemp())):
            self.assertTrue(publisher.release_firefox())
        create = next(c for c in calls if c[:2] == ("release", "create"))
        self.assertEqual(create[2], "tiktok-extension-v" + publisher.firefox_version()[1])
        self.assertIn("--prerelease", create)
        self.assertIn("--latest=false", create)


class ChromeErrorReportingAndVersionSync(unittest.TestCase):
    def test_chrome_http_error_reports_step_and_redacts_secrets(self):
        import io
        import urllib.error
        from contextlib import redirect_stdout

        secret = "super-secret-value"
        err = urllib.error.HTTPError(
            "https://oauth2.googleapis.com/token",
            400,
            "Bad Request",
            {},
            io.BytesIO(f'{{"error":"invalid_grant","detail":"bad {secret}"}}'.encode("utf-8")),
        )
        buf = io.StringIO()
        env = {
            "CHROME_CLIENT_ID": "cid",
            "CHROME_CLIENT_SECRET": secret,
            "CHROME_REFRESH_TOKEN": "refresh-tok",
            "CHROME_EXTENSION_ID": "ext-id",
        }
        with patch.dict("os.environ", env, clear=False), \
                patch("urllib.request.urlopen", side_effect=err), \
                redirect_stdout(buf):
            self.assertFalse(publisher.publish_chrome(Path("/tmp/unused.zip")))
        out = buf.getvalue()
        self.assertIn("OAuth token refresh: HTTP 400 Bad Request", out)
        self.assertIn("invalid_grant", out)
        self.assertIn("CHROME_REFRESH_TOKEN is expired or revoked", out)
        self.assertNotIn(secret, out)

    def test_extension_manifests_and_rust_constant_match(self):
        import json
        import re

        root = Path(__file__).resolve().parent.parent
        chrome = json.loads((root / "assets/tiktok-extension/manifest.json").read_text(encoding="utf-8"))["version"]
        firefox = json.loads((root / "assets/tiktok-extension/manifest.firefox.json").read_text(encoding="utf-8"))["version"]
        rust_src = (root / "src/tiktok_bridge.rs").read_text(encoding="utf-8")
        match = re.search(r'pub const EXTENSION_VERSION: &str = "([^"]+)";', rust_src)
        self.assertIsNotNone(match)
        self.assertEqual(chrome, firefox)
        self.assertEqual(chrome, match.group(1))
