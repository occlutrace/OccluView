#!/usr/bin/env python3
"""Fail when a workspace crate has more than 12 root modules.

Counts top-level `mod name;` declarations in each crate's `src/lib.rs` (or
`src/main.rs` when the crate has no library) and excludes modules compiled only
for tests or the `test-support` feature. Inline `mod name { ... }` blocks are
not root module files.

Run from the repository root.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

from checker_common import mask_comments_and_strings

MAX_ROOT_MODULES = 12
MODULE_DECLARATION = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;")
CFG_ATTRIBUTE = re.compile(r"#\[\s*cfg\((.*)\)\s*\]")


def split_top_level(value: str) -> list[str]:
    """Split comma-separated cfg alternatives at parenthesis depth zero."""
    parts: list[str] = []
    depth = 0
    start = 0
    for index, char in enumerate(value):
        if char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
        elif char == "," and depth == 0:
            parts.append(value[start:index])
            start = index + 1
    parts.append(value[start:])
    return [part for part in parts if part]


def is_test_only(attributes: list[str]) -> bool:
    """Return whether the attributes gate the module to test builds only."""
    for attribute in attributes:
        match = CFG_ATTRIBUTE.search(attribute)
        if match is None:
            continue
        condition = re.sub(r"\s+", "", match.group(1))
        if condition == "test":
            return True
        if condition.startswith("any(") and condition.endswith(")"):
            alternatives = split_top_level(condition[4:-1])
            if alternatives and all(
                alternative in {"test", 'feature="test-support"'} for alternative in alternatives
            ):
                return True
    return False


def root_modules(source: str) -> list[str]:
    """Return non-test top-level external module names declared in source."""
    masked_lines = mask_comments_and_strings(source).splitlines()
    source_lines = source.splitlines()
    modules: list[str] = []
    depth = 0
    for index, line in enumerate(masked_lines):
        if depth == 0:
            match = MODULE_DECLARATION.match(line)
            if match is not None:
                attributes: list[str] = []
                cursor = index - 1
                while cursor >= 0:
                    previous = source_lines[cursor].strip()
                    if previous.startswith("#[") and previous.endswith("]"):
                        attributes.insert(0, previous)
                        cursor -= 1
                        continue
                    break
                if not is_test_only(attributes):
                    modules.append(match.group(1))
        depth += line.count("{") - line.count("}")
    return modules


def check_file(path: Path, limit: int = MAX_ROOT_MODULES) -> list[str]:
    """Return violations for one crate root file."""
    modules = root_modules(path.read_text(encoding="utf-8"))
    if len(modules) <= limit:
        return []
    crate = path.parent.parent.name
    return [f"{crate}: {len(modules)} root modules (limit {limit}): {', '.join(modules)}"]


def check(root: Path, limit: int = MAX_ROOT_MODULES) -> list[str]:
    """Check every workspace crate below root and return violations."""
    problems: list[str] = []
    for crate in sorted((root / "crates").glob("*")):
        source_dir = crate / "src"
        if not source_dir.is_dir():
            continue
        candidates = [source_dir / "lib.rs", source_dir / "main.rs"]
        present = [path for path in candidates if path.is_file()]
        violations = [violation for path in present for violation in check_file(path, limit)]
        problems.extend(violations)
    return problems


def main_with_root(root: Path, limit: int = MAX_ROOT_MODULES) -> int:
    """Check one repository root and return the exit status."""
    problems = check(root, limit)
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


def main() -> int:
    """Run the root module limit check and return the exit status."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parents[1],
        help="repository root to scan",
    )
    args = parser.parse_args()
    return main_with_root(args.root.resolve())


if __name__ == "__main__":
    raise SystemExit(main())
