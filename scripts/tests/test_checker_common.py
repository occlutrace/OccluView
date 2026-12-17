from __future__ import annotations

import unittest

from script_under_test import load

common = load("checker_common.py", "checker_common")


class CheckerCommonTests(unittest.TestCase):
    def test_masks_comments_strings_and_raw_strings(self) -> None:
        source = (
            'let a = "text"; // trailing\n'
            "/* outer /* nested */ rest */\n"
            'let b = r#"raw "quoted" text"#;\n'
            "let c = 'x';\n"
            "let d = '\\u{1f600}';\n"
            "keep();\n"
        )
        masked = common.mask_comments_and_strings(source)
        self.assertIn("keep();", masked)
        self.assertNotIn("trailing", masked)
        self.assertNotIn("nested", masked)
        self.assertNotIn("raw", masked)
        self.assertEqual(masked.count("\n"), source.count("\n"))

    def test_keeps_lifetimes_visible(self) -> None:
        source = "fn borrow<'a>(value: &'a str) -> &'a str { value }\n"
        self.assertEqual(common.mask_comments_and_strings(source), source)


if __name__ == "__main__":
    unittest.main()
