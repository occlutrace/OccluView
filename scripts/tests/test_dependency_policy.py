from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
CARGO = ROOT / "Cargo.toml"
DEPENDABOT = ROOT / ".github" / "dependabot.yml"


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


if __name__ == "__main__":
    unittest.main()
