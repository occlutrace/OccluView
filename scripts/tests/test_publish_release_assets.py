from pathlib import Path
import unittest

from script_under_test import load

publish_release = load("publish-release.py", "publish_release")


class AssetPathTests(unittest.TestCase):
    def test_parent_directory_asset_name_is_rejected(self):
        with self.assertRaises(SystemExit):
            publish_release.asset_path(Path("assets"), "../latest.json")

    def test_empty_and_dot_asset_names_are_rejected(self):
        for name in ("", ".", ".."):
            with self.subTest(name=name):
                with self.assertRaises(SystemExit):
                    publish_release.asset_path(Path("assets"), name)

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
