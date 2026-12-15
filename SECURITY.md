# Security

Please report security issues privately: **security@occlutrace.ai**.

Useful reports include:

- a minimal synthetic scan or the exact steps that reproduce the issue;
- the expected and actual behavior;
- the affected version or commit.

Do not attach patient scans, case numbers, or other patient data. Reproduce with a synthetic or de-identified file when the defect needs an input.

Please do not open a public GitHub issue for a suspected vulnerability.

OccluView parses untrusted local files and has a Windows thumbnail provider, so
parser crashes, thumbnail hangs, installer problems, and dependency
vulnerabilities are all in scope.

## Network behavior

The only outbound traffic is the update check. At startup, when the
`Check automatically at startup` setting is enabled (the default), the viewer
fetches `latest.json` and its detached minisign signature from this repository's
releases, to decide whether to offer an update. Those are two HTTPS fetches;
nothing else is sent. The manifest is verified against the public key compiled
into the binary before any download is offered; [`occluview.pub`](occluview.pub)
publishes the same key, and a test fails if they differ. Requests are HTTPS
only, follow at most five redirect hops without accepting a plain-HTTP hop, and
have a timeout and a byte cap. If the operator accepts, one further fetch
downloads the installer, which is checked against the manifest's SHA-256 and its
own signature before the OS receives it. On macOS, the verified `.pkg` is opened
with LaunchServices; Installer presents the package and the operator authorizes
changes to `/Applications`. OccluView never requests elevation itself; the OS
installer prompts the operator for any elevation the install needs. The update
check keeps a dismissed-version marker and the downloaded installer under the
state directory.

Set `OCCLUVIEW_NO_UPDATE_CHECK` (any value) to disable the check entirely.
`occluview-update` is the only crate with an HTTP client; nothing else in the
workspace reaches the network. The single-instance handshake uses a local Unix
socket on Linux, a named pipe on Windows, and a kernel-managed file lock plus
local state-directory handoff on macOS; it never leaves the machine.

## Local state

The viewer writes one state directory: `%APPDATA%\OccluView\` on Windows
(falling back to `%LOCALAPPDATA%\OccluView\` when `APPDATA` is unset or not
absolute), `$XDG_STATE_HOME/OccluView/` (falling back to
`~/.local/state/OccluView/` when `XDG_STATE_HOME` is unset or not absolute) on
Linux, or `~/Library/Application Support/OccluView/` on macOS. It contains
`settings.json` (preferences and the optional last export directory),
`ui-language-preference.json` (manual UI language choice), recent-file paths,
crash reports, the startup journal, the skipped-update marker, downloaded
installers, and short-lived hand-off files. Crash reports deliberately omit scan
paths. When the state directory cannot be created, crash reports and the startup
journal fall back to the system temporary directory.

## Signing keys

Release secrets are stored only in the release system, never in this
repository. To rotate the update key, first ship a release that trusts the new
public key, then sign subsequent releases with the new private key. Remove the
old key only after installed versions can verify the replacement.

## macOS distribution gate

A tag push to the Package workflow builds the Windows and Linux packages; the
Apple Silicon `.app`, `.dmg`, and `.pkg` are built by a release manual run from
that tag with `include_macos` enabled. A macOS asset is published, and
advertised by the update manifest, only when the build was signed with
Developer ID Application (app and disk image) and Developer ID Installer
(package), notarized, and stapled; the update assets still carry minisign
signatures like every other platform. The signing step runs when all of these
release secrets are set, and refuses a partial set:

- `OCCLUVIEW_MACOS_APP_P12_BASE64` and `OCCLUVIEW_MACOS_INSTALLER_P12_BASE64`:
  the two Developer ID certificates with their private keys, as base64 PKCS#12;
- `OCCLUVIEW_MACOS_P12_PASSWORD`: the password of both files;
- `OCCLUVIEW_MACOS_APP_IDENTITY` and `OCCLUVIEW_MACOS_INSTALLER_IDENTITY`: the
  signing identity names, e.g. `Developer ID Application: <name> (<team>)`;
- `OCCLUVIEW_NOTARY_KEY_P8_BASE64`, `OCCLUVIEW_NOTARY_KEY_ID`, and
  `OCCLUVIEW_NOTARY_ISSUER`: an App Store Connect API key for `notarytool`.

Without them the packages stay unsigned workflow artifacts and the release
carries no macOS asset. No Apple signing credentials are stored in this
repository.

## Verifying a release

Installers, portable runtime archives and the verification bundle have SHA-256
checksums and minisign signatures published alongside them. The signed update
manifest embeds the installer hashes and signatures used by installed clients.
The verification bundle carries the public key, package checksums and signatures,
and CycloneDX SBOMs. Releases also carry GitHub build provenance; a signature
or checksum sidecar does not itself require another signature sidecar.

## Supported versions

Only the latest tagged release is supported with security fixes.

## Disclosure process

- Reports are acknowledged within 5 business days.
- We aim to provide a fix or mitigation within 90 days and to coordinate disclosure with the reporter.
- Please allow us time to prepare a release before public disclosure.

## Severity model

We triage by impact on confidentiality, integrity, and availability, with
priority for Explorer thumbnail/preview (automatic file handling) and installer
trust boundaries. Dependency advisories are tracked via `cargo deny`.

## Safe harbor

Good-faith security research against this repository is welcomed. Do not exfiltrate data, disrupt services, or violate applicable law.
