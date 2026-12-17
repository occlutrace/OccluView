from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from script_under_test import load

limits = load("check-module-limits.py", "check_module_limits")


class ModuleLimitsTests(unittest.TestCase):
    def test_counts_external_root_modules_only(self) -> None:
        source = (
            "mod alpha;\n"
            "pub mod beta;\n"
            "pub(crate) mod gamma;\n"
            "pub mod inline {\n"
            "    mod hidden;\n"
            "}\n"
            "// mod commented;\n"
            "const OPEN: char = '{';\n"
            "mod after_char;\n"
            'const TEXT: &str = "mod quoted;";\n'
        )
        self.assertEqual(limits.root_modules(source), ["alpha", "beta", "gamma", "after_char"])

    def test_excludes_test_only_modules(self) -> None:
        source = (
            "mod normal;\n"
            "#[cfg(test)]\n"
            "mod tests;\n"
            '#[cfg(any(test, feature = "test-support"))]\n'
            "pub mod test_support;\n"
            "#[cfg(any(windows, test))]\n"
            "mod windows_only;\n"
        )
        self.assertEqual(limits.root_modules(source), ["normal", "windows_only"])

    def test_limit_violation_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            lib = root / "crates" / "demo" / "src" / "lib.rs"
            lib.parent.mkdir(parents=True)
            lib.write_text(
                "".join(f"mod module_{index};\n" for index in range(13)),
                encoding="utf-8",
            )
            problems = limits.check(root)
        self.assertEqual(len(problems), 1)
        self.assertIn("demo: 13 root modules", problems[0])

    def test_limit_accepts_twelve_modules(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            lib = root / "crates" / "demo" / "src" / "lib.rs"
            lib.parent.mkdir(parents=True)
            lib.write_text(
                "".join(f"mod module_{index};\n" for index in range(12)),
                encoding="utf-8",
            )
            self.assertEqual(limits.check(root), [])

    def test_main_returns_zero_for_sound_tree(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            lib = root / "crates" / "demo" / "src" / "lib.rs"
            lib.parent.mkdir(parents=True)
            lib.write_text("mod only;\n", encoding="utf-8")
            status = limits.main_with_root(root)
        self.assertEqual(status, 0)

    def test_main_reports_violation_on_stderr(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            lib = root / "crates" / "demo" / "src" / "lib.rs"
            lib.parent.mkdir(parents=True)
            lib.write_text(
                "".join(f"mod module_{index};\n" for index in range(13)),
                encoding="utf-8",
            )
            with contextlib.redirect_stderr(io.StringIO()) as stderr:
                status = limits.main_with_root(root)
        self.assertEqual(status, 1)
        self.assertIn("13 root modules", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
