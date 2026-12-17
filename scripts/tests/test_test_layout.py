from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from script_under_test import load

layout = load("check-test-layout.py", "test_layout")


class TestLayoutTests(unittest.TestCase):
    def test_long_test_function_is_reported(self) -> None:
        name = layout.test_function_lengths(
            "#[test]\nfn long_case() {\n" + "    let x = 1;\n" * 101 + "}\n"
        )
        self.assertEqual(name[0][0], "long_case")
        self.assertGreater(name[0][2], 100)

    def test_short_test_and_braces_in_strings(self) -> None:
        functions = layout.test_function_lengths('#[test]\nfn short() {\n    let _s = "}}}";\n}\n')
        self.assertEqual(functions, [("short", 2, 3)])

    def test_multiline_signature_counts_from_the_brace_line(self) -> None:
        functions = layout.test_function_lengths(
            "#[test]\nfn multiline(\n"
            "    first: u32,\n"
            "    second: u32,\n"
            ") {\n"
            "    let _ = first + second;\n"
            "}\n"
        )
        self.assertEqual(functions, [("multiline", 2, 6)])

    def test_underscore_tests_name_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "crates" / "demo" / "src" / "demo_tests.rs"
            path.parent.mkdir(parents=True)
            path.write_text("#[test]\nfn case() {}\n", encoding="utf-8")
            problems = layout.check(root)
            self.assertTrue(any("*_tests.rs" in problem for problem in problems))

    def test_long_test_file_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "crates" / "demo" / "src" / "tests.rs"
            path.parent.mkdir(parents=True)
            path.write_text("// line\n" * 551, encoding="utf-8")
            problems = layout.check(root)
            self.assertTrue(any("551 lines" in problem for problem in problems))

    def test_inline_test_module_in_production_file_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "crates" / "demo" / "src" / "lib.rs"
            path.parent.mkdir(parents=True)
            path.write_text(
                '#[cfg(all(test, target_os = "linux"))]\nmod tests {\n'
                "    #[test]\n    fn case() {}\n}\n",
                encoding="utf-8",
            )
            problems = layout.check(root)
            self.assertTrue(any("inline test module" in problem for problem in problems))

    def test_test_attribute_in_production_file_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "crates" / "demo" / "src" / "lib.rs"
            path.parent.mkdir(parents=True)
            path.write_text("#[test]\nfn case() {}\n", encoding="utf-8")
            problems = layout.check(root)
            self.assertTrue(any("#[test] in a production file" in problem for problem in problems))

    def test_visible_inline_test_module_in_production_file_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "crates" / "demo" / "src" / "lib.rs"
            path.parent.mkdir(parents=True)
            path.write_text(
                "#[cfg(test)]\npub(crate) mod tests {\n    #[test]\n    fn case() {}\n}\n",
                encoding="utf-8",
            )
            problems = layout.check(root)
            self.assertTrue(any("inline test module" in problem for problem in problems))

    def test_timed_polling_in_test_file_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "crates" / "demo" / "src" / "tests.rs"
            path.parent.mkdir(parents=True)
            path.write_text(
                "#[test]\nfn case() {\n    std::thread::park_timeout(ms);\n}\n",
                encoding="utf-8",
            )
            problems = layout.check(root)
            self.assertTrue(any("timed wait/poll" in problem for problem in problems))

    def test_imported_unqualified_timed_wait_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "crates" / "demo" / "src" / "tests.rs"
            path.parent.mkdir(parents=True)
            path.write_text(
                "use std::thread::sleep;\n\n#[test]\nfn case() {\n    sleep(ms);\n}\n",
                encoding="utf-8",
            )
            problems = layout.check(root)
            self.assertTrue(any("timed wait/poll" in problem for problem in problems))


if __name__ == "__main__":
    unittest.main()
