<p align="center">
  <img src="assets/occluview-logo.png" width="112" alt="OccluView logo">
</p>

<h1 align="center">OccluView</h1>

<p align="center"><strong>Open, compare, and edit dental 3D scans in one native desktop workspace.</strong></p>

<p align="center">
  <a href="https://github.com/occlutrace/OccluView/actions/workflows/pr.yml"><img src="https://img.shields.io/github/actions/workflow/status/occlutrace/OccluView/pr.yml?branch=main&label=ci" alt="CI"></a>
  <a href="https://github.com/occlutrace/OccluView/actions/workflows/canary.yml"><img src="https://img.shields.io/github/actions/workflow/status/occlutrace/OccluView/canary.yml?branch=main&label=canary" alt="Toolchain canary"></a>
  <a href="https://github.com/occlutrace/OccluView/actions/workflows/miri.yml"><img src="https://img.shields.io/github/actions/workflow/status/occlutrace/OccluView/miri.yml?branch=main&label=miri" alt="Miri"></a>
  <a href="https://codecov.io/gh/occlutrace/OccluView"><img src="https://codecov.io/gh/occlutrace/OccluView/branch/main/graph/badge.svg" alt="Coverage"></a>
  <a href="https://github.com/occlutrace/OccluView/releases/latest"><img src="https://img.shields.io/github/v/release/occlutrace/OccluView?label=release&sort=semver" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License"></a>
  <a href="rust-toolchain.toml"><img src="https://img.shields.io/badge/MSRV-1.98-blue.svg" alt="MSRV"></a>
</p>

![OccluView workspace with a dental scan and editing tools](assets/occluview-workspace.png)

OccluView brings scan alignment, occlusal contact inspection, sculpting, bridge
splitting, and mesh repair into one fast desktop app for dental technicians and
clinicians. It runs on Windows, Linux, and Apple Silicon macOS, with a headless
CLI for batch work and Windows Explorer thumbnails and previews.

## Highlights

| Align and compare | Inspect contacts | Sculpt and repair |
| --- | --- | --- |
| Place matching points on two scans and review deviation on a millimeter color map. | Measure occlusal gap and penetration with contact bands, hover readouts (press P to pin one), and local statistics. | Shape detail with adjustable brushes, split bridges with a separator disc, and repair holes or non-manifold geometry. |

- **Two independent scenes:** keep related scans side by side and move layers between them with full undo.
- **Mesh editing:** select, cut, crop, separate, orient, and clean up scan geometry without leaving the workspace.
- **Windows Explorer integration:** optional thumbnail provider and interactive Preview Pane in the installer.
- **Local and private:** files stay on the workstation; updates are offer-only and verified with minisign signatures.

## See it in action

<details>
<summary>Sculpting a dental scan</summary>
<p><video src="assets/sculpt-demo.mp4" width="100%" autoplay loop muted playsinline aria-label="Sculpting a dental scan with the Smooth brush"></video></p>
</details>

<details>
<summary>Aligning two scans</summary>
<p><video src="assets/align-demo.mp4" width="100%" autoplay loop muted playsinline aria-label="Placing matching points on two dental scans"></video></p>
</details>

<details>
<summary>Bridge Split</summary>
<p><video src="assets/bridge-split-demo.mp4" width="100%" autoplay loop muted playsinline aria-label="Positioning and applying a Bridge Split"></video></p>
</details>

<details>
<summary>Two-scene workflow</summary>
<p><video src="assets/scenes-demo.mp4" width="100%" autoplay loop muted playsinline aria-label="Working with two independent OccluView scenes"></video></p>
</details>

<details>
<summary>Windows Explorer preview</summary>
<p><img src="assets/explorer-preview.png" width="100%" alt="Dental scan thumbnails and an interactive Windows Explorer preview"></p>
</details>

## Download

OccluView is published for Windows x86_64, Linux x86_64, and macOS on Apple
Silicon with macOS 14 or later. Other targets are not published or supported.

| Platform | Package | Notes |
| --- | --- | --- |
| Windows x86_64 | [Installer (.msi)](https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-Windows-Setup.msi) | Installs OccluView and Windows Explorer integration. |
| Windows x86_64 | [Portable (.zip)](https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-Windows-Portable.zip) | Runs without installing; no Explorer integration. |
| Linux x86_64 | [Debian package (.deb)](https://github.com/occlutrace/OccluView/releases/latest/download/OccluView-Linux.deb) | Debian and Ubuntu package. |
| macOS Apple Silicon | [Releases page](https://github.com/occlutrace/OccluView/releases/latest) | Signed, notarized `.pkg` and `.dmg` when a release includes them. |

## File formats

| Format | Open | Export | Notes |
| --- | --- | --- | --- |
| STL | Yes | Yes | Binary STL export; ASCII files with several solids are read in full. |
| PLY | Yes | Yes | Binary export; imported textures can name a companion image. |
| OBJ | Yes | Yes | Imported textures can use a material library; export bakes color per vertex. |
| GLB | Yes | No | `.gltf` JSON is not read; the formats library API writes textured GLB with positions in millimeters. |
| OFF | Yes | No | |

## Command line

`occluview-cli` renders thumbnails, converts meshes, closes holes, and prints
mesh statistics. Each subcommand takes the input file first; `-h` or `--help`
in that position prints usage.

```bash
occluview-cli thumbnail scan.stl -o scan.png --size 512
occluview-cli convert scan.ply -o scan.stl
occluview-cli close-holes scan.stl -o repaired.stl --limit-mm 25
occluview-cli info upper.stl lower.stl
```

## Build from source

The pinned toolchain in `rust-toolchain.toml` is Rust 1.98.0. Building also
needs CMake and a C++ compiler for the bundled Manifold geometry kernel. Build
the viewer with the shipping profile:

```bash
cargo build --locked --profile release-unwind -p occluview-app
```

The binary is `target/release-unwind/occluview` (`occluview.exe` on Windows).
Packaging scripts live in `install/`; see [CONTRIBUTING.md](CONTRIBUTING.md) for
tests, release checks, and the workspace layout.

## Engineering

- **Layered workspace:** sixteen ranked crates separate geometry kernels, data
  model, formats, rendering, measurement, shared presentation, tool
  controllers, and the desktop shell. Layer ranks are checked in CI; see
  [ARCHITECTURE.md](ARCHITECTURE.md).
- **Strict gates:** workspace lints deny panics, `unwrap`, `expect`, and unsafe
  shortcuts in production; Clippy runs with all features on Linux, Windows, and
  macOS; rustdoc builds with warnings denied.
- **Reproducible checks:** 4,300+ tests, property and fuzz coverage for parsers,
  Criterion benchmarks, coverage reporting, and a weekly canary plus Miri run.
- **Safe updates:** manifest and installer are verified with minisign and
  SHA-256 against the compiled-in key before anything is installed.
- **Portable rendering:** software rasterizers keep the render test suite
  GPU-free on Linux and Windows; macOS uses Metal.

Representative results on the reference machine (see
[docs/benchmarks.md](docs/benchmarks.md) for all benchmarks and hardware):

| Benchmark | Time |
| --- | --- |
| BVH build, 64,082 triangles | 5.56 ms |
| Binary STL read, 32,258 triangles | 5.26 ms |
| One Deposit sculpt dab, 28,322 triangles | 1.40 ms |

## Documentation

- [Architecture](ARCHITECTURE.md)
- [Decision records](docs/adr/README.md)
- [Measurement definitions and units](docs/measurements.md)
- [Benchmarks](docs/benchmarks.md)
- [Contributing](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)
- [Security policy](SECURITY.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)

## Project

- [Releases](https://github.com/occlutrace/OccluView/releases)
- [Report a problem](https://github.com/occlutrace/OccluView/issues)
- [OccluTrace](https://occlutrace.ai): dental CAD in the browser.

## License

Apache-2.0. See [LICENSE](LICENSE) and
[THIRD-PARTY-NOTICES.md](docs/legal/THIRD-PARTY-NOTICES.md).
