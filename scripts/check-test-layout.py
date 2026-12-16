#!/usr/bin/env python3
"""Check Rust test file naming, size, and test-function length limits.

Rules:
- No Rust source file is named ``*_tests.rs``.
- Test files stay at or below 600 lines.
- ``#[test]`` functions stay at or below 100 lines.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

MAX_TEST_FILE_LINES = 600
MAX_TEST_FUNCTION_LINES = 100
SKIPPED_DIRECTORIES = {"target", ".git"}
TEST_ATTRIBUTE = re.compile(r"#\s*\[\s*test\s*\]")
FUNCTION = re.compile(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\b")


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
            "primary_ui_tests",
            "tool_cross_tests",
            "input_ownership_tests",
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


def mask_comments_and_strings(text: str) -> str:  # noqa: PLR0912, PLR0915
    """Replace comments and string literals with spaces, preserving newlines."""
    out = list(text)
    length = len(text)

    def blank(start: int, end: int) -> None:
        for index in range(start, min(end, length)):
            if out[index] != "\n":
                out[index] = " "

    index = 0
    while index < length:
        char = text[index]
        if char == "/" and index + 1 < length and text[index + 1] == "/":
            end = text.find("\n", index)
            end = length if end == -1 else end
            blank(index, end)
            index = end
            continue
        if char == "/" and index + 1 < length and text[index + 1] == "*":
            depth = 1
            end = index + 2
            while end < length and depth:
                if text.startswith("/*", end):
                    depth += 1
                    end += 2
                elif text.startswith("*/", end):
                    depth -= 1
                    end += 2
                else:
                    end += 1
            blank(index, end)
            index = end
            continue
        if char == "r" or (char == "b" and index + 1 < length and text[index + 1] == "r"):
            cursor = index + 1 if char == "r" else index + 2
            hashes = 0
            while cursor < length and text[cursor] == "#":
                hashes += 1
                cursor += 1
            if cursor < length and text[cursor] == '"':
                terminator = '"' + "#" * hashes
                end = text.find(terminator, cursor + 1)
                end = length if end == -1 else end + len(terminator)
                blank(index, end)
                index = end
                continue
        if char == '"':
            end = index + 1
            while end < length:
                if text[end] == "\\":
                    end += 2
                    continue
                if text[end] == '"':
                    end += 1
                    break
                end += 1
            blank(index, end)
            index = end
            continue
        if char == "'":
            end = index + 1
            if end < length and text[end] == "\\":
                end += 2
            else:
                end += 1
            if end < length and text[end] == "'":
                blank(index, end + 1)
                index = end + 1
                continue
        index += 1
    return "".join(out)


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
