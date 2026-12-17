#!/usr/bin/env python3
"""Check Rust test file naming, size, and test-function length limits.

Rules:
- No Rust source file is named ``*_tests.rs``.
- Test files stay at or below 550 lines.
- ``#[test]`` functions stay at or below 100 lines.
- Test files do not poll with ``thread::sleep``, ``thread::park_timeout`` or
  ``yield_now``.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

from checker_common import mask_comments_and_strings

MAX_TEST_FILE_LINES = 550
MAX_TEST_FUNCTION_LINES = 100
SKIPPED_DIRECTORIES = {"target", ".git"}
TEST_ATTRIBUTE = re.compile(r"#\s*\[\s*test\s*\]")
FUNCTION = re.compile(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\b")
INLINE_TEST_MODULE = re.compile(
    r"#\s*\[\s*cfg\s*\([^\]]*\btest\b[^\]]*\)\s*\]\s*(?:#\s*\[[^\]]*\]\s*)*"
    r"(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+[A-Za-z_][A-Za-z0-9_]*\s*\{"
)
FORBIDDEN_TEST_WAIT = re.compile(r"\b(?:sleep|park_timeout|yield_now)\s*\(")


def source_files(root: Path) -> list[Path]:
    """Return all Rust source files below ``root``, skipping build output."""
    files: list[Path] = []
    for path in sorted(root.rglob("*.rs")):
        relative = path.relative_to(root)
        if any(part in SKIPPED_DIRECTORIES for part in relative.parts):
            continue
        files.append(path)
    return files


def is_test_file(relative: Path) -> bool:
    """Return whether a path holds tests, fixtures, or test support code."""
    if any(
        part
        in {
            "tests",
            "test_support",
        }
        for part in relative.parts
    ):
        return True
    name = relative.name
    return (
        name == "tests.rs"
        or name.endswith("_tests.rs")
        or name.startswith("test_")
        or name == "test_support.rs"
    )


def test_function_lengths(text: str) -> list[tuple[str, int, int]]:
    """Return ``(name, start_line, line_count)`` for ``#[test]`` functions."""
    masked = mask_comments_and_strings(text)
    lines = masked.splitlines()
    functions: list[tuple[str, int, int]] = []
    pending_test = False
    index = 0
    while index < len(lines):
        line = lines[index]
        if TEST_ATTRIBUTE.search(line):
            pending_test = True
        if pending_test:
            match = FUNCTION.search(line)
            if match is not None:
                name = match.group(1)
                start = index
                signature_tail = line[match.end() :]
                depth = signature_tail.count("{") - signature_tail.count("}")
                cursor = index
                if depth <= 0:
                    # The opening brace can sit on a later line.
                    cursor = index + 1
                    while cursor < len(lines) and "{" not in lines[cursor]:
                        cursor += 1
                    if cursor < len(lines):
                        depth = 0
                        for position in range(cursor, len(lines)):
                            depth += lines[position].count("{") - lines[position].count("}")
                            if depth <= 0:
                                cursor = position
                                break
                else:
                    for position in range(index + 1, len(lines)):
                        depth += lines[position].count("{") - lines[position].count("}")
                        if depth <= 0:
                            cursor = position
                            break
                functions.append((name, start + 1, cursor - start + 1))
                pending_test = False
                index = cursor
        index += 1
    return functions


def violations_in_file(path: Path, root: Path) -> list[str]:
    """Return layout violations for one source file."""
    relative = path.relative_to(root)
    problems: list[str] = []
    if relative.name.endswith("_tests.rs"):
        problems.append(f"{relative}:1: *_tests.rs names are not allowed; use tests.rs")
    text = path.read_text(encoding="utf-8")
    line_count = len(text.splitlines())
    if is_test_file(relative) and line_count > MAX_TEST_FILE_LINES:
        problems.append(
            f"{relative}:1: test file has {line_count} lines (limit {MAX_TEST_FILE_LINES})"
        )
    if is_test_file(relative):
        for name, start, length in test_function_lengths(text):
            if length > MAX_TEST_FUNCTION_LINES:
                problems.append(
                    f"{relative}:{start}: test {name} is {length} lines "
                    f"(limit {MAX_TEST_FUNCTION_LINES})"
                )
        masked = mask_comments_and_strings(text)
        wait = FORBIDDEN_TEST_WAIT.search(masked)
        if wait is not None:
            line = masked.count("\n", 0, wait.start()) + 1
            problems.append(
                f"{relative}:{line}: timed wait/poll in a test; use an event, channel or condvar"
            )
    else:
        masked = mask_comments_and_strings(text)
        inline = INLINE_TEST_MODULE.search(masked)
        if inline is not None:
            line = masked.count("\n", 0, inline.start()) + 1
            problems.append(
                f"{relative}:{line}: inline test module in a production file; move it to tests.rs"
            )
        test_attribute = TEST_ATTRIBUTE.search(masked)
        if test_attribute is not None:
            line = masked.count("\n", 0, test_attribute.start()) + 1
            problems.append(
                f"{relative}:{line}: #[test] in a production file; move it to a test file"
            )
    return problems


def check(root: Path, paths: list[Path] | None = None) -> list[str]:
    """Check selected paths or the whole repository."""
    if paths:
        files = [
            path for base in paths for path in ([base] if base.is_file() else source_files(base))
        ]
    else:
        files = source_files(root)
    problems: list[str] = []
    for path in files:
        problems.extend(violations_in_file(path, root))
    return problems


def main() -> int:
    """Run the checker and print violations."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parents[1],
        help="repository root to scan",
    )
    parser.add_argument(
        "paths",
        type=Path,
        nargs="*",
        help="optional files or directories under the repository root",
    )
    args = parser.parse_args()
    root = args.root.resolve()
    selected = [root / path for path in args.paths] or None
    problems = check(root, selected)
    for problem in problems:
        print(problem)
    if problems:
        print(f"{len(problems)} test layout violation(s)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
