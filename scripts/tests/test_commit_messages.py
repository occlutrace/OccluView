import importlib.util
import os
import subprocess
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "check-commit-messages.py"

spec = importlib.util.spec_from_file_location("check_commit_messages", SCRIPT)
module = importlib.util.module_from_spec(spec)
assert spec.loader is not None
spec.loader.exec_module(module)


class CommitMessageTests(unittest.TestCase):
    def test_conventional_subject_passes(self):
        message = "feat(align): add horn quaternion solver\n\nExplain the rotation basis.\n"
        self.assertEqual(module.violations(message), [])

    def test_nonconventional_subject_is_reported(self):
        problems = module.violations("Update readme\n")
        self.assertEqual(len(problems), 1)
        self.assertIn("Conventional Commits", problems[0])

    def test_unknown_type_is_reported(self):
        problems = module.violations("wip(app): save state\n")
        self.assertEqual(len(problems), 1)
        self.assertIn("unknown commit type", problems[0])

    def test_process_narration_is_reported(self):
        for message in (
            "fix(app): close crash\n\nComplete round 6 audit.\n",
            "chore(ci): test batch p8.23\n",
            "chore(ci): clean p8.\n",
            "refactor: close audit findings\n",
        ):
            problems = module.violations(message)
            self.assertEqual(len(problems), 1)
            self.assertIn("forbidden process word", problems[0])

    def test_pull_request_range_comes_from_environment(self):
        base = "a" * 40
        head = "b" * 40
        with mock.patch.dict(
            os.environ,
            {"COMMIT_BASE_SHA": base, "COMMIT_HEAD_SHA": head},
            clear=True,
        ):
            self.assertEqual(module.revisions_from_environment(), [f"{base}..{head}"])

    def test_default_revisions_check_the_latest_commit(self):
        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertEqual(module.revisions_from_environment(), ["-1", "HEAD"])

    def test_partial_range_environment_is_rejected(self):
        with (
            mock.patch.dict(os.environ, {"COMMIT_BASE_SHA": "a" * 40}, clear=True),
            self.assertRaises(SystemExit),
        ):
            module.revisions_from_environment()

    def test_commit_messages_uses_the_selected_revision_range(self):
        completed = subprocess.CompletedProcess([], 0, "feat(app): change\0", "")
        with mock.patch.object(module.subprocess, "run", return_value=completed) as run:
            messages = module.commit_messages(["base..head"])
        self.assertEqual(messages, ["feat(app): change"])
        self.assertEqual(
            run.call_args.args[0],
            ["git", "log", "-z", "--format=%B", "base..head"],
        )


if __name__ == "__main__":
    unittest.main()
