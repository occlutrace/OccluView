import contextlib
import io
import json
import subprocess
import unittest
from unittest import mock

from script_under_test import load

check_layer_ranks = load("check-layer-ranks.py", "check_layer_ranks")


def package(name, *dependencies):
    return {
        "name": name,
        "dependencies": [
            {"name": dependency, "kind": kind} for dependency, kind in dependencies
        ],
    }


class CheckRanksTests(unittest.TestCase):
    def test_member_without_rank_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {"packages": [package("a")], "metadata": {"layer-ranks": {}}}
        )
        self.assertEqual(problems, ["a: no layer rank"])

    def test_non_table_rank_section_is_reported(self):
        for ranks in ([], 3, ["a"]):
            with self.subTest(ranks=ranks):
                problems = check_layer_ranks.check_ranks(
                    {"packages": [package("a")], "metadata": {"layer-ranks": ranks}}
                )
                self.assertEqual(
                    problems,
                    ["layer-ranks: must be a table of crate names to integer ranks"],
                )

    def test_stray_rank_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a")],
                "metadata": {"layer-ranks": {"a": 1, "c": 0}},
            }
        )
        self.assertEqual(
            problems, ["c: rank for a crate that is not a workspace member"]
        )

    def test_same_rank_dependency_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a", ("b", "normal")), package("b")],
                "metadata": {"layer-ranks": {"a": 1, "b": 1}},
            }
        )
        self.assertEqual(problems, ["a (1) depends on b (1, normal)"])

    def test_dependency_without_kind_is_reported_as_normal(self):
        for entry in ({"name": "b", "kind": None}, {"name": "b"}):
            with self.subTest(entry=entry):
                problems = check_layer_ranks.check_ranks(
                    {
                        "packages": [
                            {"name": "a", "dependencies": [entry]},
                            package("b"),
                        ],
                        "metadata": {"layer-ranks": {"a": 1, "b": 1}},
                    }
                )
                self.assertEqual(problems, ["a (1) depends on b (1, normal)"])

    def test_dev_dependency_at_higher_rank_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a", ("b", "dev")), package("b")],
                "metadata": {"layer-ranks": {"a": 1, "b": 2}},
            }
        )
        self.assertEqual(problems, ["a (1) depends on b (2, dev)"])

    def test_build_dependency_at_higher_rank_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a", ("c", "build")), package("c")],
                "metadata": {"layer-ranks": {"a": 1, "c": 2}},
            }
        )
        self.assertEqual(problems, ["a (1) depends on c (2, build)"])

    def test_higher_rank_dependency_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a", ("b", "normal")), package("b")],
                "metadata": {"layer-ranks": {"a": 0, "b": 1}},
            }
        )
        self.assertEqual(problems, ["a (0) depends on b (1, normal)"])

    def test_lower_rank_dependency_is_accepted(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a", ("b", "normal")), package("b")],
                "metadata": {"layer-ranks": {"a": 1, "b": 0}},
            }
        )
        self.assertEqual(problems, [])

    def test_same_rank_dev_dependency_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a", ("b", "dev")), package("b")],
                "metadata": {"layer-ranks": {"a": 1, "b": 1}},
            }
        )
        self.assertEqual(problems, ["a (1) depends on b (1, dev)"])

    def test_same_rank_build_dependency_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a", ("b", "build")), package("b")],
                "metadata": {"layer-ranks": {"a": 1, "b": 1}},
            }
        )
        self.assertEqual(problems, ["a (1) depends on b (1, build)"])

    def test_non_integer_rank_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a", ("b", "normal")), package("b")],
                "metadata": {"layer-ranks": {"a": "1", "b": 0}},
            }
        )
        self.assertEqual(
            problems, ["a: layer rank must be a non-negative integer"]
        )

    def test_negative_rank_is_reported(self):
        problems = check_layer_ranks.check_ranks(
            {
                "packages": [package("a", ("b", "normal")), package("b")],
                "metadata": {"layer-ranks": {"a": -1, "b": 0}},
            }
        )
        self.assertEqual(
            problems, ["a: layer rank must be a non-negative integer"]
        )

    def test_missing_cargo_is_reported(self):
        with mock.patch.object(
            check_layer_ranks.subprocess, "run", side_effect=FileNotFoundError
        ), contextlib.redirect_stderr(io.StringIO()) as stderr:
            status = check_layer_ranks.main()
        self.assertEqual(status, 2)
        self.assertEqual(
            stderr.getvalue().strip(), "layer ranks: cargo was not found on PATH"
        )

    def test_cargo_metadata_failure_reports_stderr(self):
        failure = subprocess.CalledProcessError(
            101, ["cargo"], stderr="error: the lock file needs to be updated"
        )
        with mock.patch.object(
            check_layer_ranks.subprocess, "run", side_effect=failure
        ), contextlib.redirect_stderr(io.StringIO()) as stderr:
            status = check_layer_ranks.main()
        self.assertEqual(status, 2)
        self.assertIn("lock file", stderr.getvalue())

    def test_invalid_cargo_metadata_json_is_reported(self):
        result = subprocess.CompletedProcess(["cargo"], 0, stdout="{")
        with mock.patch.object(
            check_layer_ranks.subprocess, "run", return_value=result
        ), contextlib.redirect_stderr(io.StringIO()) as stderr:
            status = check_layer_ranks.main()
        self.assertEqual(status, 2)
        self.assertIn("invalid JSON", stderr.getvalue())

    def test_cargo_metadata_is_decoded_as_utf8(self):
        result = subprocess.CompletedProcess(
            ["cargo"],
            0,
            stdout='{"packages": [], "metadata": {"layer-ranks": {}}}',
        )
        with mock.patch.object(
            check_layer_ranks.subprocess, "run", return_value=result
        ) as run:
            status = check_layer_ranks.main()
        self.assertEqual(status, 0)
        self.assertEqual(run.call_args.kwargs["encoding"], "utf-8")

    def test_main_returns_zero_for_sound_ranks(self):
        result = subprocess.CompletedProcess(
            ["cargo"],
            0,
            stdout=json.dumps(
                {
                    "packages": [
                        package("a", ("b", "normal")),
                        package("b"),
                    ],
                    "metadata": {"layer-ranks": {"a": 1, "b": 0}},
                }
            ),
        )
        with mock.patch.object(
            check_layer_ranks.subprocess, "run", return_value=result
        ), contextlib.redirect_stderr(io.StringIO()) as stderr:
            status = check_layer_ranks.main()
        self.assertEqual(status, 0)
        self.assertEqual(stderr.getvalue(), "")

    def test_main_reports_rank_problem_with_exit_status_one(self):
        result = subprocess.CompletedProcess(
            ["cargo"],
            0,
            stdout=json.dumps(
                {
                    "packages": [
                        package("a", ("b", "normal")),
                        package("b"),
                    ],
                    "metadata": {"layer-ranks": {"a": 1, "b": 1}},
                }
            ),
        )
        with mock.patch.object(
            check_layer_ranks.subprocess, "run", return_value=result
        ), contextlib.redirect_stderr(io.StringIO()) as stderr:
            status = check_layer_ranks.main()
        self.assertEqual(status, 1)
        self.assertEqual(
            stderr.getvalue().strip(), "a (1) depends on b (1, normal)"
        )


if __name__ == "__main__":
    unittest.main()
