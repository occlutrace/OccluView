from pathlib import Path
import re
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[2]
FUZZ = ROOT / "fuzz"
WORKFLOW = ROOT / ".github" / "workflows" / "manual-verification.yml"


class FuzzTargetTests(unittest.TestCase):
    def test_fuzz_targets_have_parsers_seeds_and_ci_entries(self):
        manifest = tomllib.loads((FUZZ / "Cargo.toml").read_text(encoding="utf-8"))
        targets = manifest["bin"]
        names = {target["name"] for target in targets}
        for target in targets:
            path = FUZZ / target["path"]
            self.assertTrue(path.is_file(), path)
            seeds = FUZZ / "seeds" / target["name"]
            self.assertTrue(seeds.is_dir(), seeds)
            self.assertTrue(any(seeds.iterdir()), seeds)
        seed_directories = {
            path.name for path in (FUZZ / "seeds").iterdir() if path.is_dir()
        }
        self.assertEqual(names, seed_directories)
        workflow = WORKFLOW.read_text(encoding="utf-8")
        invocations = re.findall(r"\bscripts/run-fuzz\.sh\s+(\S+)", workflow)
        for name in names:
            self.assertIn(name, invocations)


if __name__ == "__main__":
    unittest.main()
