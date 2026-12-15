from pathlib import Path
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[2]
CARGO = ROOT / "Cargo.toml"
DEPENDABOT = ROOT / ".github" / "dependabot.yml"
ABOUT = ROOT / "about.toml"
DENY = ROOT / "deny.toml"


def workspace_image_requirement() -> str:
    for line in CARGO.read_text(encoding="utf-8").splitlines():
        name, separator, value = line.partition("=")
        if separator and name.strip() == "image":
            return value
    raise AssertionError("Cargo.toml declares an image requirement")


class DependencyPolicyTests(unittest.TestCase):
    def test_image_requirement_excludes_held_version(self):
        self.assertIn("<0.25.10", workspace_image_requirement())
        self.assertNotIn(
            'dependency-name: "image"',
            DEPENDABOT.read_text(encoding="utf-8"),
        )

    def test_about_and_deny_license_allow_lists_match(self):
        about = tomllib.loads(ABOUT.read_text(encoding="utf-8"))
        deny = tomllib.loads(DENY.read_text(encoding="utf-8"))
        self.assertEqual(set(about["accepted"]), set(deny["licenses"]["allow"]))


if __name__ == "__main__":
    unittest.main()
