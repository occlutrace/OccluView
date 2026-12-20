# Benchmarks

Measured with Criterion 0.8.2 in the `bench` release profile on the reference
machine: AMD Ryzen 5 5500 (6 cores and 12 threads), 16 GB RAM, Zorin OS 18.2
(Linux 6.14), CPU-only. Values are the Criterion estimate with its 95%
confidence interval and are indicative single-machine numbers, not hard
guarantees. Fixtures are generated deterministically in each benchmark source.

<!-- BENCHMARKS:START -->
| Benchmark | Time |
| --- | --- |
| `align/registration/local_80x32_surface` | 70.83 ms (63.06 ms to 77.00 ms) |
| `contact/color_law/color_at_1k_samples` | 79.21 µs (79.20 µs to 79.21 µs) |
| `contact/field/plates_96x96` | 33.62 ms (33.56 ms to 33.68 ms) |
| `contact/field_textures/pack_9k_values` | 6.89 µs (6.88 µs to 6.89 µs) |
| `contact/readout/format_samples` | 1.54 µs (1.54 µs to 1.54 µs) |
| `core/mesh/bvh_build_64k_triangles` | 5.56 ms (5.55 ms to 5.57 ms) |
| `core/mesh/ray_pick_warm_bvh` | 1.02 µs (1.02 µs to 1.02 µs) |
| `formats/ply/binary_read_32k_triangles` | 3.38 ms (3.37 ms to 3.40 ms) |
| `formats/stl/binary_read_32k_triangles` | 5.26 ms (5.22 ms to 5.30 ms) |
| `mesh_edit/bridge_split/torus_48x24` | 5.27 ms (4.72 ms to 5.88 ms) |
| `mesh_edit/fill_holes/grid_96` | 6.88 ms (6.85 ms to 6.92 ms) |
| `mesh_edit/plane_section/sphere_80x120` | 317.56 µs (293.57 µs to 338.56 µs) |
| `mesh_edit/repair/grid_96_hole` | 21.70 ms (21.57 ms to 21.82 ms) |
| `render/scene/prepared_sources_32_layers` | 633 ns (632 ns to 635 ns) |
| `render/scene/updates_pack_32_layers` | 684 ns (682 ns to 686 ns) |
| `render/uniforms/camera_and_cut_pack` | 265 ns (243 ns to 287 ns) |
| `render/uniforms/contact_field_texels_pack_9k` | 12.78 µs (10.80 µs to 14.44 µs) |
| `render/uniforms/mesh_contact_pack_64_layers` | 86 ns (84 ns to 89 ns) |
| `sculpt/dab/one_deposit_28k_triangles` | 1.40 ms (1.34 ms to 1.48 ms) |
| `thumbnail/fast/obj_decode_64_grid` | 3.60 ms (3.57 ms to 3.64 ms) |
| `thumbnail/fast/stl_decode_160_grid` | 11.42 ms (11.21 ms to 11.63 ms) |
| `thumbnail/format/inference_samples` | 4.56 µs (4.53 µs to 4.62 µs) |
| `thumbnail/placeholder/corrupt_128` | 905.37 µs (884.63 µs to 929.03 µs) |
<!-- BENCHMARKS:END -->

Run the suite on a quiet machine, then refresh the table above:

```bash
cargo bench --workspace --all-features --locked --bench '*'
python3 scripts/render-benchmarks.py --markdown docs/benchmarks.md
```

Individual crates can be run with `cargo bench -p <crate> --bench <name>`.
Benchmark fixtures are generated deterministically in the bench source; no
private scan or fixture file is required. Criterion writes its HTML report
and JSON estimates under `target/criterion`. The nightly benchmark workflow
saves a baseline artifact, exports it with `critcmp`, and runs
`scripts/check-bench-regressions.py`. A benchmark that regresses by more than
10% for three consecutive nightly runs fails that step and opens or updates an
issue labelled `benchmark` with the comparison artifact attached.
