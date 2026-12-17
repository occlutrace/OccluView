from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from script_under_test import load

literals = load("check-ui-literals.py", "ui_literals")


class UiLiteralTests(unittest.TestCase):
    def test_allowed_and_const_literals_pass(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "panel.rs"
            source.write_text(
                "//! Panel.\n/// Panel width in points.\nconst WIDTH: f32 = 320.0;\n"
                "fn draw() { let _ = 0.0 + 0.5 + 1.0 + 2.0; }\n",
                encoding="utf-8",
            )
            self.assertEqual(literals.check(root), [])

    def test_scale_constant_requires_theme_token(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "panel.rs"
            source.write_text(
                "//! Panel.\n/// Inline padding.\nconst PAD: f32 = 8.0;\n",
                encoding="utf-8",
            )
            problems = literals.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("spacing scale", problems[0])

    def test_local_constant_requires_doc_comment(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "panel.rs"
            source.write_text("//! Panel.\nconst PAD: f32 = 13.0;\n", encoding="utf-8")
            problems = literals.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("/// explanation", problems[0])

    def test_documented_typed_domain_constant_passes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "panel.rs"
            source.write_text(
                "//! Panel.\n/// Brush radius in millimeters.\n"
                "const RADIUS_MM: f32 = 4.0_f32;\n",
                encoding="utf-8",
            )
            self.assertEqual(literals.check(root), [])

    def test_unnamed_layout_literal_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "panel.rs"
            source.write_text("//! Panel.\nfn draw() { let _ = 4.0; }\n", encoding="utf-8")
            problems = literals.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("4.0", problems[0])

    def test_hex_and_binary_literals_are_checked(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "panel.rs"
            source.write_text(
                "//! Panel.\nconst MASK: u64 = 0x9E37_79B9;\nfn draw() { let _ = 0x10; }\n",
                encoding="utf-8",
            )
            problems = literals.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("0x10", problems[0])

    def test_octal_and_negative_literals_are_checked(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "panel.rs"
            source.write_text(
                "//! Panel.\nfn draw() { let _ = 0o700; let _ = -1.0; }\n",
                encoding="utf-8",
            )
            problems = literals.check(root)
            self.assertEqual(len(problems), 2)
            self.assertTrue(any("0o700" in problem for problem in problems))
            self.assertTrue(any("-1.0" in problem for problem in problems))

    def test_theme_and_test_files_are_exempt(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            theme = root / "ui" / "theme.rs"
            theme.parent.mkdir(parents=True)
            theme.write_text("//! Theme.\nconst X: f32 = 4.0;\n", encoding="utf-8")
            tests = root / "panel_tests.rs"
            tests.write_text("fn f() { let _ = 7.0; }\n", encoding="utf-8")
            self.assertEqual(literals.check(root), [])

    def test_moved_ui_crate_theme_is_exempt_and_other_crates_are_skipped(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            theme = root / "crates" / "occluview-ui" / "src" / "ui" / "theme.rs"
            theme.parent.mkdir(parents=True)
            theme.write_text("//! Theme.\nconst X: f32 = 4.0;\n", encoding="utf-8")
            geometry = root / "crates" / "occluview-geometry" / "src" / "lib.rs"
            geometry.parent.mkdir(parents=True)
            geometry.write_text("//! Geometry.\nconst X: f32 = 7.0;\n", encoding="utf-8")
            panel = root / "crates" / "occluview-ui" / "src" / "ui" / "chip.rs"
            panel.write_text("//! Chip.\nfn draw() { let _ = 7.0; }\n", encoding="utf-8")
            problems = literals.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("chip.rs", problems[0])


if __name__ == "__main__":
    unittest.main()
