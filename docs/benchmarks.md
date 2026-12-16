# Benchmarks

Measured with Criterion 0.8.2 in the `bench` release profile on the home
compute node (AMD Ryzen 5 5500, 6 cores and 12 threads, Linux, CPU-only).
Values are the Criterion estimate with its 95% confidence interval and are
indicative single-machine numbers, not hard guarantees.

| Benchmark | Fixture | Time |
| --- | --- | --- |
| `mesh_bvh_build_64k_triangles` | 180x180 grid, 64,082 triangles | 5.69 ms (5.68 to 5.71 ms) |
| `mesh_ray_pick_warm_bvh` | one ray into that grid after BVH build | 918 ns (916 to 919 ns) |
| `stl_binary_read_32k_triangles` | binary STL, 32,258 triangles | 5.76 ms (5.74 to 5.78 ms) |
| `ply_binary_read_32k_triangles` | binary little-endian PLY, 32,258 triangles | 3.51 ms (3.49 to 3.52 ms) |
| `align/local_registration_80x32_surface` | 80x32 curved surface, local search from identity | 48.6 ms (48.2 to 48.9 ms) |
| `sculpt/one_deposit_dab_28k_triangles` | one Deposit dab on a 120x120 grid, 28,322 triangles | 1.44 ms (1.41 to 1.46 ms) |

Run the suite on a quiet machine:

```bash
cargo bench -p occluview-core --bench mesh_bvh
cargo bench -p occluview-formats --bench format_read
cargo bench -p occluview-align --bench registration
cargo bench -p occluview-sculpt --bench sculpt_dab
```

The core and format benchmarks use Criterion's default 3 s warm-up, 5 s
measurement and 100 samples. The align and sculpt benchmarks use 1 s warm-up,
10 s measurement and 10 samples because each iteration is more expensive.
Benchmark fixtures are generated deterministically in the bench source; no
private scan or fixture file is required. Criterion writes its HTML report
under `target/criterion`.
