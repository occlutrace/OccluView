from __future__ import annotations

import unittest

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


if __name__ == "__main__":
    unittest.main()
