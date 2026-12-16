# OccluView

**A native desktop workspace for opening, comparing, and editing dental 3D scans.**

<a href="https://github.com/occlutrace/OccluView/releases/latest"><img src="https://img.shields.io/github/v/release/occlutrace/OccluView?label=latest%20release&amp;sort=semver" alt="Latest release"></a> · [All releases](https://github.com/occlutrace/OccluView/releases)

<p align="center">
  <img src="assets/occluview-workspace.png" width="100%" alt="OccluView Windows workspace with a dental scan and editing tools">
</p>

## Work with scans

- **Align**: position two scans and inspect their deviation on a color map with a millimeter scale.
- **Contacts**: measure the gap and penetration between two scans in millimeters, with a Contacts band and a wider Approach proximity view.
- **Sculpt**: add, remove, or smooth local surface detail with adjustable brushes.
- **Bridge Split**: position a separator disc, preview the split, and apply it to a bridge.
- **Scenes**: keep two independent workspaces open and move scan layers between them.
- **Mesh Editing and Repair**: select, cut, crop, separate, and repair scan geometry; close pinholes at or below an optional rim perimeter limit.
- **Windows Explorer**: the installer adds scan thumbnails and an interactive Preview Pane.

<details>
<summary>Sculpt demo</summary>
<p><img src="assets/sculpt-demo.gif" width="100%" alt="Sculpting a dental scan with the Smooth brush"></p>
</details>

<details>
<summary>Scan alignment demo</summary>
<p><img src="assets/align-demo.gif" width="100%" alt="Placing matching points on two dental scans"></p>
</details>

<details>
<summary>Bridge Split demo</summary>
<p><img src="assets/bridge-split-demo.gif" width="100%" alt="Positioning and applying a Bridge Split"></p>
</details>

<details>
<summary>Two-scene workflow</summary>
<p><img src="assets/scenes-demo.gif" width="100%" alt="Working with two independent OccluView scenes"></p>
</details>

<details>
<summary>Windows Explorer preview</summary>
<p><img src="assets/explorer-preview.png" width="100%" alt="Dental scan thumbnails and an interactive Windows Explorer preview"></p>
</details>

## Supported platforms

OccluView is published for Windows on x86_64, Linux on x86_64, and macOS on
Apple Silicon with macOS 14 or later. Other targets are not published or
supported.

## Download

| Platform | Package | Notes |
| --- | --- | --- |
| Windows x86_64 | [Installer (.msi)](https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-Windows-Setup.msi) | Installs OccluView and Windows Explorer integration. |
| Windows x86_64 | [Portable (.zip)](https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-Windows-Portable.zip) | Runs without installing; no Explorer integration. |
| Linux x86_64 | [Debian package (.deb)](https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-Linux.deb) | Debian and Ubuntu package. |
| macOS Apple Silicon | [Installer (.pkg)](https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-macOS-AppleSilicon.pkg) | Present only when the release includes a signed, notarized package. |
| macOS Apple Silicon | [Disk image (.dmg)](https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-macOS-AppleSilicon.dmg) | Present only when the release includes a signed, notarized package. |

## File formats

| Format | Open | Export | Notes |
| --- | --- | --- | --- |
| STL | Yes | Yes | Binary STL export. |
| PLY | Yes | Yes | Binary export; imported textures can name a companion image. |
| OBJ | Yes | Yes | Imported textures can use a material library; export bakes color per vertex. |
| GLB | Yes | No | `.gltf` JSON is not read; the formats library API writes textured GLB. |
| OFF | Yes | No | |

## Build

The pinned toolchain in `rust-toolchain.toml` is Rust 1.98.0. Building also
needs CMake and a C++ compiler for the bundled Manifold geometry kernel. Build
the viewer with the shipped profile:

```bash
cargo build --locked --profile release-unwind -p occluview-app
```

The binary is `target/release-unwind/occluview` (`occluview.exe` on Windows). Packaging scripts live in `install/`. See [CONTRIBUTING.md](CONTRIBUTING.md) for the workspace layout and verification commands.

## Documentation

- [Measurement definitions and units](docs/measurements.md)
- [Architecture](ARCHITECTURE.md)
- [Contributing](CONTRIBUTING.md)
- [Security policy](SECURITY.md)

## Project

- [Releases and downloads](https://github.com/occlutrace/OccluView/releases)
- [Report a problem](https://github.com/occlutrace/OccluView/issues)
- [OccluTrace](https://occlutrace.ai): dental CAD in the browser.

## License

Apache-2.0. See [LICENSE](LICENSE).
