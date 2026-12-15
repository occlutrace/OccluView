from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
TEMPLATE = ROOT / ".github" / "pull_request_template.md"


def shell_test_loop() -> str:
    line = TEMPLATE.read_text(encoding="utf-8").splitlines()[15]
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
            )
        self.assertNotEqual(result.returncode, 0)


if __name__ == "__main__":
    unittest.main()
