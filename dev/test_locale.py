import importlib.util
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location("streamerz_locale", Path(__file__).with_name("locale.py"))
LOCALE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(LOCALE)


class LocaleChecks(unittest.TestCase):
    def test_duplicate_json_key_fails(self):
        with TemporaryDirectory() as folder, patch.object(LOCALE, "DIR", Path(folder)):
            (LOCALE.DIR / "en_US.json").write_text('{"field.name":"Name","field.name":"Duplicate"}')
            with self.assertRaisesRegex(ValueError, "duplicate key: field.name"):
                LOCALE.load("en_US")

    def test_missing_literal_calls_and_multiline_schema_labels(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "src").mkdir()
            (root / "src" / "form.rs").write_text(
                'let title = tr("rewards.platform");\n'
                'let detail = trf(\n    "rewards.detail", &[]);\n'
                '("group",\n    "rewards.group",\n    W::Text)\n'
                '("enabled", "rewards.bare_widget", Bool)\n'
            )
            with patch.object(LOCALE, "DIR", root / "assets" / "locales"):
                self.assertEqual(
                    list(LOCALE.missing_source_keys({"rewards.platform": "Platform"})),
                    [
                        "src/form.rs:2: rewards.detail missing from en_US",
                        "src/form.rs:4: rewards.group missing from en_US",
                        "src/form.rs:7: rewards.bare_widget missing from en_US",
                    ],
                )
