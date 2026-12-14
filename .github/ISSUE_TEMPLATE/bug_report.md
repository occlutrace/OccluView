---
name: Bug report
about: Report a reproducible problem
labels: bug
---

## Description

## Steps to reproduce

1.
2.

## Expected behavior

## Environment

- OccluView version:
- OS:

## Crash report

If the viewer closes unexpectedly, it writes a report when it can. It records
the version, the failing thread, the source location, and the most recent log
lines. Log fields whose name or value looks like a file path are redacted; the
panic message itself is kept verbatim, so read the report before you attach it.

- Windows: `%APPDATA%\OccluView\crashes\`
- Linux: `~/.local/state/OccluView/crashes/` (or `$XDG_STATE_HOME/OccluView/crashes/`)
- macOS: `~/Library/Application Support/OccluView/crashes/`

Do not attach scan files or other patient data to a public issue.

## Additional context
