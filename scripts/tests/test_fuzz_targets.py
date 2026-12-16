import os
import re
import shutil
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path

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
        seed_directories = {path.name for path in (FUZZ / "seeds").iterdir() if path.is_dir()}
        self.assertEqual(names, seed_directories)
        workflow = WORKFLOW.read_text(encoding="utf-8")
        invocations = re.findall(r"\bscripts/run-fuzz\.sh\s+(\S+)", workflow)
        for name in names:
            self.assertIn(name, invocations)
        self.assertEqual(set(invocations), names)

    def test_run_fuzz_rejects_path_like_target(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scripts = root / "scripts"
            scripts.mkdir()
            shutil.copy(ROOT / "scripts" / "run-fuzz.sh", scripts / "run-fuzz.sh")
            (root / "fuzz" / "seeds" / "stl").mkdir(parents=True)
            bin_dir = root / "bin"
            bin_dir.mkdir()
            cargo = bin_dir / "cargo"
            cargo.write_text(
                '#!/usr/bin/env bash\ntouch "$(dirname "$0")/../cargo-ran"\n',
                encoding="utf-8",
            )
            cargo.chmod(0o755)
            env = dict(os.environ)
            env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
            result = subprocess.run(
                ["bash", "scripts/run-fuzz.sh", "../seeds/stl", "60", "1024"],
                cwd=directory,
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            marker = root / "cargo-ran"
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertIn("invalid fuzz target name", result.stderr)
            self.assertFalse(marker.exists())

    def test_run_fuzz_rejects_non_numeric_limits(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scripts = root / "scripts"
            scripts.mkdir()
            shutil.copy(ROOT / "scripts" / "run-fuzz.sh", scripts / "run-fuzz.sh")
            (root / "fuzz" / "seeds" / "stl").mkdir(parents=True)
            bin_dir = root / "bin"
            bin_dir.mkdir()
            cargo = bin_dir / "cargo"
            cargo.write_text(
                '#!/usr/bin/env bash\ntouch "$(dirname "$0")/../cargo-ran"\n',
                encoding="utf-8",
            )
            cargo.chmod(0o755)
            env = dict(os.environ)
            env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
            cases = (
                (["60s", "1024"], "invalid fuzz seconds"),
                (["60", "abc"], "invalid fuzz max-len"),
            )
            for limits, message in cases:
                with self.subTest(message=message):
                    result = subprocess.run(
                        ["bash", "scripts/run-fuzz.sh", "stl", *limits],
                        cwd=directory,
                        env=env,
                        capture_output=True,
                        text=True,
                        check=False,
                    )
                    marker = root / "cargo-ran"
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertIn(message, result.stderr)
                    self.assertFalse(marker.exists())


if __name__ == "__main__":
    unittest.main()
