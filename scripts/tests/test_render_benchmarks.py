from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from script_under_test import load

render_benchmarks = load("render-benchmarks.py", "render_benchmarks")


class RenderBenchmarksTests(unittest.TestCase):
    def test_collects_and_formats_criterion_estimates(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            estimate = root / "group" / "case" / "new" / "estimates.json"
            estimate.parent.mkdir(parents=True)
            estimate.write_text(
                json.dumps(
                    {
                        "mean": {
                            "point_estimate": 1_500_000.0,
                            "confidence_interval": {
                                "lower_bound": 1_400_000.0,
                                "upper_bound": 1_600_000.0,
                            },
                        }
                    }
                ),
                encoding="utf-8",
            )
            results = render_benchmarks.collect_results(root, "new")
            self.assertEqual(results, [("group/case", 1_500_000.0, 1_400_000.0, 1_600_000.0)])
            table = render_benchmarks.render_table(results)
            self.assertIn("`group/case`", table)
            self.assertIn("1.50 ms", table)

    def test_replace_section_keeps_surrounding_markdown(self) -> None:
        markdown = "before\n<!-- BENCHMARKS:START -->\nold\n<!-- BENCHMARKS:END -->\nafter\n"
        updated = render_benchmarks.replace_section(markdown, "| new |")
        self.assertEqual(
            updated,
            "before\n<!-- BENCHMARKS:START -->\n| new |\n<!-- BENCHMARKS:END -->\nafter\n",
        )

    def test_missing_markers_are_rejected(self) -> None:
        with self.assertRaises(SystemExit):
            render_benchmarks.replace_section("no markers", "| new |")


if __name__ == "__main__":
    unittest.main()
