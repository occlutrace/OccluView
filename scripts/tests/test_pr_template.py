import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TEMPLATE = ROOT / ".github" / "pull_request_template.md"
EXPECTED_BACKTICKS = 2


def shell_test_loop() -> str:
    prefix = "- [ ] `for test in scripts/tests/test-*.sh;"
    matches = [
        line
        for line in TEMPLATE.read_text(encoding="utf-8").splitlines()
        if line.startswith(prefix)
    ]
    if len(matches) != 1:
        raise AssertionError(f"expected one shell test loop line, found {len(matches)}")
    line = matches[0]
    if line.count("`") != EXPECTED_BACKTICKS:
        raise AssertionError("shell test loop line must contain exactly two backticks")
    return line.split("`")[1]


class PullRequestTemplateTests(unittest.TestCase):
    def test_shell_test_loop_exits_nonzero_when_a_test_fails(self):
        loop = shell_test_loop()
        with tempfile.TemporaryDirectory() as directory:
            tests = Path(directory) / "scripts" / "tests"
            tests.mkdir(parents=True)
            (tests / "test-a.sh").write_text("exit 1\n", encoding="utf-8")
            (tests / "test-b.sh").write_text("exit 0\n", encoding="utf-8")
            result = subprocess.run(
                ["bash", "-c", loop],
                cwd=directory,
                capture_output=True,
                text=True,
                check=False,
            )
        self.assertNotEqual(result.returncode, 0)

    def test_shell_test_loop_treats_exit_77_as_skipped(self):
        loop = shell_test_loop()
        with tempfile.TemporaryDirectory() as directory:
            tests = Path(directory) / "scripts" / "tests"
            tests.mkdir(parents=True)
            (tests / "test-a.sh").write_text("exit 77\n", encoding="utf-8")
            result = subprocess.run(
                ["bash", "-c", loop],
                cwd=directory,
                capture_output=True,
                text=True,
                check=False,
            )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("skipped: scripts/tests/test-a.sh", result.stdout)


if __name__ == "__main__":
    unittest.main()
