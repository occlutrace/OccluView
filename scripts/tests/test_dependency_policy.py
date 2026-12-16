from pathlib import Path
import sys
import tempfile
import tomllib
import unittest
import unittest.mock

ROOT = Path(__file__).resolve().parents[2]
CARGO = ROOT / "Cargo.toml"
DEPENDABOT = ROOT / ".github" / "dependabot.yml"
ABOUT = ROOT / "about.toml"
DENY = ROOT / "deny.toml"
NOTICES = ROOT / "docs" / "legal" / "THIRD-PARTY-NOTICES.md"


def image_lock_versions(lock_path: Path) -> list[str]:
    lock = tomllib.loads(lock_path.read_text(encoding="utf-8"))
    return [
        package["version"]
        for package in lock["package"]
        if package["name"] == "image"
    ]


def workspace_image_requirement() -> str:
    for line in CARGO.read_text(encoding="utf-8").splitlines():
        name, separator, value = line.partition("=")
        if separator and name.strip() == "image":
            return value
    raise AssertionError("Cargo.toml does not declare an image requirement")


class DependencyPolicyTests(unittest.TestCase):
    def test_image_requirement_excludes_held_version(self):
        self.assertIn("<0.25.10", workspace_image_requirement())
        self.assertNotIn(
            'dependency-name: "image"',
            DEPENDABOT.read_text(encoding="utf-8"),
        )

    def test_missing_image_requirement_is_reported(self):
        with tempfile.TemporaryDirectory() as directory:
            missing = Path(directory) / "Cargo.toml"
            missing.write_text("[workspace]\n", encoding="utf-8")
            with unittest.mock.patch.object(sys.modules[__name__], "CARGO", missing):
                with self.assertRaisesRegex(
                    AssertionError,
                    "Cargo.toml does not declare an image requirement",
                ):
                    workspace_image_requirement()

    def test_about_and_deny_license_allow_lists_match(self):
        about = tomllib.loads(ABOUT.read_text(encoding="utf-8"))
        deny = tomllib.loads(DENY.read_text(encoding="utf-8"))
        self.assertEqual(set(about["accepted"]), set(deny["licenses"]["allow"]))

    def test_about_pins_every_bundled_font_license_file(self):
        about = tomllib.loads(ABOUT.read_text(encoding="utf-8"))
        pinned = {
            entry["path"]
            for entry in about["epaint_default_fonts"]["clarify"]["files"]
        }
        self.assertEqual(
            pinned,
            {
                "fonts/Hack-Regular.txt",
                "fonts/emoji-icon-font-mit-license.txt",
                "fonts/OFL.txt",
                "fonts/UFL.txt",
            },
        )

    def test_committed_notices_include_bundled_font_licenses(self):
        notices = NOTICES.read_text(encoding="utf-8")
        for text in (
            "SIL OPEN FONT LICENSE",
            "UBUNTU FONT LICENCE",
            "Copyright (c) 2014 John Slegers",
        ):
            self.assertIn(text, notices)
        self.assertNotIn("\n- occluview", notices)

    def test_fuzz_lock_image_satisfies_workspace_requirement(self):
        workspace_versions = image_lock_versions(ROOT / "Cargo.lock")
        self.assertEqual(workspace_versions, ["0.25.9"])
        self.assertEqual(
            image_lock_versions(ROOT / "fuzz" / "Cargo.lock"),
            workspace_versions,
        )

    def test_deny_skipped_versions_exist_in_lock(self):
        deny = tomllib.loads(DENY.read_text(encoding="utf-8"))
        skipped = {
            (entry["name"], entry["version"].lstrip("="))
            for entry in deny["bans"]["skip"]
        }
        lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
        packages = {(package["name"], package["version"]) for package in lock["package"]}
        self.assertEqual(skipped - packages, set())


if __name__ == "__main__":
    unittest.main()
