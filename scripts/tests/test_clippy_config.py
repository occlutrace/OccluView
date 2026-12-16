import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CLIPPY = ROOT / "clippy.toml"


class ClippyConfigTests(unittest.TestCase):
    def test_clippy_allows_expect_unwrap_and_panic_in_tests(self):
        with CLIPPY.open("rb") as handle:
            config = tomllib.load(handle)
        for key in (
            "allow-expect-in-tests",
            "allow-unwrap-in-tests",
            "allow-panic-in-tests",
        ):
            with self.subTest(key=key):
                self.assertIs(config[key], True)


if __name__ == "__main__":
    unittest.main()
