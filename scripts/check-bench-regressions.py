#!/usr/bin/env python3
"""Track repeated Criterion benchmark regressions across nightly runs.

Reads two ``critcmp --export`` baseline JSON files, compares the mean point
estimate of every benchmark, and keeps a per-benchmark streak in a state file.
Exits 1 when a benchmark regresses by more than the threshold for at least
``--min-streak`` consecutive runs.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

REPEAT_LIMIT = 3


def load_means(path: Path) -> dict[str, float]:
    """Read benchmark name to mean point estimate from a critcmp export."""
    data = json.loads(path.read_text(encoding="utf-8"))
    benchmarks = data.get("benchmarks", {})
    means: dict[str, float] = {}
    if not isinstance(benchmarks, dict):
        return means
    for name, entry in benchmarks.items():
        if not isinstance(entry, dict):
            continue
        estimates = entry.get("criterion_estimates_v1", entry.get("estimates"))
        if not isinstance(estimates, dict):
            continue
        mean = estimates.get("mean")
        if not isinstance(mean, dict):
            continue
        point = mean.get("point_estimate")
        if isinstance(point, (int, float)):
            means[name] = float(point)
    return means


def load_streaks(path: Path) -> dict[str, int]:
    """Read the previous streak map; a missing or malformed file is empty."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {}
    streaks = data.get("streaks") if isinstance(data, dict) else None
    if not isinstance(streaks, dict):
        return {}
    return {
        name: int(count)
        for name, count in streaks.items()
        if isinstance(name, str) and isinstance(count, int)
    }


def update(
    previous: dict[str, float],
    current: dict[str, float],
    streaks: dict[str, int],
    threshold_percent: float,
    min_streak: int = REPEAT_LIMIT,
) -> tuple[dict[str, int], list[str], list[str]]:
    """Return updated streaks, all regressions, and those past the limit."""
    updated: dict[str, int] = {}
    regressions: list[str] = []
    repeated: list[str] = []
    factor = 1.0 + threshold_percent / 100.0
    for name in sorted(set(previous) & set(current)):
        before = previous[name]
        after = current[name]
        if before <= 0.0:
            continue
        change = (after - before) / before * 100.0
        if after > before * factor:
            streak = streaks.get(name, 0) + 1
            updated[name] = streak
            regressions.append(f"{name}: {change:+.1f}% (streak {streak})")
            if streak >= min_streak:
                repeated.append(name)
    return updated, regressions, repeated


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--previous", type=Path, required=True)
    parser.add_argument("--current", type=Path, required=True)
    parser.add_argument("--state", type=Path, required=True)
    parser.add_argument(
        "--status-file",
        type=Path,
        help="write 'clean' when no benchmark regressed, else 'regressed'",
    )
    parser.add_argument("--threshold", type=float, default=10.0)
    parser.add_argument("--min-streak", type=int, default=REPEAT_LIMIT)
    args = parser.parse_args()

    previous = load_means(args.previous)
    current = load_means(args.current)
    streaks = load_streaks(args.state)
    updated, regressions, _repeated = update(
        previous, current, streaks, args.threshold, args.min_streak
    )
    args.state.parent.mkdir(parents=True, exist_ok=True)
    args.state.write_text(
        json.dumps({"streaks": updated}, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    if args.status_file is not None:
        args.status_file.parent.mkdir(parents=True, exist_ok=True)
        status = "regressed" if regressions else "clean"
        args.status_file.write_text(f"{status}\n", encoding="utf-8")
    for line in regressions:
        print(line)
    repeated = [name for name, count in updated.items() if count >= args.min_streak]
    if repeated:
        print("Repeated benchmark regressions: " + ", ".join(repeated))
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
