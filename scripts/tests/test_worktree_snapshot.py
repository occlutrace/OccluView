import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / "worktree-snapshot.py"


def base_environment():
    return {
        name: value
        for name, value in os.environ.items()
        if not name.startswith("GIT_")
    }


def git(cwd, *arguments):
    subprocess.run(
        ["git", *arguments],
        cwd=cwd,
        env={
            **base_environment(),
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_SYSTEM": os.devnull,
        },
        check=True,
        capture_output=True,
    )


class WorktreeSnapshotTests(unittest.TestCase):
    def run_snapshot(self, cwd, git_dir=None):
        environment = base_environment()
        environment["GIT_CONFIG_GLOBAL"] = os.devnull
        environment["GIT_CONFIG_SYSTEM"] = os.devnull
        if git_dir is not None:
            environment["GIT_DIR"] = str(git_dir)
        completed = subprocess.run(
            [sys.executable, str(SCRIPT)],
            cwd=cwd,
            env=environment,
            capture_output=True,
            text=True,
            check=False,
        )
        return completed

    def create_repository(self, tracked=None):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        git(root, "init", "--quiet")
        if tracked:
            for name, content in tracked.items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(content, encoding="utf-8")
            git(root, "add", "--", *tracked)
        git(
            root,
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "--allow-empty",
            "--quiet",
            "-m",
            "initial",
        )
        return root

    def snapshot(self, root):
        completed = self.run_snapshot(root)
        self.assertEqual(completed.returncode, 0, completed.stderr)
        return completed.stdout

    def test_git_failure_is_reported(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        completed = self.run_snapshot(root, git_dir=root / "missing")
        self.assertEqual(completed.returncode, 1)
        self.assertIn(
            "source snapshot is unavailable or changed; no receipt was written",
            completed.stderr,
        )
        self.assertNotIn("Traceback", completed.stderr)

    def test_untracked_file_content_changes_the_digest(self):
        root = self.create_repository()
        initial = self.snapshot(root)
        self.assertTrue(initial.startswith("clean "))
        note = root / "note.txt"
        note.write_text("a", encoding="utf-8")
        first = self.snapshot(root)
        self.assertTrue(first.startswith("dirty "))
        note.write_text("b", encoding="utf-8")
        second = self.snapshot(root)
        self.assertNotEqual(second.split()[1], first.split()[1])
        note.unlink()
        self.assertEqual(self.snapshot(root), initial)

    def test_ignored_file_does_not_change_the_digest(self):
        root = self.create_repository({".gitignore": "ignored.txt\n"})
        initial = self.snapshot(root)
        self.assertTrue(initial.startswith("clean "))
        (root / "ignored.txt").write_text("x", encoding="utf-8")
        self.assertEqual(self.snapshot(root), initial)

    def test_user_global_excludes_do_not_change_the_snapshot(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        home = Path(directory.name)
        (home / ".gitconfig").write_text(
            f"[core]\n\texcludesFile = {home / 'ignore'}\n",
            encoding="utf-8",
        )
        (home / "ignore").write_text("note.txt\n", encoding="utf-8")
        with mock.patch.dict(
            os.environ, {"HOME": str(home), "XDG_CONFIG_HOME": str(home)}
        ):
            root = self.create_repository()
            initial = self.snapshot(root)
            self.assertTrue(initial.startswith("clean "))
            (root / "note.txt").write_text("a", encoding="utf-8")
            modified = self.snapshot(root)
            self.assertTrue(modified.startswith("dirty "))
            self.assertNotEqual(modified.split()[1], initial.split()[1])

    def test_snapshot_from_subdirectory_matches_repository_root(self):
        root = self.create_repository({"sub/tracked.txt": "a"})
        (root / "note.txt").write_text("note", encoding="utf-8")
        self.assertEqual(self.snapshot(root / "sub"), self.snapshot(root))

    def test_tracked_and_staged_changes_change_the_digest(self):
        root = self.create_repository({"tracked.txt": "a"})
        initial = self.snapshot(root)
        self.assertTrue(initial.startswith("clean "))
        tracked = root / "tracked.txt"
        tracked.write_text("b", encoding="utf-8")
        modified = self.snapshot(root)
        self.assertTrue(modified.startswith("dirty "))
        self.assertNotEqual(modified.split()[1], initial.split()[1])
        git(root, "restore", "--source=HEAD", "--staged", "--worktree", "tracked.txt")
        self.assertEqual(self.snapshot(root), initial)
        tracked.write_text("b", encoding="utf-8")
        git(root, "add", "--", "tracked.txt")
        staged = self.snapshot(root)
        self.assertTrue(staged.startswith("dirty "))
        self.assertNotEqual(staged.split()[1], initial.split()[1])

    def test_tracked_textconv_driver_cannot_hide_content_changes(self):
        root = self.create_repository({
            "tracked.txt": "a",
            ".gitattributes": "tracked.txt diff=constant\n",
        })
        git(root, "config", "diff.constant.textconv", "printf constant")
        initial = self.snapshot(root)
        self.assertTrue(initial.startswith("clean "))
        (root / "tracked.txt").write_text("b", encoding="utf-8")
        modified = self.snapshot(root)
        self.assertTrue(modified.startswith("dirty "))
        self.assertNotEqual(modified.split()[1], initial.split()[1])

    def test_external_diff_command_is_not_run(self):
        root = self.create_repository({"tracked.txt": "a"})
        marker = root / "external-diff-ran"
        git(root, "config", "diff.external", f"sh -c 'touch {shlex.quote(str(marker))}'")
        (root / "tracked.txt").write_text("b", encoding="utf-8")
        self.snapshot(root)
        self.assertFalse(marker.exists())

    @unittest.skipUnless(os.name == "posix", "symlink text requires POSIX")
    def test_symlink_text_changes_the_digest(self):
        root = self.create_repository()
        link = root / "link"
        link.symlink_to("first")
        first = self.snapshot(root)
        self.assertTrue(first.startswith("dirty "))
        link.unlink()
        link.symlink_to("second")
        second = self.snapshot(root)
        self.assertNotEqual(second.split()[1], first.split()[1])


if __name__ == "__main__":
    unittest.main()
