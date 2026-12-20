#!/usr/bin/env python3
"""Require CHANGELOG.md when a pull request has feat/fix commits touching crates/.

COMMIT_BASE_SHA and COMMIT_HEAD_SHA select the commit range in CI. Without
them the latest commit is checked.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

SUBJECT = re.compile(r"^(?P<type>[a-z]+)(?:\([a-z0-9._/-]+\))?!?: .+$")
CHANGELOG = "CHANGELOG.md"


def revisions_from_environment() -> list[str]:
    base = os.environ.get("COMMIT_BASE_SHA", "")
    head = os.environ.get("COMMIT_HEAD_SHA", "")
    if base and head:
        return [f"{base}..{head}"]
    if base or head:
        raise SystemExit("COMMIT_BASE_SHA and COMMIT_HEAD_SHA must be set together")
    return ["-1", "HEAD"]


def commit_records(revisions: list[str]) -> list[tuple[str, str, list[str]]]:
    result = subprocess.run(
        ["git", "log", "--format=%H%x1f%s%x1e", *revisions],
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    records: list[tuple[str, str, list[str]]] = []
    for raw_entry in result.stdout.split("\x1e"):
        entry = raw_entry.strip()
        if not entry:
            continue
        sha, subject = entry.split("\x1f", 1)
        changed = subprocess.run(
            ["git", "diff-tree", "--root", "--no-commit-id", "--name-only", "-r", sha],
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        ).stdout.splitlines()
        records.append((sha, subject, changed))
    return records


def changelog_has_added_entry() -> bool:
    base = os.environ.get("COMMIT_BASE_SHA", "")
    head = os.environ.get("COMMIT_HEAD_SHA", "")
    if base and head:
        command = ["git", "diff", "--unified=0", f"{base}...{head}", "--", CHANGELOG]
    else:
        command = ["git", "show", "--format=", "--unified=0", "HEAD", "--", CHANGELOG]
    result = subprocess.run(
        command,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return any(
        line.startswith("+") and not line.startswith("+++") and line[1:].strip()
        for line in result.stdout.splitlines()
    )


def violations(
    records: list[tuple[str, str, list[str]]],
    changelog_added: bool | None = None,
) -> list[str]:
    touches_changelog = (
        changelog_added
        if changelog_added is not None
        else any(CHANGELOG in files for _, _, files in records)
    )
    crates_feature = [
        (sha, subject)
        for sha, subject, files in records
        if any(path.startswith("crates/") for path in files)
        and (match := SUBJECT.match(subject))
        and match.group("type") in {"feat", "fix"}
    ]
    if crates_feature and not touches_changelog:
        return [
            f"{sha[:12]} {subject}: feat/fix changes under crates/ require {CHANGELOG}"
            for sha, subject in crates_feature
        ]
    return []


def main() -> int:
    revisions = revisions_from_environment()
    problems = violations(
        commit_records(revisions),
        changelog_added=changelog_has_added_entry(),
    )
    for problem in problems:
        print(problem, file=sys.stderr)
    if problems:
        print(f"{len(problems)} changelog policy violation(s)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
