#!/usr/bin/env python3
"""Reject unnamed numeric layout literals in application UI code.

Numeric literals, including hex and binary forms, are allowed only for the
values 0, 0.5, 1, and 2, or inside const/static declarations. Local ``f32``
constants must reference the shared spacing scale, or carry a ``///``
explanation and express a domain value with an explicit ``_f32`` suffix.
Theme tokens and palettes are exempt files.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ALLOWED_VALUES = {0.0, 0.5, 1.0, 2.0}
SPACING_SCALE = {2.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 40.0}
SKIPPED_DIRECTORIES = {"target", ".git"}
EXEMPT_FILES = {"ui/theme.rs", "ui/palette.rs"}
UI_CRATES = {"occluview-app", "occluview-ui", "occluview-tools"}
CRATE_SOURCE_DEPTH = 3
NUMBER = re.compile(
    r"(?<![\w.])(-?(?:0[xX][0-9a-fA-F_]+|0[bB][01_]+|0[oO][0-7_]+|"
    r"\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?))"
    r"(?:[a-zA-Z_][a-zA-Z0-9_]*)?"
)
CONST_START = re.compile(r"\b(?:const|static)\s+[A-Za-z_][A-Za-z0-9_]*\s*:")
F32_CONSTANT = re.compile(
    r"\bconst\s+([A-Z][A-Z0-9_]*)\s*:\s*f32\s*=\s*"
    r"(-?(?:0[xX][0-9a-fA-F_]+|0[bB][01_]+|0[oO][0-7_]+|"
    r"\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?))(_f32)?\s*;"
)
CONFIG_TEST = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")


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
                if end + 1 < length and text[end + 1] == "u":
                    closing = text.find("}", end + 2)
                    end = length if closing == -1 else closing + 1
                else:
                    end += 2
            else:
                end += 1
            if end < length and text[end] == "'":
                blank(index, end + 1)
                index = end + 1
                continue
        index += 1
    return "".join(out)


def strip_cfg_test_spans(masked: str) -> str:
    """Blank the body of every ``#[cfg(test)]`` item."""
    out = list(masked)

    def blank(start: int, end: int) -> None:
        for index in range(start, min(end, len(out))):
            if out[index] != "\n":
                out[index] = " "

    for match in CONFIG_TEST.finditer(masked):
        if out[match.start()] == " ":
            continue
        index = match.end()
        while index < len(masked) and masked[index] not in "{;":
            index += 1
        if index >= len(masked) or masked[index] == ";":
            continue
        depth = 0
        end = index
        while end < len(masked):
            if masked[end] == "{":
                depth += 1
            elif masked[end] == "}":
                depth -= 1
                if depth == 0:
                    end += 1
                    break
            end += 1
        blank(match.start(), end)
    return "".join(out)


def const_spans(masked: str) -> list[tuple[int, int]]:
    """Return character spans of const and static item declarations."""
    spans: list[tuple[int, int]] = []
    for match in CONST_START.finditer(masked):
        index = match.end()
        depth = 0
        while index < len(masked):
            char = masked[index]
            if char in "([{":
                depth += 1
            elif char in ")]}":
                depth = max(0, depth - 1)
            elif char == ";" and depth == 0:
                spans.append((match.start(), index + 1))
                break
            index += 1
    return spans


def numeric_value(token: str) -> float | None:
    """Return the numeric value of a literal token, or None if unparseable."""
    cleaned = token.replace("_", "")
    try:
        if cleaned.lstrip("-").lower().startswith(("0x", "0b", "0o")):
            return float(int(cleaned, 0))
        return float(cleaned)
    except ValueError:
        return None


def violations_in_file(path: Path, root: Path) -> list[str]:
    """Return numeric literal violations for one file."""
    relative = path.relative_to(root)
    rel_text = relative.as_posix()
    if any(part in SKIPPED_DIRECTORIES for part in relative.parts):
        return []
    if (
        relative.parts
        and relative.parts[0] == "crates"
        and (
            len(relative.parts) < CRATE_SOURCE_DEPTH
            or relative.parts[1] not in UI_CRATES
            or relative.parts[2] != "src"
        )
    ):
        return []
    lower_parts = [part.lower() for part in relative.parts]
    if (
        rel_text in EXEMPT_FILES
        or rel_text.endswith(tuple(f"/{exempt}" for exempt in EXEMPT_FILES))
        or any(
            part in {"tests", "tests.rs", "test_support", "test_support.rs", "dev"}
            or part.endswith("_tests")
            or part.endswith("_tests.rs")
            or part.startswith("test_")
            for part in lower_parts
        )
    ):
        return []
    text = path.read_text(encoding="utf-8")
    masked = strip_cfg_test_spans(mask_comments_and_strings(text))
    spans = const_spans(masked)
    problems: list[str] = []
    lines = text.splitlines()
    for match in F32_CONSTANT.finditer(masked):
        line = masked.count("\n", 0, match.start()) + 1
        value = numeric_value(match.group(2))
        if value is None:
            continue
        typed_domain = match.group(3) is not None
        documented = preceding_doc_comment(lines, line)
        if not typed_domain and value in SPACING_SCALE:
            problems.append(
                f"{relative}:{line}: local f32 constant {match.group(1)} duplicates "
                f"spacing scale value {value:g}; use a theme token"
            )
        elif not documented:
            problems.append(
                f"{relative}:{line}: local f32 constant {match.group(1)} needs a "
                "/// explanation of its origin"
            )
    for match in NUMBER.finditer(masked):
        if any(start <= match.start() < end for start, end in spans):
            continue
        value = numeric_value(match.group(1))
        if value is not None and value in ALLOWED_VALUES:
            continue
        line = masked.count("\n", 0, match.start()) + 1
        problems.append(
            f"{relative}:{line}: unnamed UI numeric literal {match.group(0)!r}; use a named token"
        )
    return problems


def preceding_doc_comment(lines: list[str], line: int) -> bool:
    """Return whether a line has a contiguous ``///`` doc block above it."""
    index = line - 2
    while index >= 0 and lines[index].lstrip().startswith("#["):
        index -= 1
    if index < 0:
        return False
    if not lines[index].lstrip().startswith("///"):
        return False
    while index >= 0 and lines[index].lstrip().startswith("///"):
        index -= 1
    return True


def source_files(root: Path) -> list[Path]:
    """Return Rust files in the application UI tree."""
    return sorted(root.rglob("*.rs"))


def check(root: Path, paths: list[Path] | None = None) -> list[str]:
    """Check selected paths or the application source tree."""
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
    """Run the literal checker and print violations."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parents[1],
        help="repository root containing the application UI crates",
    )
    parser.add_argument(
        "paths",
        type=Path,
        nargs="*",
        help="optional files or directories relative to --root",
    )
    args = parser.parse_args()
    root = args.root.resolve()
    selected = [root / path for path in args.paths] or None
    problems = check(root, selected)
    for problem in problems:
        print(problem)
    if problems:
        print(f"{len(problems)} UI numeric literal violation(s)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
