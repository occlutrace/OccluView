import unittest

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


if __name__ == "__main__":
    unittest.main()
