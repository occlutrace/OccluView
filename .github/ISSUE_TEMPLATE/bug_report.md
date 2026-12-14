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
the version, the failing thread, the source location, the recent startup
stages, and the most recent log lines. Fields whose name is a known path field,
or whose value contains a path separator, are replaced with `<redacted>`; the
event message and the panic message are kept as written, so read the report
before you attach it.

- Windows: `%APPDATA%\OccluView\crashes\`
- Linux: `~/.local/state/OccluView/crashes/` (or `$XDG_STATE_HOME/OccluView/crashes/`)
- macOS: `~/Library/Application Support/OccluView/crashes/`
- Any platform, when the state directory cannot be created: the system
  temporary directory, under `OccluView/crashes/`

Do not attach scan files or other patient data to a public issue.

## Additional context
