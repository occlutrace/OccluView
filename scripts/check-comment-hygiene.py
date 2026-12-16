#!/usr/bin/env python3
"""Check Rust comment width and module documentation coverage.

Rules:
- Every line comment or doc comment must fit in 100 columns.
- Every `mod.rs` and every Rust file longer than 100 lines starts with a `//!` doc comment.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

MAX_COLUMNS = 100
LONG_FILE_LINES = 100
MODULE_DOC_LOOKAHEAD = 40
SKIPPED_DIRECTORIES = {"target", ".git"}
DOC_HEADINGS = {"/// # Errors", "/// # Panics", "/// # Safety", "//! # Errors"}


def source_files(root: Path) -> list[Path]:
    files: list[Path] = []
    for path in sorted(root.rglob("*.rs")):
        relative = path.relative_to(root)
        if any(part in SKIPPED_DIRECTORIES for part in relative.parts):
            continue
        files.append(path)
    return files


def starts_with_module_doc(lines: list[str]) -> bool:
    """Return whether a visible //! line appears before the lookahead limit."""
    block_depth = 0
    for line in lines[:MODULE_DOC_LOOKAHEAD]:
        if block_depth == 0 and line.lstrip().startswith("//!"):
            return True
        index = 0
        while index < len(line):
            if block_depth == 0:
                if line.startswith("//", index):
                    break
                if line.startswith("/*", index):
                    block_depth = 1
                    index += 2
                    continue
                index += 1
            elif line.startswith("/*", index):
                block_depth += 1
                index += 2
            elif line.startswith("*/", index):
                block_depth -= 1
                index += 2
            else:
                index += 1
    return False


def violations_in_file(path: Path, root: Path) -> list[str]:
    text = path.read_text(encoding="utf-8")
    lines = text.splitlines()
    relative = path.relative_to(root)
    problems: list[str] = []
    for number, line in enumerate(lines, start=1):
        stripped = line.lstrip()
        if stripped.startswith("//") and len(line.expandtabs(4)) > MAX_COLUMNS:
            problems.append(
                f"{relative}:{number}: comment exceeds {MAX_COLUMNS} columns"
            )
        if stripped in DOC_HEADINGS:
            previous = lines[number - 2].lstrip() if number > 1 else ""
            comment_prefix = stripped[:3]
            if previous.rstrip() != comment_prefix:
                problems.append(
                    f"{relative}:{number}: missing blank doc line before {stripped[4:]}"
                )
    needs_module_doc = path.name == "mod.rs" or len(lines) > LONG_FILE_LINES
    if needs_module_doc and not starts_with_module_doc(lines):
        problems.append(f"{relative}:1: missing //! module documentation")
    return problems


def check(root: Path, paths: list[Path] | None = None) -> list[str]:
    if paths:
        files = [
            path
            for base in paths
            for path in ([base] if base.is_file() else source_files(base))
        ]
    else:
        files = source_files(root)
    problems: list[str] = []
    for path in files:
        problems.extend(violations_in_file(path, root))
    return problems


def main() -> int:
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
        print(f"{len(problems)} comment hygiene violation(s)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
