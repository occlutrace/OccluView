#!/usr/bin/env python3
"""Fail when a workspace crate depends on a crate at the same or a higher rank.

Ranks live in [workspace.metadata.layer-ranks] in the root manifest. Every
workspace member must be ranked and every normal, dev, and build dependency
between members must point from a higher rank to a lower one.

Run from the repository root.
"""
import json
import subprocess
import sys

metadata = json.loads(
    subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
)
ranks = (metadata.get("metadata") or {}).get("layer-ranks", {})
members = {package["name"] for package in metadata["packages"]}
problems = []
for name in sorted(members - set(ranks)):
    problems.append(f"{name}: no layer rank")
for name in sorted(set(ranks) - members):
    problems.append(f"{name}: rank for a crate that is not a workspace member")
for package in metadata["packages"]:
    dependent = package["name"]
    for dependency in package["dependencies"]:
        name = dependency["name"]
        if name not in ranks or dependent not in ranks:
            continue
        if ranks[name] >= ranks[dependent]:
            kind = dependency.get("kind") or "normal"
            problems.append(
                f"{dependent} ({ranks[dependent]}) depends on {name} ({ranks[name]}, {kind})"
            )
for problem in problems:
    print(problem, file=sys.stderr)
sys.exit(1 if problems else 0)
