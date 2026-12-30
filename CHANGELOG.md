# Changelog

All notable changes to OccluView are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

The Windows installer still carries the Explorer shell of an earlier revision. The Explorer
preview and thumbnail fixes listed here are in the source and ship in a later release, after
verification in Explorer.

### Added

- Binary STL files up to 3 GiB that do not fit in memory as they are stored now open, read in
  pieces with shared corners joined. Alignment, the deviation map and sculpting treat them like
  any other scan. A file that cannot fit is refused before it is read, and the message says how much memory
  the computer needs.
- The sculpt cursor shows the tip that will work the surface: a cone and dome for Ball, a
  tapered flat cylinder, and a blade for Knife that turns with the stroke. Smooth has its own
  dome and colour, and holding Shift shows the inverted action before the button is pressed.
- Press `P` in the contact view to pin the reading at the pointer.
- Release packaging runs the reusable checks on the release commit before publishing.
- `occluview-cli convert` and `close-holes` accept `--units mm|m` for glTF files.
- Arrow keys move the contact probe when no pointer is over the view, and screen readers get
  the reading.

### Changed

- Very large meshes open: the scene memory limit is half of the computer's memory, from 2 GiB
  to 8 GiB (was always 2 GiB), so a binary STL of 500 MB is no longer refused on a computer with
  6 GB or more. Opening a 10 million triangle file takes about 0.9 GB less memory at its peak,
  and large GPU buffers keep an eighth of headroom instead of rounding up to a power of two.
- Automatic alignment runs on scans of up to 12 million triangles (was 8 million), so two
  500 MB files can be aligned.
- The deviation map of two 10 million triangle scans takes less than half the time it took:
  indexing, smoothing and the statistics now use every core too. All values are unchanged.
- The deviation map appears several times faster: the fixed scan is indexed and measured on
  more cores, each point is measured once, and painting the moving scan no longer rebuilds
  the index of the fixed one. The alignment and the measured values are unchanged.
- The deviation map follows an alignment sooner: the fixed scan is indexed while the fit is
  still searching, the moving scan is grouped by position once, and the statistics no longer
  wait for the smoothing. The colours are unchanged. A fit may now search for 15 seconds
  before it gives up (was 10), because it shares the cores with the indexing.
- Smooth evens the surface as one height field over the footprint: broad anatomy stays, narrow
  ridges and grooves go, and the open rim stays where it is.
- Selected faces are filled with translucent yellow instead of being drawn as a wireframe.
- The windows that open over the view are smaller and share one look: a single title row,
  one row per slider, and help text moved into tooltips.
- `occluview-cli convert` and `close-holes` now refuse a glTF whose unit is ambiguous unless
  `--units` names it. They used to warn and write the file, so scripts that pass such files
  need the flag.
- Confirming meters for an ambiguous GLB stores the mesh in millimeters and keeps the
  layer placement. Close Holes, Repair and the Sculpt depth limit apply millimeter
  thresholds directly.
- Contact hover and contact map treat a missing measurement as no data instead of a gap.
- Separate refuses copies that would exceed the memory budget.
- The import memory estimate reserves sidecar texture space only when a sidecar exists.
- Copies of a textured mesh, such as separated parts, share one pixel buffer.
- Saving a GLB layer whose units are not confirmed is refused until the layer menu says
  millimeters or meters. The file used to come out up to 1000 times too small, without a warning.

### Fixed

- Sculpting large dense scans (STL of 100 to 200 MB) is much faster: a brush step and the
  end of a stroke no longer repeat work over the whole file. Brush shapes and Undo are
  unchanged.
- A binary STL that begins with a byte-order mark now opens the same way in the viewer and in the file
  manager preview.
- PLY files with decimal colors from 0 to 255 no longer open white.
- Aligning two very large scans no longer runs a 4 GB graphics card out of memory.
- Choosing meters or millimeters for a model of unknown size now fits the view to it.
- An OBJ whose material has a color of its own opens. The scan keeps its own colors, and a note
  says that the material color is not shown.
- A PLY that names its face list `vertex_index` opens.
- PLY colors stored as floats or as 16-bit integers are read in their own range. Floats used to be
  dropped, and 16-bit values above 255 turned white.
- OBJ export writes vertex colors as 0 to 1, as other programs expect. OBJ files saved by earlier
  versions still open with their colors, and an OBJ whose colors are whole zeros and ones is no
  longer nearly black.
- Repair on a textured scan treats the texture charts as one surface: it no longer deletes small
  charts as debris or caps the rim they left, and the texture stays in place.
- Removing a layer with edits not saved to disk asks first, with Save, Discard and Cancel, as
  closing or replacing a scene does.
- The contact map no longer shows penetration beside an open rim of the opposing scan, where there
  is no surface to penetrate.
- Cut View: Thick measures through the material of the clicked layer only, no longer the gap to
  another layer or the space between two walls.
- Aligning by two pairs follows the Inverted orientation setting and no longer turns the scan over.
- Sculpt: Relax measures against the surface as the dab left it, one split pass stays within the
  group limit, and a very long session no longer yields empty axes or normals.
- Sculpt: a press queued behind Undo or Redo follows a camera turn, stays one stroke when the pointer
  then leaves the view, and is applied before Done closes the session.
- Sculpt: the cursor faces the viewer on off-axis hits, Undo or Redo pressed just before Done settles
  is no longer dropped, and wheel travel from a busy moment no longer adds to the next notch.
- A surface hit at exactly the search radius is no longer lost to rounding.
- OBJ, OFF, PLY and ASCII STL imports count their working buffers against the memory limit, and a
  repeated large OFF face is no longer counted again.
- OBJ imports accept the one-value `Kd` form, BOM-prefixed binary STL with a too-large count opens,
  and free-form ASCII OFF with data on the counts line opens.
- Binary OFF files with more than four face colour values are refused as malformed.
- OBJ and PLY export no longer refuse a mesh because of a non-finite texture coordinate that is not
  written.
- Transferring layers keeps older Undo steps when dropping Redo already makes room, and keeps the
  requested layer order.
- Removing a layer keeps the Undo and Redo of the other layers, and a scene change during a running
  edit keeps that edit undoable.
- A mesh edit session that fails to start keeps the marks already made.
- A Replace frees its budget before the next queued load is checked, drops cached geometry of the old
  scene, and no longer discards a newer queued Replace.
- A file opened by a second launch raises the window even when it loads slowly.
- Merging layers keeps their texture coordinates, so the export does not silently become STL.
- One Undo after Reset positions during a hand drag returns to the pose shown before the reset.
- Separating a textured mesh without texture coordinates is no longer refused for texture memory.
- A Close Holes undo names a layer it changed, Undo and Redo with no history say so, and a stale
  Split bridge menu request is refused.
- Shared texture pixels count once toward the Undo memory budget.
- Switching Align to Manual with the brush armed no longer leaves "Measuring…", and a best fit that
  changes nothing clears the old rejected-point marks.
- Contact view: toggling the flatten rule says it is re-measuring, `P` typed into a text field pins
  nothing, and the bar, its details and the retry button stay inside their space.
- A failed Cut View or Bridge Split slice offers the graphics retry, a graphics fault waits for an
  open dialog, and a deferred slice is redrawn when the wait ends.
- A settings number too large to save no longer makes the next start reject all settings, and a
  settings file from a newer version is left in place.
- Trackpad scrolling in Pan mode moves the view with the fingers.
- A short right-drag no longer opens the context menu, a collapsed viewport no longer makes the view
  jump, and dragged files keep the copy cursor over the empty view.
- Dropping a layer onto a floating window cancels the move, and a click that only activates the
  window starts no layer drag.
- A scene beside a screen safe area is rendered.
- The selection rectangle ends where the button was released, and a lasso point lands where it was
  pressed.
- A lasso drawn as a straight line selects nothing.
- The Bridge Split separator disc stays visible at every zoom.
- Holding still on the Section panel no longer counts as a pan, and a drag keeps the grabbed point
  under the pointer.
- Mesh Editing is unavailable on a hidden layer instead of failing.
- Measuring no longer reacts to the pointer over the axis gizmo.
- The unsaved-unit warning, the loading spinner status, the Scenes toolbar, the ruler options, the
  About window, the repair report, the mesh editor and toolbar close marks no longer overlap or
  run off screen.
- Thumbnails of large OBJ scans use the normals stored in the file.
- Explorer preview releases a replaced file stream outside its lock.
- Turning a scan no longer changes which holes count as its open border.
- Moving one scan of an Align pair to another scene removes the exclusion paint left on the other.
- Saving settings no longer writes through a link left at the temporary file.
- Bridge Split closes the rim of a scaled layer within the limit in scene millimetres.
- Align: a mask command also restores the faded companion scan, a turn in place reports the
  distance the scan moved, a drag that cannot be undone says so, and the Brush window opens below
  the Layers panel.
- The layer panel keeps its footer and frame inside its bounds, and Shift+F10 opens the layer menu
  from the eye, opacity, tint and remove controls.
- A straight ruler angle is labelled beside its arc, and axis gizmo ends close to the hub can be
  clicked.
- Recent files are saved through a temporary file, so a failed write keeps the previous list.
- Cancelling a mesh edit restores the paths of removed layers, and Split bridge from the layer menu
  works while Align is open.
- The oversize-hole message uses the singular for one hole, and a file just above the size limit
  no longer displays as equal to it.
- Button labels stay readable while a button is focused or pressed; they turned dark on a dark
  fill.
- Keyboard focus is visible on layer rows and names, the colour swatch, filled buttons,
  collapsing headers and window title bars, and Tab no longer stops on the 3D view or on a popup
  or dialog surface, which showed nothing.
- Shift+F10 on a focused layer row or layer name opens the layer menu anchored to the row, with
  Tab and Shift+Tab moving between enabled items, Enter or Space activating one, and Escape
  restoring focus to the opener.
- Arrow keys move the contact probe while the pointer rests over the view, P pins the keyboard
  point, moving the pointer returns control to it, and the readout follows the keyboard point.
- Keyboard focus shows a ring on the layer eye toggle, the contact close button, the cut panel
  close button and the recent files button.
- A focused enabled row in the Layers context menu shows the hover highlight and a focus ring.
- Flip normals in the layer menu turns the whole layer even when some faces are marked.
- Exporting a moved layer keeps a declared UV channel whose values are all zero.
- Fit and focus in the Explorer preview frame and pick the scene like the main viewer.
- The update window stays open and says so when the system installer does not start.
- Contact readings and closest-point queries stay accurate on very thin triangles.
- Picking no longer misses a surface along a triangle or bounding-box border.
- OFF files with colored faces, several files on one `mtllib` line and PLY files that list faces
  before vertices are read correctly; `info` prints the detected format of every file.
- Bridge Split works when the cut lies in a flat face.
- Sculpt smoothing leaves the far side of a thin wall alone, the knife keeps the axis of its own
  stroke, and an undo step that no longer matches the surface is refused.
- An alignment search that found no pose no longer looks successful, a rejected measurement leaves
  the color scale alone, and the click that only activates the window no longer starts a drag.
- Opening a file over a loaded scene counts the old scene, still in memory while the file is
  read, only beyond 1 GiB, so the peak stays within 3 GiB.
- Alignment queries the surface in batches, so concurrent runs no longer overflow a worker stack.
- Saving a layer or a scene never replaces a file the save dialog did not ask about.
- Bridge Split measures small openings along their own edges under a stretched placement.
- Normal smoothing joins positions at the same physical distance for a model in meters and in
  millimeters, including models smaller than a millimeter.
- A ray that runs along an axis hits a surface lying on the border of its bounding box.
- Thickness is read across the wall on very thin facets.
- Editing a mesh keeps the texture channel its file declares, even when the coordinates that
  remain are all zero.
- The Explorer preview gives up on a graphics driver that does not answer instead of hanging,
  and reads the file again after a failed attempt.
- A thumbnail follows a change anywhere in a file that keeps its size and time.
- Republishing a release keeps the update manifest in place when an upload fails.
- The cut ruler refuses a point that is off the section plane.
- A glTF written in meters keeps its shading: vertex normals are no longer averaged across two
  millimeters, and a mesh without normals no longer gets the same normal on every vertex.
- Exports keep the requested file name and no longer replace the input when the name repeats the extension.
- ASCII STL files with several solids load every solid; concave polygon faces are triangulated
  without adding surface; STL export refuses a mesh with no triangles.
- Texture size and pixel data can no longer disagree; editing keeps a declared UV channel.
- Import diagnostics no longer contain text taken from the file.
- The thumbnail cache key includes a content fingerprint.
- GPU error recovery stays available while a dialog is open, Bridge Split slice requests are
  re-armed after a failed render, and interactive Preview waits for the GPU with a deadline.
- The texture fuzz dictionary parses, so the scheduled fuzz run starts.
- A file named by a relative path on the command line opens from the folder the command was run
  in, also when a window is already running. The running window used to look for it in its own
  folder and could open another file of the same name.
- The contact map shows penetration of any depth. Places more than 0.6 mm deep were left unpainted
  and the greatest depth read too small. Gaps are still shown up to 0.6 mm.
- Undo and Redo of a mesh edit keep the visibility, color and opacity set after the edit.
- Repair of a GLB layer whose units are not confirmed is refused until the layer menu says
  millimeters or meters. It used to join points up to 1000 times too far apart.
- An OFF that states its edge count opens, a binary PLY with an extra element of plain values opens
  as the ASCII one does, and a GLB with 16-bit vertex colors opens.
- Close Holes and Sculpt keep texture seams: faces beside a seam no longer show a smear of the
  texture between two charts.
- Large files picked together that do not fit in memory at once are read one after another, as
  separate opens would, instead of being refused.
- On macOS the memory size is read, so the scene memory limit follows it and no longer stays at
  2 GiB.
- Close Holes refuses a layer whose units are not confirmed, as Repair does, instead of reading
  its hole limit in an unknown unit.
- The Explorer preview no longer hangs while retiring a failed renderer as another is being
  created.

### Removed

- The scale ruler at the bottom left of the view.
- The Criterion benchmark suite, its nightly workflow and the benchmark and measurement
  documents, the architecture decision records, and the private acceptance harness.
  Its timings depended on the machine and gated nothing; the performance limits are asserted
  by ignored tests that are run on request.

## [1.2.4] - 2026-12-16

### Added

- Crate READMEs, architecture decision records, crate-level API docs, module docs,
  and REUSE license metadata.
- Canary toolchain, weekly Miri, scheduled fuzzing, and nightly benchmark workflows.
- Criterion benchmarks for mesh editing, contact fields, thumbnails, and CPU render
  preparation; benchmarks now cover at least 15 cases across eight crates.
- Typed error enums for workspace transfer, workspace commands, graphics preflight,
  i18n catalog loading, and offscreen readback.

### Changed

- Internal refactoring with no user-visible behavior change: crate layout and
  module grouping, function decomposition, unified test layout, typed UI metrics,
  Python lint/type configuration, and stricter Clippy, allow, and must-use lints.
- Shared presentation and locale code moved to `occluview-ui` and tool
  controllers, overlays, and platform integration moved to `occluview-tools`;
  each desktop crate stays within the production-source size and root-module
  limits.
- The repository history uses focused Conventional Commits. The `v1.2.3` tag
  stays on its original commit.

### Fixed

- The geometry surface-index cancellation test is scheduler-independent and uses
  a deterministic checkpoint hook.
- Optional Windows/macOS/Unix cleanup paths treat best-effort failures explicitly
  and log cleanup errors at debug level.
- Dependency lockfile refreshed for patched `zip`, `rustls`, and workspace
  dependencies.

## [1.2.3] - 2026-10-23

### Added

- Native desktop workspace for opening, comparing, and editing dental 3D scans,
  with alignment and deviation maps, occlusal contact measurement, sculpting,
  bridge split, two independent scenes, and mesh editing and repair.
- Import of STL, PLY, OBJ, GLB, and OFF meshes, and export to binary STL, PLY,
  and OBJ.
- Windows Explorer thumbnail provider and preview handler, Linux file-manager
  thumbnailer, and optional signed and notarized Apple Silicon macOS packages.
- Headless `occluview-cli` commands: `thumbnail`, `convert`, `close-holes`, and
  `info`.
- Signed, offer-only update checks that verify the manifest and installer
  against a compiled-in minisign key and SHA-256.
- Private Align acceptance harness and receipt writer for maintainer-supplied
  reference cases.

### Changed

- Split the product into 14 ranked workspace crates with shared lints and
  machine-checked layer ranks.
- Bounded import and export paths, typed format errors, and explicit unit
  confirmation for ambiguous GLB files.
- Third-party notices are generated into `docs/legal/THIRD-PARTY-NOTICES.md`
  and shipped under their existing filenames in every package.

### Fixed

- Malformed scan files and unsupported inputs fail with typed errors instead of
  panicking.
- Stale or superseded background results are discarded before they reach the
  scene.
- Crash reports and logs omit scan paths and case identifiers.

[Unreleased]: https://github.com/occlutrace/OccluView/compare/v1.2.4...HEAD
[1.2.4]: https://github.com/occlutrace/OccluView/compare/v1.2.3...v1.2.4
[1.2.3]: https://github.com/occlutrace/OccluView/releases/tag/v1.2.3
