#!/usr/bin/env python3
"""Render Criterion benchmark results as the table in docs/benchmarks.md.

Reads ``target/criterion/**/<baseline>/estimates.json`` and replaces the block
between the markers in the markdown file. Criterion stores point estimates and
confidence bounds in nanoseconds. Without ``--markdown`` the table is printed
to stdout.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

START_MARKER = "<!-- BENCHMARKS:START -->"
END_MARKER = "<!-- BENCHMARKS:END -->"
NANOSECONDS_PER_MICROSECOND = 1_000.0
NANOSECONDS_PER_MILLISECOND = 1_000_000.0
NANOSECONDS_PER_SECOND = 1_000_000_000.0


def format_duration(nanoseconds: float) -> str:
    """Format a duration given in nanoseconds with a readable unit."""
    if nanoseconds < NANOSECONDS_PER_MICROSECOND:
        return f"{nanoseconds:.0f} ns"
    if nanoseconds < NANOSECONDS_PER_MILLISECOND:
        return f"{nanoseconds / NANOSECONDS_PER_MICROSECOND:.2f} µs"
    if nanoseconds < NANOSECONDS_PER_SECOND:
        return f"{nanoseconds / NANOSECONDS_PER_MILLISECOND:.2f} ms"
    return f"{nanoseconds / NANOSECONDS_PER_SECOND:.2f} s"


def collect_results(criterion: Path, baseline: str) -> list[tuple[str, float, float, float]]:
    """Collect ``(name, point, lower, upper)`` from Criterion estimate files."""
    results: list[tuple[str, float, float, float]] = []
    for estimates in sorted(criterion.rglob(f"{baseline}/estimates.json")):
        relative = estimates.relative_to(criterion)
        parts = list(relative.parts[:-2])
        if not parts:
            continue
        name = "/".join(parts)
        try:
            data = json.loads(estimates.read_text(encoding="utf-8"))
            mean = data["mean"]
            point = float(mean["point_estimate"])
            interval = mean["confidence_interval"]
            lower = float(interval["lower_bound"])
            upper = float(interval["upper_bound"])
        except (OSError, KeyError, TypeError, ValueError, json.JSONDecodeError):
            continue
        results.append((name, point, lower, upper))
    return results


def render_table(results: list[tuple[str, float, float, float]]) -> str:
    """Render the markdown table for the collected results."""
    lines = ["| Benchmark | Time |", "| --- | --- |"]
    for name, point, lower, upper in results:
        lines.append(
            f"| `{name}` | {format_duration(point)} "
            f"({format_duration(lower)} to {format_duration(upper)}) |"
        )
    return "\n".join(lines)


def replace_section(markdown: str, table: str) -> str:
    """Replace the generated block between the benchmark markers."""
    start = markdown.find(START_MARKER)
    end = markdown.find(END_MARKER)
    if start == -1 or end == -1 or end < start:
        raise SystemExit("benchmark markers are missing or out of order")
    body_start = start + len(START_MARKER)
    return f"{markdown[:body_start]}\n{table}\n{markdown[end:]}"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--criterion",
        type=Path,
        default=Path("target/criterion"),
        help="Criterion output directory",
    )
    parser.add_argument("--baseline", default="new", help="Criterion baseline name")
    parser.add_argument(
        "--markdown",
        type=Path,
        help="Markdown file whose marked table block is replaced",
    )
    args = parser.parse_args()
    results = collect_results(args.criterion, args.baseline)
    if not results:
        raise SystemExit(f"no Criterion estimates found under {args.criterion}")
    table = render_table(results)
    if args.markdown is None:
        print(table)
        return 0
    markdown = args.markdown.read_text(encoding="utf-8")
    args.markdown.write_text(replace_section(markdown, table), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
