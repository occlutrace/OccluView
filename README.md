# OccluView

**A native desktop workspace for opening, comparing, and editing dental 3D scans.**

[![CI](https://img.shields.io/github/actions/workflow/status/occlutrace/OccluView/pr.yml?branch=main)](https://github.com/occlutrace/OccluView/actions)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![MSRV](https://img.shields.io/badge/MSRV-1.98-blue.svg)](rust-toolchain.toml)
[![Coverage](https://codecov.io/gh/occlutrace/OccluView/branch/main/graph/badge.svg)](https://codecov.io/gh/occlutrace/OccluView)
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
| macOS Apple Silicon | [Releases page](https://github.com/occlutrace/OccluView/releases/latest) | Signed, notarized `.pkg` and `.dmg` are listed when a release includes them. |

## File formats

| Format | Open | Export | Notes |
| --- | --- | --- | --- |
| STL | Yes | Yes | Binary STL export. |
| PLY | Yes | Yes | Binary export; imported textures can name a companion image. |
| OBJ | Yes | Yes | Imported textures can use a material library; export bakes color per vertex. |
| GLB | Yes | No | `.gltf` JSON is not read; the formats library API writes textured GLB. |
| OFF | Yes | No | |

## Command line

The headless `occluview-cli` helper renders thumbnails, converts meshes, closes
holes, and prints mesh statistics. Each subcommand takes the input file first,
and `-h` or `--help` in that position prints usage.

```bash
occluview-cli thumbnail scan.stl -o scan.png --size 512
occluview-cli convert scan.ply -o scan.stl
occluview-cli close-holes scan.stl -o repaired.stl --limit-mm 25
occluview-cli info upper.stl lower.stl
```

`thumbnail` writes a PNG at 256 pixels by default and accepts sizes from 1 to
4096. `convert` picks STL, PLY, or OBJ from the output extension. `close-holes`
optionally skips rims larger than a positive perimeter limit in millimeters.
`info` prints format, units, counts, color, UV, texture presence, and the bbox
for one file; with several files it prints per-file counts, kind, units, and
bbox plus an aggregate scene bounding box.

## Build

The pinned toolchain in `rust-toolchain.toml` is Rust 1.98.0. Building also
needs CMake and a C++ compiler for the bundled Manifold geometry kernel. Build
the viewer with the shipped profile:

```bash
cargo build --locked --profile release-unwind -p occluview-app
```

The binary is `target/release-unwind/occluview` (`occluview.exe` on Windows). Packaging scripts live in `install/`. See [CONTRIBUTING.md](CONTRIBUTING.md) for the workspace layout and verification commands.

## Engineering

- The workspace contains 14 ranked crates. `scripts/check-layer-ranks.py` reads `cargo metadata` in the pull-request and manual-verification workflows and fails when a crate depends on a crate at the same or a higher rank.
- Workspace lints deny `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `print_stdout`, and `print_stderr` in production code; tests may use unwrap, expect, and panic through `clippy.toml`.
- Four parser fuzz targets (`dispatch`, `stl`, `ply`, `glb`) use committed seeds and a dictionary; the manual verification workflow runs each one.
- Updates are offer-only. The update manifest and installer are verified with minisign signatures and SHA-256 before install, against the public key compiled into the binary.
- Render tests use a software rasterizer (Lavapipe on Linux, WARP on Windows), so the test suite needs no GPU; the macOS lane uses Metal.
- Unsafe code is forbidden at crate root except named FFI boundary modules, and every unsafe block carries a `SAFETY:` comment.
- Criterion benchmarks cover BVH build and ray picking, STL and PLY reads, local registration and one sculpt dab; the pull-request workflow also publishes coverage to Codecov.

```mermaid
flowchart TD
  subgraph rank0["Rank 0: leaf libraries"]
    geometry["occluview-geometry"]
    i18n["occluview-i18n"]
    update["occluview-update"]
  end
  subgraph rank1["Rank 1"]
    sculpt["occluview-sculpt"]
    core["occluview-core"]
  end
  subgraph rank2["Rank 2"]
    mesh_edit["occluview-mesh-edit"]
    contact["occluview-contact"]
  end
  subgraph rank3["Rank 3"]
    formats["occluview-formats"]
    render["occluview-render"]
  end
  subgraph rank4["Rank 4"]
    thumbnail["occluview-thumbnail"]
    align["occluview-align"]
  end
  subgraph rank5["Rank 5: entry points"]
    shell["occluview-shell"]
    app["occluview-app"]
    cli["occluview-cli"]
  end
  sculpt --> geometry
  core --> geometry
  mesh_edit --> core
  mesh_edit --> geometry
  contact --> geometry
  align --> geometry
  formats --> core
  render --> core
  render --> geometry
  thumbnail --> core
  thumbnail --> formats
  thumbnail --> render
  shell --> core
  shell --> formats
  shell --> geometry
  shell --> i18n
  shell --> render
  shell --> thumbnail
  app --> align
  app --> contact
  app --> core
  app --> formats
  app --> geometry
  app --> i18n
  app --> mesh_edit
  app --> render
  app --> sculpt
  app --> update
  cli --> core
  cli --> formats
  cli --> mesh_edit
  cli --> render
  cli --> thumbnail
```

## Performance

Representative release-mode results from the home compute node (AMD Ryzen 5
5500, 12 threads, CPU-only); see [docs/benchmarks.md](docs/benchmarks.md) for
fixtures, confidence intervals and commands.

| Benchmark | Time |
| --- | --- |
| BVH build, 64,082 triangles | 5.69 ms |
| Warm ray pick | 918 ns |
| Binary STL read, 32,258 triangles | 5.76 ms |
| Binary PLY read, 32,258 triangles | 3.51 ms |
| Local registration, 80x32 curved surface | 48.6 ms |
| One Deposit sculpt dab, 28,322 triangles | 1.44 ms |

## Documentation

- [Measurement definitions and units](docs/measurements.md)
- [Benchmarks](docs/benchmarks.md)
- [Architecture](ARCHITECTURE.md)
- [Contributing](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Security policy](SECURITY.md)

## Project

- [Releases and downloads](https://github.com/occlutrace/OccluView/releases)
- [Report a problem](https://github.com/occlutrace/OccluView/issues)
- [OccluTrace](https://occlutrace.ai): dental CAD in the browser.

## License

Apache-2.0. See [LICENSE](LICENSE).
