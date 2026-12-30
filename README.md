<h1 align="center">
  <img src="assets/occluview-logo.png" width="40" height="40" align="absmiddle" alt="">
  OccluView
</h1>

<p align="center">A desktop viewer and editor for 3D dental scans. All mesh processing runs locally.</p>

<p align="center">
  <strong><a href="https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-Windows-Setup.msi">Windows MSI</a></strong> ·
  <a href="https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-Windows-Portable.zip">Portable ZIP</a> ·
  <a href="https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-Linux.deb">Linux DEB</a>
</p>

[![OccluView showing a close-up of a posterior intraoral scan](assets/screenshots/workspace.webp)](assets/screenshots/workspace.webp)

<p align="center"><em>Intraoral scan of a molar preparation. Open any screenshot at 2560&nbsp;×&nbsp;1500.</em></p>

## Inspect a scan

Drop a scan into the window. Use **Add** to load the opposing scan in the same
scene. Drag with the right mouse button to rotate or the middle button to pan.
Scroll to zoom toward the pointer.

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="assets/screenshots/contacts.webp"><img src="assets/screenshots/contacts.webp" alt="Occlusal contact map on four posterior teeth with a depth reading of +115 µm"></a>
      <br><strong>Occlusal contacts</strong><br>
      Right-click a layer and choose <strong>Show contacts</strong>. The overlap at the pointer is 115&nbsp;µm.
    </td>
    <td width="50%" valign="top">
      <a href="assets/screenshots/ruler.webp"><img src="assets/screenshots/ruler.webp" alt="Ruler spanning 11.87 mm between two points on either side of a prepared molar"></a>
      <br><strong>Distance</strong><br>
      Press <kbd>M</kbd> and pick two points. Here they span 11.87&nbsp;mm across the preparation.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <a href="assets/screenshots/section.webp"><img src="assets/screenshots/section.webp" alt="Section through a molar preparation and neighboring teeth with the profile in a separate panel"></a>
      <br><strong>Cross-section</strong><br>
      Press <kbd>C</kbd> to position the cutting plane. Zoom in on the profile to inspect the margin.
    </td>
    <td valign="top">
      <a href="assets/screenshots/sculpt.webp"><img src="assets/screenshots/sculpt.webp" alt="Smooth brush over a scanned molar with size and force controls open"></a>
      <br><strong>Surface editing</strong><br>
      Press <kbd>E</kbd> and choose <strong>Sculpt</strong>. Here the Smooth brush is set to 1.30&nbsp;mm and 15% force.
    </td>
  </tr>
</table>

## Work in two scenes

Right-click a layer and choose **Move layer to a new scene**. Rotate and zoom
each view independently. The right pane shows the same preparation from
above with **Wireframe overlay** enabled.

[![Two views of the same preparation, with individual mesh triangles visible on the right](assets/screenshots/scenes.webp)](assets/screenshots/scenes.webp)

To compare scans in one scene, press <kbd>A</kbd> for **Align** and review
the deviation map after matching. Press <kbd>T</kbd> to measure the wall
thickness of a restoration. From the layer menu you can split a bridge,
repair a mesh or export a single layer.

## Files and measurements

| Open | Export |
| --- | --- |
| STL, PLY, OBJ, GLB, OFF | Binary STL, binary PLY, OBJ |

OccluView reads STL, PLY, OBJ and OFF coordinates as millimeters. If a GLB
shows a unit warning, confirm meters or millimeters in the layer menu before
measuring or saving. Confirmed meters are stored as millimeters. The contact map shows
gaps and overlaps between surfaces. It does not measure bite force.

## Installation

- **Windows x64** — The installer adds File Explorer thumbnails and previews.
  Extract the portable ZIP to run the viewer without shell integration.
- **Linux x86-64** — On Debian or Ubuntu, run `sudo apt install ./OccluView-Linux.deb`
  from the download directory.
- **macOS 14+ on Apple silicon** — Build from source or check [Releases](https://github.com/occlutrace/OccluView/releases)
  for an optional signed and notarized package.

OccluView [verifies update signatures](SECURITY.md)
and asks before downloading an installer.

## Build from source

Install [rustup](https://rustup.rs/), CMake and a C++ compiler. Run this command
from the repository root to build both tools with the [pinned Rust version](rust-toolchain.toml).

```sh
cargo build --locked --profile release-unwind -p occluview-app -p occluview-cli
```

Both binaries are in `target/release-unwind/`. Run `occluview` to open the
desktop app or use `occluview-cli` for batch work.

<details>
<summary>Command-line examples</summary>

Run these examples with the build directory on your `PATH`. The hole repair
limit applies to the perimeter of each opening, in millimeters. `convert` and
`close-holes` require `--units mm|m` for a GLB because glTF declares meters
while scanner exports often store millimeters. Confirmed meters are stored as
millimeters.

```sh
occluview-cli info upper.stl lower.stl
occluview-cli thumbnail crown.ply -o crown-thumb.png --size 1024
occluview-cli convert crown.ply -o crown.stl
occluview-cli convert model.glb -o model.stl --units m
occluview-cli close-holes scan.stl -o repaired.stl --limit-mm 2
```

</details>

## Project

[Architecture](ARCHITECTURE.md) · [Changelog](CHANGELOG.md)<br>
[Contributing](CONTRIBUTING.md) · [Report an issue](https://github.com/occlutrace/OccluView/issues) · [Security](SECURITY.md) · [Code of conduct](CODE_OF_CONDUCT.md)

[Apache License 2.0](LICENSE) · [Third-party notices](docs/legal/THIRD-PARTY-NOTICES.md) · [OccluTrace](https://occlutrace.ai)
