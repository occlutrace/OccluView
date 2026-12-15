OccluView Shell Diagnostics

This non-release package is for developer support, not a normal installer.

1. As the affected Windows user, run Enable-PreviewDiagnostics.ps1. It needs no admin rights.
2. Reproduce the Preview Pane or thumbnail problem.
3. Run Collect-PreviewDiagnostics.ps1 -DestinationDirectory ([Environment]::GetFolderPath('Desktop')).
Run both scripts from PowerShell with -ExecutionPolicy Bypass when the default policy blocks local scripts, for example: powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\Collect-PreviewDiagnostics.ps1 -DestinationDirectory <dir>.

The collected archive contains the shell event log (shell-events.jsonl), the legacy
preview-failures.jsonl when present, and the Shell registration entries for OccluView's
CLSIDs and for the thumbnail and preview handlers of the five supported extensions. The
current event log has fixed fields: no scan file name or path, mesh data, raw error text,
GPU driver details, or memory dumps. A legacy log is copied unchanged.

To stop logging, delete ShellEventLogEnabled and PreviewFailureLogEnabled under
HKCU\Software\OccluTrace\OccluView\Diagnostics.
