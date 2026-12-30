# Architecture

OccluView is a Rust workspace with a desktop viewer (`occluview`), a Windows COM
shell extension, and a headless CLI. Each concern has one crate, and the app
composes them. `Cargo.toml` holds the members, the shared dependency versions,
the shipped profiles, and the `[workspace.metadata.layer-ranks]` table.

## Crate map

| Crate | Rank | Role |
| --- | --- | --- |
| `occluview-geometry` | 0 | Geometry constants, vector and triangle math, nearest-surface queries over triangle soups, and sculpt tip falloffs. Imports no workspace crate. |
| `occluview-i18n` | 0 | Fluent catalogs and locale resolution shared by the viewer and the shell. Imports no workspace crate. |
| `occluview-update` | 0 | Signed, offer-only update checks. The only crate with an HTTP client. Imports no workspace crate. |
| `occluview-sculpt` | 1 | Surface sculpting kernel: brush sessions, fairing, and undo state over caller-supplied welded meshes. |
| `occluview-core` | 1 | Pure data model: units, bounding boxes, mesh, scene, camera, and errors. No I/O, GPU, or platform code. |
| `occluview-mesh-edit` | 2 | Product-neutral mesh editing kernels plus the adapter to core meshes: selection, repair, holes, bridge split, section, and repair pipeline. |
| `occluview-contact` | 2 | Occlusal contact measurement and visualization: gap and penetration depth per vertex, color law, and readouts. |
| `occluview-formats` | 3 | Readers and writers for the supported scan formats, dispatch, unit interpretation, and import memory accounting. |
| `occluview-render` | 3 | wgpu renderer for the live viewport, the shell preview pane, and the offscreen thumbnail path. |
| `occluview-thumbnail` | 4 | Platform-neutral thumbnail loading, rendering, caching, and placeholder fallback. |
| `occluview-align` | 4 | Scan-to-scan registration and signed deviation metrology. |
| `occluview-ui` | 4 | Shared egui presentation primitives, theme tokens, icon assets, locale runtime, and presentation settings. |
| `occluview-tools` | 5 | Tool controllers, overlays, viewers, and platform integration consumed by the desktop app. |
| `occluview-shell` | 5 | Windows COM shell extension: thumbnail provider and preview handler. |
| `occluview-app` | 6 | Desktop viewer library and the `occluview` binary; owns app composition, workspace state, and startup. |
| `occluview-cli` | 5 | Headless `occluview-cli` helper. |

## Dependency direction

Dependencies point down the ranks. `occluview-geometry`, `occluview-i18n`, and
`occluview-update` are leaves; none of them depends on another workspace crate.

`occluview-sculpt` and `occluview-core` depend only on `occluview-geometry`.
`occluview-mesh-edit` depends on core and geometry. `occluview-align` depends
on geometry; `occluview-contact` depends on geometry and i18n; the formats
entry in align's manifest is a dev-dependency. `occluview-formats` depends on
core, and `occluview-render` depends on core and geometry; contact is a
dev-dependency.
`occluview-thumbnail` depends on core, formats, and render. `occluview-shell`
depends on core, render, formats, i18n, thumbnail, and geometry. `occluview-ui`
depends on core, formats, and i18n. `occluview-tools` depends on `occluview-ui`
and the align, contact, sculpt, core, mesh-edit, formats, render, update, and
geometry crates. `occluview-app` depends on `occluview-tools`, `occluview-ui`,
and the kernels it composes directly. `occluview-cli` depends on core,
mesh-edit, formats, render, and thumbnail.

The ranks are enforced by `scripts/check-layer-ranks.py`, which reads
`cargo metadata` in the pull-request and manual-verification workflows.
The twelve-root-module limit is enforced by `scripts/check-module-limits.py`.
`occluview-shell` builds a COM DLL and is Windows-only. It is absent from
`default-members`, so `cargo check` and `cargo test` without `--workspace` skip
it; use `--workspace` to cover every crate.

`occluview-app` owns the desktop shell: composition, workspace state, startup,
and app-level panels, with at most 12 root modules. Shared presentation
primitives and localized text live in `occluview-ui`; tool controllers,
overlays, viewers, and platform integration live in `occluview-tools`. Each
desktop crate stays within 12 root modules and 50,000 production source lines.

## Terminology

An **operator** is the clinician or dental technician using OccluView. The
code and messages use that term for the person making decisions about a scan;
**user** is reserved for OS, filesystem, and external API references. A **scan**
is one imported mesh file; a **layer** is a placed scene item; a **tool** is an
armed interaction or panel that edits or measures scene layers.

## Data model and state

`occluview-core` owns the data model. All lengths are millimeters and the world
frame is right-handed with +Y up. `Mesh` holds vertices (position, normal,
color, UV), triangle indices, an optional texture, cached bounds and principal
frame, and the BVH. `Scene` holds placed `SceneMesh` layers with
their materials, transforms, and display state; `SceneMeshId` identifies a layer
across operations. `units` maps source coordinates to millimeters through
`Millimeters`, `SourceUnit`, and `UnitInterpretation`. `camera` holds the orbit
camera, framing presets, and pointer and scroll mapping. Production code in the
crate performs no I/O.

`occluview-app` owns the runtime state. `OccluViewApp` holds the workspace, the
load coordinator, the UI state, persistence, and platform handles.
`WorkspaceState` owns the scenes (`SceneSession` values), the shared bounded
history handle, the layout, the input arbiter, the command queue, and drag
state. `DocumentState` is scene-local: it holds `Arc<Scene>` as the only content
handle, the current file paths, the `EditModeController` for selection and undo,
and a content revision counter. `RenderState` holds the camera, live viewport,
offscreen renderer, prepared scenes, caches, and invalidation cursors.
`ToolState` holds sculpt, align, contact, cut, bridge-split, measure, and
mesh-editor state. `UiState` holds the egui context, the locale manager, and
dialogs.

`SceneContext` is the borrowed view passed to scene operations. For one scene
it borrows the document, render state, tool state, scene UI state, app UI
state, persistence, platform state, load coordinator, id allocator, command
queue, and the input route and capture. Operations mutate those owners through
the context instead of reaching into `OccluViewApp` directly.

## Command flow

egui delivers input to the active scene pane. `SceneContext::show_pane` checks
whether input is allowed for that scene, routes edit shortcuts, and then hands
pointer handling to the armed tool. The input arbiter lives in
`WorkspaceState`, and each `SceneContext` carries its route and capture for the
frame so one pane owns the gesture at a time.

Layer edits run through the edit-mode controller. A face-selection session
stores a pre-edit checkpoint of the scene, so Cancel reverts every edit in the
session. Each committed edit pushes a layer or scene snapshot into the bounded
workspace history, and Undo and Redo apply the top step for that scene. A step
is refused when the live scene does not match the snapshot. A completed sculpt
stroke commits one layer snapshot.

A structural edit builds a draft `Scene` and installs it with
`commit_structural_scene`. The pre-operation scene snapshot recorded by
`begin_scene_edit` makes the whole edit one Undo step, and path reconciliation
keeps the source file of each derived layer. Scene installation then updates
the document, tool, camera, and render state. `set_scene` drops prepared render
scenes, marks the frame, scene, and overlay cursors stale with
`scene_geometry_changed`, and the render state consumes those cursors on the
next frame.

## Rendering

`occluview-render` owns `Renderer`, which holds the wgpu device, queue, and
pipelines, and `Offscreen`, which renders prepared scenes into RGBA8 textures
and reads rows back top-down without padding. WGSL sources live in
`shaders/`; `mesh.wgsl` draws triangle and point meshes with vertex colors,
textures, a measured deviation color map, and the optional contact ramp.

Bindings follow one layout. Group 0 is the camera, group 1 is the per-mesh
uniform, group 2 holds the texture, its sampler, and the contact field, and
group 3 carries the cut-view clip plane. `GpuMeshUniform` mirrors the
`MeshUniform` WGSL struct field by field.

The contact field travels as one `f32` per texel in an `Rgba8Unorm` texture.
Each texel carries the little-endian byte pattern of one millimeter distance
across its RGBA channels; a four-byte float texture cannot be bound next to a
filtering sampler, so the value is packed into a filterable format and decoded
by hand. The vertex shader loads the value with `textureLoad` by vertex index,
bitcasts it, and the varying interpolates the scalar across the triangle. The
fragment stage looks up the contact ramp color per fragment. The packed bytes
are never sampled or filtered as color channels.

The live viewport paints through an egui render callback built from the
`SharedLiveViewport` held by `RenderState`. When the live viewport is
unavailable, the app renders the frame through `Offscreen` instead. The same
offscreen path serves the shell preview and the thumbnail pipeline. The
thumbnail crate loads geometry through
`occluview-formats`, using the canonical readers for small files and its
decimating readers for large ones, then builds a prepared scene and renders it.
A CPU-drawn placeholder is returned when rendering fails.

## Background work

Long work runs off the UI thread and returns through state the UI polls.

- Align: `AlignWorker` runs one worker thread with a job queue. A new submission
  replaces the queued job and cancels the running one. Completions carry a
  generation and request id; results from an older generation or a superseded
  request are discarded.
- Sculpt: the frame thread submits brush commands to a bounded queue and drains
  topology deltas, sparse vertex updates, and completions. The kernel never runs
  on the frame thread. An overflowing touched-vertex update forces a full sync
  from the worker; a full command queue aborts the stroke and reports it.
- Bridge Split: jobs run on worker threads with per-worker mailboxes, a bounded
  scheduler, and a prepared-source cache. Each result carries a session and
  target guard; the controller discards it when the active session or target
  does not match.
- Update: the launch-time check runs on its own thread, sends the result through
  a channel, and the app polls the channel and presents an offer. Nothing is
  installed without an explicit user action.

Every worker result is applied on the UI thread. Generation numbers, request
ids, and guards make stale results visible and discardable.

## File boundaries

`occluview-formats` owns the canonical mesh readers and all export writers.
`probe` maps an extension to a format and inspects magic bytes; magic wins over
the extension, binary STL is recognized by its file size, glTF by its header,
and 3MF by the ZIP local-file header. The dispatcher then selects the reader for
the detected kind. Readers return `FormatError` for malformed input rather than
panicking, and they record a `UnitInterpretation` whose constructors set
`scale_to_mm` to `1.0`. Only `SceneMesh::confirm_import_units` applies an
operator-confirmed unit. It rewrites the mesh vertices in millimeters and keeps the
layer transform. The app refuses to export a layer whose unit is still ambiguous.
In the CLI, `convert` and `close-holes` take `--units mm|m` to settle an ambiguous
glTF, refuse that file without the flag, and store confirmed meters as millimeters.

Import memory is bounded before parsing. `MAX_IMPORT_BYTES` caps one file at
1 GiB. A binary STL that is too large, on disk or in memory, to load as a
triangle soup is read in pieces and welded on the way, up to 3 GiB.
`IMPORT_BATCH_BUDGET_BYTES` groups files into batches of up to 512 MiB of file
bytes (a batch always takes its first file, so a larger file loads alone), and
`IMPORT_PARALLELISM` limits how many are parsed at once. A batch that does not
fit in memory together is read one file at a time. Companion textures for PLY
and OBJ are located beside the source file and attached after the mesh loads.

The workspace and the import being read share the budget returned by
`scene_import_memory_budget_bytes`: half of the computer's memory, from 2 GiB to
8 GiB, and 2 GiB when the size cannot be read. While a file replaces a loaded
scene, that scene is still in memory; up to 1 GiB of it is allowed on top.

The export side lives under `write/` and produces binary STL, binary
little-endian PLY, and OBJ; `glb_writer` builds a textured GLB in memory for the
library API. PLY and OBJ bake an attached atlas into per-vertex color when the
options allow it; STL writes geometry only and records dropped payloads as
warnings. Writers in `write/` stage the file next to the destination and
publish it after a complete write.

## Platform boundaries

Platform-facing tool and desktop code lives in `occluview-tools`' `desktop`
module: state paths, recent files, the Windows jump list and shell refresh, the
single-instance handoff, system information, and the update notice. Window
creation, graphics preflight, and the startup handoff live in app `bootstrap`;
argument parsing lives at the app crate root.

`occluview-shell` contains the COM components behind `#[cfg(windows)]`: the
thumbnail provider, the preview handler, and registration. COM entry points
guard against unwinding because a panic across an `extern "system"` boundary
aborts the process. Non-Windows builds expose a no-op association refresh.

The single-instance handshake uses a local Unix socket on Linux, a named pipe
on Windows, and a kernel-managed file lock plus a state-directory handoff on
macOS. A secondary instance writes an open request and exits; the handoff never
leaves the machine.

`occluview-update` is the only crate with an HTTP client and signature
verification. The app calls it once at launch when `OCCLUVIEW_NO_UPDATE_CHECK`
is unset and the `update_check_on_start` setting is enabled. Requests are HTTPS
only, accept at most five redirect hops, and carry a timeout and a byte cap. The
manifest is verified against a compiled-in public key before an update is
offered, and a downloaded installer is checked against the manifest's SHA-256
and its own signature before the operating system receives it.

## Verification

Every crate carries unit tests next to the code. Several crates also have
integration tests under `tests/`, including render, formats, align, and app.
These include golden images and format-specific fixtures.

GPU-dependent tests call
`occluview_core::test_support::report_gpu_test_skip`, which prints a skip line
with the reason and returns. Setting `OCCLUVIEW_REQUIRE_GPU_TESTS` to a value
other than `0` turns such a skip into a failure, so a machine that must run GPU
tests cannot pass by skipping them. GPU tests serialize on a process-wide lock.
The lock helpers create a private `0700` runtime directory under the system
temporary directory on their first call, point `XDG_RUNTIME_DIR` at it when the
variable is unset, and refuse a symlink at that path.

Manual verification uses the command set in `CONTRIBUTING.md`, including
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets
--all-features --locked -- -D warnings`, `cargo test --workspace --all-targets
--locked`, and `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
--all-features --locked`. The `Manual verification` GitHub Actions workflow
runs on demand, not on pull requests or pushes, and adds Windows and macOS
checks, parser fuzz smoke tests, and package builds including a Debian
package. Render tests use a software rasterizer (Lavapipe on Linux, WARP on
Windows), so `cargo test` needs no GPU.

The crate list, layer ranks, and dependency direction are checked by
`scripts/check-layer-ranks.py`; dependency direction prose is reviewed by hand.
