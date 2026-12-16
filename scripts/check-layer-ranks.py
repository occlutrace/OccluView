#!/usr/bin/env python3
"""Fail when a workspace crate depends on a crate at the same or a higher rank.

Ranks live in [workspace.metadata.layer-ranks] in the root manifest. Every
workspace member must be ranked and every normal, dev, and build dependency
between members must point from a higher rank to a lower one.

Ranks are non-negative integers.

Exit status 2 means cargo metadata could not be run.

Run from the repository root.
"""

from __future__ import annotations

import json
import subprocess
import sys
from typing import Any


def check_ranks(metadata: dict[str, Any]) -> list[str]:
    """Return the layer-rank problems in cargo metadata, empty when ranks are sound."""
    ranks = (metadata.get("metadata") or {}).get("layer-ranks", {})
    if not isinstance(ranks, dict):
        return ["layer-ranks: must be a table of crate names to integer ranks"]
    members: set[str] = {package["name"] for package in metadata["packages"]}
    problems: list[str] = []
    for name in sorted(members - set(ranks)):
        problems.append(f"{name}: no layer rank")
    for name in sorted(set(ranks) - members):
        problems.append(f"{name}: rank for a crate that is not a workspace member")
    for name in sorted(ranks):
        rank = ranks[name]
        if type(rank) is not int or rank < 0:
            problems.append(f"{name}: layer rank must be a non-negative integer")
    valid_ranks = {name: rank for name, rank in ranks.items() if type(rank) is int and rank >= 0}
    for package in metadata["packages"]:
        dependent = package["name"]
        for dependency in package["dependencies"]:
            name = dependency["name"]
            if name not in valid_ranks or dependent not in valid_ranks:
                continue
            if valid_ranks[name] >= valid_ranks[dependent]:
                kind = dependency.get("kind") or "normal"
                problems.append(
                    f"{dependent} ({valid_ranks[dependent]}) depends on "
                    f"{name} ({valid_ranks[name]}, {kind})"
                )
    return problems


def main() -> int:
    """Check workspace layer ranks from cargo metadata and return the exit status."""
    try:
        result = subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"],
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        )
    except FileNotFoundError:
        print("layer ranks: cargo was not found on PATH", file=sys.stderr)
        return 2
    except subprocess.CalledProcessError as error:
        detail = error.stderr.strip()
        suffix = f": {detail}" if detail else ""
        message = f"layer ranks: cargo metadata failed with exit status {error.returncode}{suffix}"
        print(message, file=sys.stderr)
        return 2
    try:
        metadata = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        print(f"layer ranks: cargo metadata returned invalid JSON: {error}", file=sys.stderr)
        return 2
    problems = check_ranks(metadata)
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
