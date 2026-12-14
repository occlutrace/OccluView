import importlib.util
from pathlib import Path
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "publish-release.py"
spec = importlib.util.spec_from_file_location("publish_release", SCRIPT)
publish_release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(publish_release)


class AssetPathTests(unittest.TestCase):
    def test_parent_directory_asset_name_is_rejected(self):
        with self.assertRaises(SystemExit):
            publish_release.asset_path(Path("assets"), "../latest.json")

    def test_absolute_asset_name_is_rejected(self):
        with self.assertRaises(SystemExit):
            publish_release.asset_path(Path("assets"), "/etc/passwd")

    def test_backslash_asset_name_is_rejected(self):
        with self.assertRaises(SystemExit):
            publish_release.asset_path(Path("assets"), "..\\latest.json")

    def test_release_asset_name_is_accepted(self):
        self.assertEqual(
            publish_release.asset_path(Path("assets"), "latest.json"),
            Path("assets/latest.json"),
        )


if __name__ == "__main__":
    unittest.main()
