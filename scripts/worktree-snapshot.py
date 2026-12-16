#!/usr/bin/env python3
"""Print "<clean|dirty> <sha256>" over the tracked diff, the contents of
untracked non-ignored files and symlink text of the worktree.

Exits 1 with "source snapshot is unavailable or changed; no receipt was
written" when an entry changes while it is read.
"""

from __future__ import annotations

import hashlib
import os
import stat
import subprocess


def git(*arguments: str) -> bytes:
    """Return the stdout of a git command; a failure ends the snapshot."""
    environment = os.environ.copy()
    environment["GIT_CONFIG_GLOBAL"] = os.devnull
    environment["GIT_CONFIG_SYSTEM"] = os.devnull
    try:
        return subprocess.run(
            ["git", *arguments],
            check=True,
            env=environment,
            capture_output=True,
        ).stdout
    except (OSError, subprocess.CalledProcessError):
        raise SystemExit(
            "source snapshot is unavailable or changed; no receipt was written"
        ) from None


top = git("rev-parse", "--show-toplevel").removesuffix(b"\n")
diff = git("diff", "--binary", "--no-ext-diff", "--no-textconv", "HEAD")
status = git("status", "--porcelain=v1", "--untracked-files=all")
untracked = git(
    "ls-files", "--others", "--full-name", "--exclude-standard", "-z", "--", ":/"
).split(b"\0")
digest = hashlib.sha256()
digest.update(b"occluview-worktree-diff-v2\0")
digest.update(len(diff).to_bytes(8, "big"))
digest.update(diff)


def identity(metadata: os.stat_result) -> tuple[int, int, int, int, int, int]:
    return (
        metadata.st_dev,
        metadata.st_ino,
        metadata.st_mode,
        metadata.st_size,
        metadata.st_mtime_ns,
        metadata.st_ctime_ns,
    )


try:
    for raw_path in sorted(path for path in untracked if path):
        path = os.path.join(top, raw_path)
        before = os.lstat(path)
        digest.update(len(raw_path).to_bytes(8, "big"))
        digest.update(raw_path)
        if stat.S_ISLNK(before.st_mode):
            # Git retains the link text, not the contents of its destination.
            content = os.readlink(path)
            digest.update(b"L")
            digest.update(len(content).to_bytes(8, "big"))
            digest.update(content)
        elif stat.S_ISREG(before.st_mode):
            flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
            with os.fdopen(os.open(path, flags), "rb") as source:
                if identity(os.fstat(source.fileno())) != identity(before):
                    raise ValueError
                digest.update(b"F")
                digest.update(before.st_size.to_bytes(8, "big"))
                read_size = 0
                while chunk := source.read(1024 * 1024):
                    read_size += len(chunk)
                    if read_size > before.st_size:
                        raise ValueError
                    digest.update(chunk)
                if read_size != before.st_size or identity(os.fstat(source.fileno())) != identity(
                    before
                ):
                    raise ValueError
        else:
            raise ValueError
        if identity(os.lstat(path)) != identity(before):
            raise ValueError
except (OSError, ValueError, OverflowError):
    raise SystemExit("source snapshot is unavailable or changed; no receipt was written") from None
print(("clean" if not status else "dirty") + " " + digest.hexdigest())
