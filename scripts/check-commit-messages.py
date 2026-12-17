#!/usr/bin/env python3
"""Check commit messages for Conventional Commits headers and process narration.

In a pull request, COMMIT_BASE_SHA and COMMIT_HEAD_SHA select the commit range.
Without them the latest commit is checked.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

TYPES = {
    "feat",
    "fix",
    "docs",
    "test",
    "refactor",
    "perf",
    "build",
    "ci",
    "chore",
    "style",
    "revert",
}
SUBJECT = re.compile(r"^(?P<type>[a-z]+)(?:\([a-z0-9._/-]+\))?!?: .+$")
FORBIDDEN = re.compile(
    r"(?:\bround\s+\d+\b|\bbatch\b|\bp8\.|\baudit(?:s|ed|ing)?\b|\bfindings?\b)",
    re.IGNORECASE,
)


def violations(message: str) -> list[str]:
    problems: list[str] = []
    lines = message.strip().splitlines()
    subject = lines[0] if lines else ""
    match = SUBJECT.match(subject)
    if match is None:
        problems.append(f"subject is not Conventional Commits: {subject!r}")
    elif match.group("type") not in TYPES:
        problems.append(f"unknown commit type {match.group('type')!r}: {subject!r}")
    forbidden = FORBIDDEN.search(message)
    if forbidden is not None:
        problems.append(f"forbidden process word {forbidden.group(0)!r}: {subject!r}")
    return problems


def revisions_from_environment() -> list[str]:
    base = os.environ.get("COMMIT_BASE_SHA", "")
    head = os.environ.get("COMMIT_HEAD_SHA", "")
    if base and head:
        return [f"{base}..{head}"]
    if base or head:
        raise SystemExit("COMMIT_BASE_SHA and COMMIT_HEAD_SHA must be set together")
    return ["-1", "HEAD"]


def commit_messages(revisions: list[str] | None = None) -> list[str]:
    if revisions is None:
        revisions = revisions_from_environment()
    result = subprocess.run(
        ["git", "log", "-z", "--format=%B", *revisions],
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return [message for message in result.stdout.split("\0") if message.strip()]


def main() -> int:
    problems: list[str] = []
    for message in commit_messages():
        problems.extend(violations(message))
    for problem in problems:
        print(problem, file=sys.stderr)
    if problems:
        print(f"{len(problems)} commit message violation(s)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
