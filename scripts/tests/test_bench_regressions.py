from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from script_under_test import load

bench_regressions = load("check-bench-regressions.py", "bench_regressions")


class BenchRegressionTests(unittest.TestCase):
    def test_repeated_regressions_increment_and_reset(self) -> None:
        previous = {"a": 100.0, "b": 100.0}
        current = {"a": 120.0, "b": 105.0}
        streaks = {"a": 2, "b": 2}
        updated, regressions, repeated = bench_regressions.update(previous, current, streaks, 10.0)
        self.assertEqual(updated, {"a": 3})
        self.assertEqual(len(regressions), 1)
        self.assertEqual(repeated, ["a"])

    def test_small_change_is_not_a_regression(self) -> None:
        updated, regressions, repeated = bench_regressions.update(
            {"a": 100.0}, {"a": 105.0}, {"a": 2}, 10.0
        )
        self.assertEqual(updated, {})
        self.assertEqual(regressions, [])
        self.assertEqual(repeated, [])

    def test_custom_min_streak_marks_repeated_regression(self) -> None:
        updated, regressions, repeated = bench_regressions.update(
            {"a": 100.0}, {"a": 120.0}, {"a": 1}, 10.0, 2
        )
        self.assertEqual(updated, {"a": 2})
        self.assertEqual(len(regressions), 1)
        self.assertEqual(repeated, ["a"])

    def test_loads_critcmp_export_schema(self) -> None:
        export = {
            "name": "nightly",
            "benchmarks": {
                "group/case": {
                    "baseline": "nightly",
                    "fullname": "nightly/group/case",
                    "criterion_estimates_v1": {
                        "mean": {"point_estimate": 1234.5},
                    },
                }
            },
        }
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "baseline.json"
            path.write_text(json.dumps(export), encoding="utf-8")
            self.assertEqual(bench_regressions.load_means(path), {"group/case": 1234.5})


if __name__ == "__main__":
    unittest.main()
