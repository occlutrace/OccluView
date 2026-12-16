import importlib.util
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "check-comment-hygiene.py"

spec = importlib.util.spec_from_file_location("check_comment_hygiene", SCRIPT)
module = importlib.util.module_from_spec(spec)
assert spec.loader is not None
spec.loader.exec_module(module)


class CommentHygieneTests(unittest.TestCase):
    def test_clean_sources_pass(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "crates" / "demo" / "src" / "mod.rs"
            source.parent.mkdir(parents=True)
            source.write_text(
                "//! Demo module.\n/// A short line.\npub fn value() -> u8 { 1 }\n",
                encoding="utf-8",
            )
            self.assertEqual(module.check(root), [])

    def test_long_comment_is_reported(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "src" / "lib.rs"
            source.parent.mkdir(parents=True)
            source.write_text(
                "//! Demo.\n// " + "x" * 101 + "\n",
                encoding="utf-8",
            )
            problems = module.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("comment exceeds 100 columns", problems[0])

    def test_production_file_without_module_doc_is_reported(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "src" / "lib.rs"
            source.parent.mkdir(parents=True)
            source.write_text("fn line() {}\n", encoding="utf-8")
            problems = module.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("missing //! module documentation", problems[0])

    def test_module_doc_inside_block_comment_is_not_accepted(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "src" / "lib.rs"
            source.parent.mkdir(parents=True)
            source.write_text(
                "/*\n//! Hidden module doc.\n*/\n" + "fn line() {}\n" * 101,
                encoding="utf-8",
            )
            problems = module.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("missing //! module documentation", problems[0])

    def test_mod_rs_requires_module_doc_even_when_short(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "src" / "mod.rs"
            source.parent.mkdir(parents=True)
            source.write_text("pub mod demo;\n", encoding="utf-8")
            problems = module.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("missing //! module documentation", problems[0])

    def test_test_file_may_omit_module_doc(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "src" / "tests.rs"
            source.parent.mkdir(parents=True)
            source.write_text("fn case() {}\n", encoding="utf-8")
            self.assertEqual(module.check(root), [])

    def test_single_line_reexport_may_omit_module_doc(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "src" / "catalog.rs"
            source.parent.mkdir(parents=True)
            source.write_text("pub use inner::Catalog;\n", encoding="utf-8")
            self.assertEqual(module.check(root), [])

    def test_errors_heading_requires_blank_doc_line(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "src" / "lib.rs"
            source.parent.mkdir(parents=True)
            source.write_text(
                "//! Demo.\n/// Read it.\n/// # Errors\n/// Returns an error.\n",
                encoding="utf-8",
            )
            problems = module.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("missing blank doc line", problems[0])

    def test_repository_root_below_target_directory_is_not_skipped(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "target" / "repo"
            source = root / "src" / "lib.rs"
            source.parent.mkdir(parents=True)
            source.write_text("//! Demo.\n// " + "x" * 101 + "\n", encoding="utf-8")
            problems = module.check(root)
            self.assertEqual(len(problems), 1)
            self.assertIn("comment exceeds 100 columns", problems[0])


if __name__ == "__main__":
    unittest.main()
