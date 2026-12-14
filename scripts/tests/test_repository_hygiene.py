import os
from pathlib import Path
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[2]


class RepositoryHygieneTests(unittest.TestCase):
    def test_python_bytecode_is_ignored(self):
        env = {
            **os.environ,
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_SYSTEM": os.devnull,
        }
        for relative in ("scripts/__pycache__/probe.pyc", "scripts/probe.pyc"):
            with self.subTest(path=relative):
                completed = subprocess.run(
                    ["git", "check-ignore", "--quiet", relative],
                    cwd=ROOT,
                    env=env,
                    check=False,
                )
                self.assertEqual(completed.returncode, 0, relative)


if __name__ == "__main__":
    unittest.main()
