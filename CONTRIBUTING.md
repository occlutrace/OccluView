# Contributing

Small, focused changes are easiest to review.

## Verification

Pull requests run the checks in `.github/workflows/pr.yml`: formatting for the
workspace and the fuzz crate, clippy with all features, the workspace and doc
tests, documentation with warnings denied, the script tests, dependency policy,
and the layer-rank and root-module limit checks. The pull-request workflow also
runs clippy on Windows and macOS, collects coverage with `cargo-llvm-cov` and
uploads it to Codecov, checks Rust comment width and module docs, checks
commit message format and process narration, runs `typos`, checks documentation
links with `lychee`, and checks for unused dependencies with `cargo-machete`.

The same commands are available for a local verification run:

```bash
cargo fmt --all -- --check
cargo fmt --check --manifest-path fuzz/Cargo.toml
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
cargo deny --all-features check
python3 scripts/check-layer-ranks.py
python3 scripts/check-module-limits.py
python3 scripts/check-comment-hygiene.py
python3 scripts/check-test-layout.py
python3 scripts/check-ui-literals.py
git ls-files -z '*.sh' | xargs -0 shellcheck -S warning
python3 scripts/check-commit-messages.py
python3 scripts/check-changelog.py
cargo machete
ruff check scripts
ruff format --check scripts
mypy
typos
reuse lint
lychee --no-progress --accept 200,204,206,301,302,403,429 \
  './*.md' './docs/**/*.md' './crates/**/*.md'
```

Architecture decisions are recorded in [docs/adr/](docs/adr/README.md).

`scripts/check-commit-messages.py` checks the latest commit unless
`COMMIT_BASE_SHA` and `COMMIT_HEAD_SHA` name a commit range.

The benchmark suite uses Criterion and runs in release mode on a quiet machine:

```bash
cargo bench --workspace --all-features --locked --bench '*'
python3 scripts/render-benchmarks.py --markdown docs/benchmarks.md
```

Measured numbers and machine details live in [docs/benchmarks.md](docs/benchmarks.md).
The pull-request coverage job writes `lcov.info` and `coverage.json` artifacts
and uploads the same report to Codecov. The baseline is measured with
`cargo llvm-cov --workspace --lib --locked --lcov --output-path lcov.info`:
85.5% production line coverage (67,663 of 79,153 instrumented lines after the
`codecov.yml` test-path ignores). All-target coverage runs the integration
suites under instrumentation and exceeds the job timeout.
`codecov.yml` keeps the project status within 1% of the 85% target and requires
80% patch coverage within a 5% threshold.

The script tests run from the repository root and need no Rust toolchain:

```bash
python3 -m unittest discover -s scripts/tests -p 'test_*.py' -v
for test in scripts/tests/test-*.sh; do
  status=0
  bash "$test" || status=$?
  if [[ $status -ne 0 && $status -ne 77 ]]; then exit "$status"; fi
done
```
These cover Debian packaging, the third-party notice generator, the release
handoff, the shell-pin report, `test-linux.sh`, the private acceptance wrapper,
and package modes on Apple Silicon. A test whose prerequisites are missing exits
77 and counts as skipped.

The `Manual verification` GitHub Actions workflow is started on demand. It is
not a pull-request or release gate and adds Windows and macOS checks, parser
fuzz smoke tests, and package builds. The minimum supported Rust version is
`rust-version` in `Cargo.toml`; `rust-toolchain.toml` pins the matching
toolchain.

Headless render tests need a usable adapter: Lavapipe on Linux, WARP on Windows,
and Metal on the macOS lane. A lane without one reports a skip unless it sets
`OCCLUVIEW_REQUIRE_GPU_TESTS` to a value other than `0`, as described under
Tests.

## Workspace

The workspace contains these crates:

- `occluview-geometry`: Shared geometry constants, pure math, and triangle-surface queries; a leaf importing no other workspace crate.
- `occluview-i18n`: Fluent catalogs and locale resolution shared by the app and the shell.
- `occluview-update`: Signed update-manifest checks; the only crate carrying HTTP and signature verification.
- `occluview-sculpt`: Surface sculpting kernel with a default-on `parallel` feature.
- `occluview-core`: Pure data model: math, units, mesh, scene and camera, with no I/O, GPU or platform code.
- `occluview-mesh-edit`: Product-neutral mesh-editing kernel plus the adapter to core meshes; the `robust` module owns the optional native CSG fallback (feature `robust-csg`).
- `occluview-align`: Scan registration and signed deviation metrology.
- `occluview-contact`: Occlusal contact metrology and contact color laws.
- `occluview-ui`: Shared egui presentation primitives, theme tokens, icons, locale runtime, and presentation settings.
- `occluview-tools`: Tool controllers, overlays, viewers, and platform integration used by the desktop app.
- `occluview-formats`: Import and export readers and writers for the supported scan formats.
- `occluview-render`: wgpu renderer for the live viewer and the offscreen thumbnail path.
- `occluview-thumbnail`: Platform-neutral thumbnail loading, rendering and fallback.
- `occluview-shell`: Windows COM shell extension: Explorer thumbnails and the preview pane.
- `occluview-app`: Desktop viewer binary (`occluview`), built with egui and wgpu; app composition, workspace state, startup, and app-level panels.
- `occluview-cli`: Headless CLI (`occluview-cli`): renders PNG thumbnails, converts formats, closes holes, and reports mesh statistics.

New crate names follow `occluview-<noun>` and avoid role suffixes; do not add
`-kernel`, `-math`, `-core`, `-index`, `-csg`, `-query`, or `-session`. The
existing `occluview-core` keeps its name.
An optional part of a crate belongs in a module behind a Cargo feature, not in a new crate.
A new crate needs a reason and an entry in the workspace list above. The prose
list is kept in sync by hand; `scripts/check-layer-ranks.py`, run by the
pull-request and manual workflows, fails when a workspace member has no rank or
when a member depends on a crate at the same or a higher rank.

## Repository hygiene

Keep process material outside the repository. Do not commit working notes,
plans, review logs, generated reports, or configuration for a personal
workflow. Add a file only when it is product documentation or an explicit
build, release, security, or contribution contract.

Comments and doc comments describe current behavior: an invariant, ownership
rule, format contract, or reproducible measurement. Do not use them as a work
diary or to preserve review history, speculation, obsolete behavior, or
unverified performance claims. The pull request diff must be checked for these
artifacts; formatting, tests, and CI do not enforce this rule.

## Comments

A comment states a contract the code cannot show: units, sign, ordering,
ownership, or a failure that is not visible at the call site.

```rust
// Contact strip first, so scene tools see its consumed presses.
// A click the axis gizmo snapped on never doubles as a measure anchor.
// Normals transform by the inverse transpose; a placement may carry scale.
// Area stays in mm²; depth follows the operator's unit preference.
```

Do not restate the next statement, narrate a change, or argue for a design.

## Unsafe code

Most crates are `#![forbid(unsafe_code)]`. A crate with an FFI boundary uses
`#![deny(unsafe_code)]` and relaxes the lint only in the boundary module or
function, with a comment naming that boundary; `occluview-shell` denies unsafe
code at the crate root outside tests and re-enables it in its COM, registration,
and diagnostic-log modules; `occluview-thumbnail` denies it in its library.
Every `unsafe` block must carry a `SAFETY:` comment that states the invariant
that makes the call sound. Treat these as review requirements; the current
workspace does not automatically check every crate gate or `SAFETY:` comment.

## Logging

Tracing events feed the operator's console and the in-memory ring buffer that a
crash report writes under `crashes/`. That ring is attached to public issues and
support bundles, so every recorded event is treated as public.

Choose the lowest level that fits:

- `error!`: the operation failed and someone has to act. One event per failure,
  naming the operation that failed.
- `warn!`: the operation continued with a degraded result, or an optional
  channel (a dialog, a notification, an icon) was unavailable.
- `info!`: a state transition that reconstructs a session: startup, scene load,
  diagnostics. Not a per-frame or per-item event.
- `debug!`: development detail behind `RUST_LOG`. It still reaches the ring, so
  the rules below apply.
- `trace!`: unused; prefer `debug!`.

Forbidden fields. Never log a scan path, an export path, a patient name, or any
other case identifier, whether as an event field or inside the message. A scan
path is never a log field: record the shape of the session instead: a file
count, a format extension, or a `path_count`, never the location. An error
logged with `%error` must already be scrubbed of such paths by its constructor.
`CrashLogLayer` redacts event fields whose name is a known path field or whose
rendered value contains a path separator; it does not scan the message text, so
a message must never contain a scan path. The mask is a backstop, not permission
to log the value.

Subscribers live in the binaries. A library crate that does not already depend
on `tracing` must not add it to emit a breadcrumb; return a value or an error
and let the calling binary decide whether the outcome deserves a line.

## Errors

A fallible operation returns a typed error enum owned by the crate that first
names the failure; a caller that only forwards it returns the same type instead
of re-wrapping it. Application code carries the failure as `anyhow::Error` and
downcasts to the typed enum at the UI boundary, where the operator-facing
sentence is produced. Messages that reach the operator name what failed. Where
the operator has a next step, the message names it. They never name an internal
crate, module, or variant identifier, and never a local file path or a case
identifier. A local source path belongs in the caller's `anyhow` context, not in
the enum; a rejected archive entry or a request URL may be named where it
explains the failure. Where a public error enum has a message test, it constructs
every variant and asserts its rendered message is non-empty and free of internal
crate names; keep those lists complete when a variant is added.

## Tests

For behavior changes, add or update tests. Prefer behavioral assertions over
source-text checks. Keep performance thresholds tied to a reproducible
measurement.

The opt-in private acceptance harness lives under
`crates/occluview-align/tests/` (`private_acceptance/main.rs` and its
`private-acceptance.md` contract) and runs through
`scripts/validate-private-acceptance.sh` against a maintainer-supplied manifest
and private corpus outside the public repository. Public CI has no corpus or
manifest, so the acceptance test is marked `#[ignore]` and is skipped by
ordinary `cargo test` runs, while the manifest, path, and receipt validation
tests in the same target still run. Supplying `OCCLUVIEW_PRIVATE_MANIFEST` and
`OCCLUVIEW_PRIVATE_CORPUS` to the script is the only way the acceptance test
executes.

GPU tests that cannot run report `SKIPPED (<reason>): <test name>` on stderr and
return; a missing adapter uses the reason `no GPU adapter`. Setting
`OCCLUVIEW_REQUIRE_GPU_TESTS` to any value other than `0` makes the shared test
helper panic instead, so a CI lane that promises GPU coverage cannot pass
vacuously.

`scripts/test-linux.sh` runs `cargo test` with the Lavapipe ICD and
`OCCLUVIEW_REQUIRE_GPU_TESTS=1`; pass cargo arguments after the script name, for
example `scripts/test-linux.sh -p occluview-render --lib`. `OCCLUVIEW_VK_ICD`
selects another ICD file and `OCCLUVIEW_HEAVY_WRAPPER` runs the command through
a local scheduler that must forward Cargo's exit status.

The workspace test list is the baseline. Refresh it before deleting or
adding a large group of tests:

```bash
cargo test --workspace --all-targets --locked -- --list
```

Keep tests that prove observable geometry, state transitions, worker ordering,
render output, packaging, or a reproducible performance budget. A small
source-contract test is acceptable only when the runtime path is unavailable
to the test harness and the assertion protects a concrete operator or release
contract; it must inspect a narrow seam and fail closed if that seam moves.
Remove cosmetic wording pins, deleted-feature negative checks, and tests that
only duplicate the implementation's current string layout. Report-only
inventory counts are preferred to arbitrary repository-wide test caps.

## Commits

Use conventional commits (`fix(scope): ...`) with an imperative subject. Keep
each commit focused and describe the engineering reason for the change. Keep
comments and commit bodies factual: explain an invariant, boundary, or user
visible contract, and omit process narration, filler, and claims not backed by
the implementation or its checks.

## Releases

Bump the workspace version and tag `vX.Y.Z`. Add the same version, newest
first, to the `<releases>` list in
`install/linux/ai.occlutrace.OccluView.metainfo.xml`; `install/linux/check-deb.sh`
checks that the newest entry matches the package version. The `Package` workflow
builds and signs the distributable packages and publishes a short download
list. The `Manual verification` workflow is separate from packaging and is not
a release gate. Signing-key rotation is described in `SECURITY.md`.

Every crate is `publish = false`, so the workspace carries no semver obligation
to crates.io. The one compatibility-committed artifact is the update feed:
installed copies fetch `latest.json` from the latest release and verify it
against the key compiled into the binary, so the manifest's field names and
platform keys are a stable contract. Add a field when a release needs one
(older clients ignore what they do not know), but do not rename, remove, or
repurpose one without bumping the `schema` the reader checks.
`scripts/write-latest-json.py` writes the manifest and must agree with the
platform keys in `crates/occluview-update`. The installers it names are the
Windows MSI, the Linux `.deb`, and, when the release includes one, the notarized
macOS `.pkg`.

Regenerate a lockfile in the same commit as any manifest change it resolves:
`Cargo.lock` for the workspace and `fuzz/Cargo.lock` for the fuzz crate. The
package and verification workflows build with `--locked`, so a manifest edit
committed with a stale lockfile stops the build instead of silently
re-resolving it, and neither lockfile drifts from the manifests it reads.

Alignment quality needs review on real scans in the application. A successful
package build does not establish clinical accuracy or operator acceptance.
Patient scans stay out of the public repository.

Every change to published runtime bytes requires a new patch version and tag;
published releases are not replaced in place. The `Package` workflow runs for a
tag push or a manual run started from that tag, and requires the tag to point at
the exact source commit being packaged. It stages and checks the release assets
as an unpublished draft before publishing. A failed upload remains a draft
until that same source can be retried. A published release that lacks its macOS
packages gets them from a manual run with `include_macos` on the same tag; its
Windows and Linux installers are kept as published.

The MSI builds `occluview_shell.dll` from the revision in
`install/shell-pin.json` while the viewer builds from the tagged tree. Explorer
loads this DLL in its own process, so the pin must name a revision exercised through
thumbnails, interactive preview, file association, and uninstall on Windows.
`scripts/report-shell-pin.sh` records that revision and any linked-crate changes
in `dist/occluview-shell-revision.json`. Move the pin when a new shell revision
has been reviewed and used in Explorer; include parser, rendering, and COM
fixes rather than leaving them behind in the viewer.
