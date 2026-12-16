# 0003: Offer-only signed updates

- Status: Accepted
- Date: 2026-12-16

## Context

OccluView is installed on clinical workstations. An update mechanism must not
install code silently or trust a manifest delivered over the network without
authentication. Users must retain control over when an installer runs.

## Decision

Updates are offer-only. `occluview-update` fetches the manifest and detached
signature over HTTPS, verifies the manifest with the compiled-in minisign
public key, and exposes the offer to the UI. An installer is downloaded only
after an explicit user action, then verified by SHA-256 and its own minisign
signature before the operating system launches it.

## Consequences

- A compromised manifest host cannot trigger installation without a signature.
- The update check performs no background installation and can be disabled by
  setting or by the `OCCLUVIEW_NO_UPDATE_CHECK` environment variable.
- Rotating keys requires a new application release; `UPDATE_PUBKEYS` accepts
  multiple keys during a transition.
