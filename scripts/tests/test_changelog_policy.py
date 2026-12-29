from __future__ import annotations

import contextlib
import io
import os
import subprocess
import unittest
from unittest import mock

from script_under_test import load

changelog = load("check-changelog.py", "changelog")


class ChangelogPolicyTests(unittest.TestCase):
    def test_feat_change_requires_changelog(self) -> None:
        records = [("a" * 40, "feat(app): add a panel", ["crates/occluview-app/src/lib.rs"])]
        self.assertEqual(len(changelog.violations(records)), 1)

    def test_changelog_in_another_commit_satisfies_policy(self) -> None:
        records = [
            ("a" * 40, "feat(app): add a panel", ["crates/occluview-app/src/lib.rs"]),
            ("b" * 40, "docs: update changelog", ["CHANGELOG.md"]),
        ]
        self.assertEqual(changelog.violations(records), [])

    def test_fix_outside_crates_does_not_require_changelog(self) -> None:
        records = [("a" * 40, "fix(ci): repair cache", [".github/workflows/pr.yml"])]
        self.assertEqual(changelog.violations(records), [])

    def test_refactor_does_not_require_changelog(self) -> None:
        records = [("a" * 40, "refactor: tidy", ["crates/occluview-core/src/lib.rs"])]
        self.assertEqual(changelog.violations(records), [])

    def test_reverted_changelog_entry_reports_a_violation(self) -> None:
        base = "a" * 40
        head = "b" * 40
        revert = "c" * 40
        responses = [
            subprocess.CompletedProcess(
                [],
                0,
                f"{head}\x1ffeat(app): add a panel\x1e"
                f"{revert}\x1frevert(app): drop the changelog entry\x1e",
                "",
            ),
            subprocess.CompletedProcess([], 0, "crates/occluview-app/src/lib.rs\n", ""),
            subprocess.CompletedProcess([], 0, "CHANGELOG.md\n", ""),
            subprocess.CompletedProcess(
                [],
                0,
                "--- a/CHANGELOG.md\n+++ b/CHANGELOG.md\n@@ -10 +9,0 @@\n-- Reverted entry.\n",
                "",
            ),
        ]
        stderr = io.StringIO()
        with (
            mock.patch.dict(
                os.environ,
                {"COMMIT_BASE_SHA": base, "COMMIT_HEAD_SHA": head},
                clear=True,
            ),
            mock.patch.object(changelog.subprocess, "run", side_effect=responses),
            contextlib.redirect_stderr(stderr),
        ):
            status = changelog.main()
        self.assertEqual(status, 1)
        self.assertIn("require CHANGELOG.md", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
