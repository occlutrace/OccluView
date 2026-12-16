import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORKSPACE = ROOT / "Cargo.toml"
CRATES = ROOT / "crates"


class CrateReadmeTests(unittest.TestCase):
    def setUp(self):
        manifest = tomllib.loads(WORKSPACE.read_text(encoding="utf-8"))
        self.ranks = manifest["workspace"]["metadata"]["layer-ranks"]

    def test_every_crate_directory_is_ranked(self):
        crate_directories = {path.name for path in CRATES.iterdir() if path.is_dir()}
        self.assertEqual(set(self.ranks), crate_directories)

    def test_each_crate_readme_exists_and_is_non_empty(self):
        for crate in sorted(self.ranks):
            with self.subTest(crate=crate):
                readme = CRATES / crate / "README.md"
                self.assertTrue(readme.is_file(), f"missing {readme}")
                self.assertTrue(readme.read_text(encoding="utf-8").strip())

    def test_each_crate_readme_mentions_rank_and_test_command(self):
        for crate, rank in sorted(self.ranks.items()):
            with self.subTest(crate=crate):
                text = (CRATES / crate / "README.md").read_text(encoding="utf-8")
                self.assertIn(f"Rank: {rank}", text.splitlines())
                self.assertIn(f"cargo test -p {crate} --locked", text)


if __name__ == "__main__":
    unittest.main()
