//! Input fixtures for the `render_thumb` tests: binary STL, OBJ, PLY and GLB bytes,
//! temp-file writers, and the outlier mesh used by the framing tests.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use glam::Vec3;
use occluview_core::test_support::{
    append_binary_stl_facet, append_binary_stl_triangle, minimal_triangle_glb_chunks,
};
use occluview_core::{CoreError, Mesh, MeshBuilder, Vertex};

pub(super) fn binary_stl_cube() -> Vec<u8> {
    let vertices: [[f32; 3]; 8] = [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ];
    let triangles: [([f32; 3], [usize; 3]); 12] = [
        ([0.0, 0.0, -1.0], [0, 2, 1]),
        ([0.0, 0.0, -1.0], [0, 3, 2]),
        ([0.0, 0.0, 1.0], [4, 5, 6]),
        ([0.0, 0.0, 1.0], [4, 6, 7]),
        ([0.0, -1.0, 0.0], [0, 1, 5]),
        ([0.0, -1.0, 0.0], [0, 5, 4]),
        ([1.0, 0.0, 0.0], [1, 2, 6]),
        ([1.0, 0.0, 0.0], [1, 6, 5]),
        ([0.0, 1.0, 0.0], [2, 3, 7]),
        ([0.0, 1.0, 0.0], [2, 7, 6]),
        ([-1.0, 0.0, 0.0], [3, 0, 4]),
        ([-1.0, 0.0, 0.0], [3, 4, 7]),
    ];

    let mut out = vec![0u8; 84];
    out[..18].copy_from_slice(b"OccluView cube STL");
    out[80..84].copy_from_slice(&12u32.to_le_bytes());
    for (normal, idx) in triangles {
        append_binary_stl_facet(
            &mut out,
            normal,
            vertices[idx[0]],
            vertices[idx[1]],
            vertices[idx[2]],
        );
    }
    out
}

/// Overwrite the first `tag.len()` bytes of the STL header with `tag` so each test can
/// claim its own content and stream cache keys. Panics when `bytes` is shorter than `tag`.
pub(super) fn tag_stl_header(bytes: &mut [u8], tag: &[u8]) {
    bytes[..tag.len()].copy_from_slice(tag);
}

/// Binary STL of `triangle_count` small coplanar triangles on a 64-column grid.
pub(super) fn dense_binary_stl_strip(triangle_count: u32) -> Vec<u8> {
    let mut out = vec![0u8; 84];
    let header = b"OccluView dense strip STL";
    out[..header.len()].copy_from_slice(header);
    out[80..84].copy_from_slice(&triangle_count.to_le_bytes());
    for index in 0..triangle_count {
        let x = (index % 64) as f32 * 0.08;
        let z = (index / 64) as f32 * 0.08;
        let triangle = [0.0, 1.0, 0.0, x, 0.0, z, x + 0.06, 0.0, z, x, 0.0, z + 0.06];
        append_binary_stl_triangle(&mut out, &triangle);
    }
    out
}

/// Binary STL of a tessellated 30 mm plane with at least `min_bytes`; triangles share edges, so it stays solid.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(super) fn large_binary_stl_tessellated_plane(min_bytes: usize) -> Vec<u8> {
    const SPAN_MM: f32 = 30.0;
    const TRIANGLE_BYTES: usize = 50;

    let triangle_target = (min_bytes.saturating_sub(84) / TRIANGLE_BYTES).max(2);
    let side_cells = ((triangle_target / 2) as f64).sqrt().ceil().max(1.0) as u32;
    let cell_size = SPAN_MM / side_cells as f32;

    let mut out = vec![0u8; 84];
    let header = b"OccluView dense tessellated plane STL";
    out[..header.len()].copy_from_slice(header);

    let mut triangle_count = 0u32;
    for row in 0..side_cells {
        for col in 0..side_cells {
            let x0 = col as f32 * cell_size;
            let x1 = x0 + cell_size;
            let z0 = row as f32 * cell_size;
            let z1 = z0 + cell_size;
            append_binary_stl_facet(
                &mut out,
                [0.0, 1.0, 0.0],
                [x0, 0.0, z0],
                [x1, 0.0, z0],
                [x1, 0.0, z1],
            );
            append_binary_stl_facet(
                &mut out,
                [0.0, 1.0, 0.0],
                [x0, 0.0, z0],
                [x1, 0.0, z1],
                [x0, 0.0, z1],
            );
            triangle_count += 2;
        }
    }
    out[80..84].copy_from_slice(&triangle_count.to_le_bytes());
    out
}

/// Binary STL UV sphere with at least `min_bytes`; its filled-disc silhouette exposes interior gaps.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(super) fn dense_binary_stl_sphere(min_bytes: usize) -> Vec<u8> {
    let triangle_target = (min_bytes.saturating_sub(84) / 50).max(8);
    let stacks = ((triangle_target as f64 / 4.0).sqrt().ceil() as usize).max(4);
    let slices = stacks * 2;
    let radius = 10.0_f32;
    let point = |i: usize, j: usize| -> [f32; 3] {
        let phi = std::f32::consts::PI * i as f32 / stacks as f32;
        let theta = 2.0 * std::f32::consts::PI * j as f32 / slices as f32;
        [
            radius * phi.sin() * theta.cos(),
            radius * phi.cos(),
            radius * phi.sin() * theta.sin(),
        ]
    };

    let mut out = vec![0u8; 84];
    let header = b"OccluView dense sphere STL";
    out[..header.len()].copy_from_slice(header);
    let mut triangle_count = 0u32;
    for i in 0..stacks {
        for j in 0..slices {
            let a = point(i, j);
            let b = point(i + 1, j);
            let c = point(i + 1, j + 1);
            let d = point(i, j + 1);
            let normal = [0.0, 0.0, 1.0];
            append_binary_stl_facet(&mut out, normal, a, b, c);
            append_binary_stl_facet(&mut out, normal, a, c, d);
            triangle_count += 2;
        }
    }
    out[80..84].copy_from_slice(&triangle_count.to_le_bytes());
    out
}

/// Append one +Z facet and advance the little-endian triangle count at bytes 80..84.
fn append_counted_binary_stl_facet(out: &mut Vec<u8>, a: [f32; 3], b: [f32; 3], c: [f32; 3]) {
    let count = u32::from_le_bytes(out[80..84].try_into().expect("stl count field")) + 1;
    out[80..84].copy_from_slice(&count.to_le_bytes());
    append_binary_stl_facet(out, [0.0, 0.0, 1.0], a, b, c);
}

/// Dense sphere plus one outlier at 1e6 mm on every axis.
pub(super) fn dense_binary_stl_sphere_with_far_outlier(min_bytes: usize) -> Vec<u8> {
    let mut out = dense_binary_stl_sphere(min_bytes);
    append_counted_binary_stl_facet(
        &mut out,
        [1.0e6, 1.0e6, 1.0e6],
        [1.0e6 + 1.0, 1.0e6, 1.0e6],
        [1.0e6, 1.0e6 + 1.0, 1.0e6],
    );
    out
}

/// Dense sphere with NaN and infinite corners in about 0.2% of triangles.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn dense_binary_stl_sphere_with_nonfinite(min_bytes: usize) -> Vec<u8> {
    const HEADER: usize = 84;
    const RECORD: usize = 50;
    const NORMAL_BYTES: usize = 12;
    let mut out = dense_binary_stl_sphere(min_bytes);
    let count = u32::from_le_bytes(out[80..84].try_into().expect("stl count field")) as usize;
    let poison = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    for (nth, triangle_index) in (0..count).step_by(500).enumerate() {
        let corner_x = HEADER + triangle_index * RECORD + NORMAL_BYTES;
        out[corner_x..corner_x + 4].copy_from_slice(&poison[nth % poison.len()].to_le_bytes());
    }
    out
}

/// Dense sphere plus micro-scale (1e-3 mm) triangles and one far (1e6 mm) outlier.
pub(super) fn dense_binary_stl_huge_coordinate_range(min_bytes: usize) -> Vec<u8> {
    let mut out = dense_binary_stl_sphere(min_bytes);
    for _ in 0..8 {
        append_counted_binary_stl_facet(
            &mut out,
            [1.0e-3, 1.0e-3, 1.0e-3],
            [2.0e-3, 1.0e-3, 1.0e-3],
            [1.0e-3, 2.0e-3, 1.0e-3],
        );
    }
    append_counted_binary_stl_facet(
        &mut out,
        [1.0e6, 1.0e6, 1.0e6],
        [1.0e6 + 1.0, 1.0e6, 1.0e6],
        [1.0e6, 1.0e6 + 1.0, 1.0e6],
    );
    out
}

/// Zero-area triangles along a line plus non-finite triangles; nothing rasterizes.
pub(super) fn all_degenerate_binary_stl() -> Vec<u8> {
    let mut out = vec![0u8; 84];
    let header = b"OccluView all-degenerate STL";
    out[..header.len()].copy_from_slice(header);
    let mut count = 0u32;
    for i in 0..64u32 {
        let point = [i as f32 * 0.1, 0.0, i as f32 * 0.2];
        append_binary_stl_facet(
            &mut out,
            [0.0, 0.0, 1.0],
            point,
            point,
            point,
        );
        count += 1;
    }
    for _ in 0..8 {
        let nan = [f32::NAN, f32::NAN, f32::NAN];
        append_binary_stl_facet(
            &mut out,
            [0.0, 0.0, 1.0],
            nan,
            nan,
            nan,
        );
        count += 1;
    }
    out[80..84].copy_from_slice(&count.to_le_bytes());
    out
}

/// A `side x side` OBJ grid plane plus one far outlier triangle at 1e6 mm.
pub(super) fn obj_grid_surface_with_far_outlier(side: usize) -> Vec<u8> {
    let mut out = String::with_capacity(side * side * 24);
    let step = 20.0 / side as f32;
    for row in 0..side {
        for col in 0..side {
            let _ = writeln!(out, "v {} 0 {}", col as f32 * step, row as f32 * step);
        }
    }
    let base = side * side;
    let _ = writeln!(out, "v 1000000 1000000 1000000");
    let _ = writeln!(out, "v 1000001 1000000 1000000");
    let _ = writeln!(out, "v 1000000 1000001 1000000");
    let vid = |row: usize, col: usize| row * side + col + 1;
    for row in 0..side - 1 {
        for col in 0..side - 1 {
            let _ = writeln!(
                out,
                "f {} {} {}",
                vid(row, col),
                vid(row, col + 1),
                vid(row + 1, col + 1)
            );
            let _ = writeln!(
                out,
                "f {} {} {}",
                vid(row, col),
                vid(row + 1, col + 1),
                vid(row + 1, col)
            );
        }
    }
    let _ = writeln!(out, "f {} {} {}", base + 1, base + 2, base + 3);
    out.into_bytes()
}

pub(super) fn colored_obj_cube() -> String {
    [
        "v -1 -1 -1 220 180 105",
        "v 1 -1 -1 215 170 96",
        "v 1 1 -1 205 160 88",
        "v -1 1 -1 210 166 92",
        "v -1 -1 1 235 196 122",
        "v 1 -1 1 226 184 112",
        "v 1 1 1 218 176 104",
        "v -1 1 1 230 190 118",
        "f 1 3 2",
        "f 1 4 3",
        "f 5 6 7",
        "f 5 7 8",
        "f 1 2 6",
        "f 1 6 5",
        "f 2 3 7",
        "f 2 7 6",
        "f 3 4 8",
        "f 3 8 7",
        "f 4 1 5",
        "f 4 5 8",
        "",
    ]
    .join("\n")
}

pub(super) fn one_triangle_glb() -> Vec<u8> {
    let (json, bin) = minimal_triangle_glb_chunks();
    build_test_glb(json, &bin)
}

fn build_test_glb(json: &[u8], bin: &[u8]) -> Vec<u8> {
    let json_padded_len = align4(json.len());
    let bin_padded_len = align4(bin.len());
    let total_len = 12
        + 8
        + json_padded_len
        + if bin.is_empty() {
            0
        } else {
            8 + bin_padded_len
        };
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(
        &u32::try_from(total_len)
            .expect("test GLB length fits u32")
            .to_le_bytes(),
    );
    out.extend_from_slice(
        &u32::try_from(json_padded_len)
            .expect("test GLB JSON length fits u32")
            .to_le_bytes(),
    );
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(json);
    out.resize(out.len() + (json_padded_len - json.len()), b' ');
    if !bin.is_empty() {
        out.extend_from_slice(
            &u32::try_from(bin_padded_len)
                .expect("test GLB BIN length fits u32")
                .to_le_bytes(),
        );
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(bin);
        out.resize(out.len() + (bin_padded_len - bin.len()), 0);
    }
    out
}

const fn align4(n: usize) -> usize {
    (n + 3) & !3
}

pub(super) fn large_colored_obj_tiles(min_bytes: usize) -> Vec<u8> {
    let mut out = String::with_capacity(min_bytes + (min_bytes / 8).max(1024));
    let mut base_index = 1u32;
    let mut tile = 0u32;
    while out.len() <= min_bytes {
        let x = (tile % 256) as i32 * 3;
        let y = (tile / 256) as i32 * 3;
        let z = (tile % 11) as i32;
        for (dx, dy, dz, r, g, b) in [
            (0, 0, 0, 220, 180, 105),
            (1, 0, 0, 215, 170, 96),
            (1, 1, 0, 205, 160, 88),
            (0, 1, 0, 210, 166, 92),
            (0, 0, 1, 235, 196, 122),
            (1, 0, 1, 226, 184, 112),
            (1, 1, 1, 218, 176, 104),
            (0, 1, 1, 230, 190, 118),
        ] {
            let _ = writeln!(out, "v {} {} {} {} {} {}", x + dx, y + dy, z + dz, r, g, b);
        }
        for (a, b, c) in [
            (0, 2, 1),
            (0, 3, 2),
            (4, 5, 6),
            (4, 6, 7),
            (0, 1, 5),
            (0, 5, 4),
            (1, 2, 6),
            (1, 6, 5),
            (2, 3, 7),
            (2, 7, 6),
            (3, 0, 4),
            (3, 4, 7),
        ] {
            let _ = writeln!(
                out,
                "f {} {} {}",
                base_index + a,
                base_index + b,
                base_index + c
            );
        }
        base_index += 8;
        tile += 1;
    }
    out.into_bytes()
}

/// OBJ whose face lines precede the vertices they reference, so canonical readers reject it
/// and the fast surrogate must recover the surface.
pub(super) fn obj_with_early_faces(min_bytes: usize) -> Vec<u8> {
    let mut out = String::with_capacity(min_bytes + (min_bytes / 8).max(1024));
    out.push_str("# OccluView OBJ thumbnail stress fixture\n");
    out.push_str("mtllib missing-materials.mtl\nusemtl scan\n");
    let mut base_index = 1u32;
    let mut tile = 0u32;
    while out.len() < min_bytes {
        let _ = writeln!(
            out,
            "f {}/{} {}/{} {}/{}",
            base_index,
            base_index,
            base_index + 1,
            base_index + 1,
            base_index + 2,
            base_index + 2
        );
        let x = (tile % 192) as f32 * 0.25;
        let y = (tile / 192) as f32 * 0.25;
        let z = (tile % 17) as f32 * 0.02;
        for (dx, dy, r, g, b) in [
            (0.0, 0.0, 220, 180, 105),
            (0.18, 0.0, 215, 170, 96),
            (0.0, 0.18, 235, 196, 122),
        ] {
            let _ = writeln!(out, "vt {dx} {dy}");
            let _ = writeln!(out, "v {} {} {} {} {} {}", x + dx, y + dy, z, r, g, b);
        }
        base_index += 3;
        tile += 1;
    }
    out.into_bytes()
}

/// `obj_with_early_faces` behind a UTF-8 BOM and an invalid byte pair, padded to `min_bytes`.
pub(super) fn noisy_obj_with_early_faces(min_bytes: usize) -> Vec<u8> {
    let mut out = Vec::from(&b"\xef\xbb\xbf# scanner metadata "[..]);
    out.extend_from_slice(&[0xff, 0xfe, b'\n']);
    let body_target = min_bytes.saturating_sub(out.len());
    out.extend_from_slice(&obj_with_early_faces(body_target));
    while out.len() < min_bytes {
        out.extend_from_slice(b"# thumbnail padding\n");
    }
    out
}

pub(super) fn write_temp_fixture(extension: &str, bytes: &[u8]) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let path = std::env::temp_dir().join(format!(
        "occluview-shell-full-fidelity-{unique}.{extension}"
    ));
    fs::write(&path, bytes).expect("write temp fixture");
    path
}

pub(super) fn write_mixed_folder_fixture(name: &str, bytes: &[u8]) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let path = std::env::temp_dir().join(format!("occluview-mixed-folder-{unique}-{name}"));
    fs::write(&path, bytes).expect("write mixed folder fixture");
    path
}

/// Write `obj` as `mesh.obj`, a `material.mtl` naming `image.png`, and `image.png` holding
/// `image_bytes` under `root`; creates `root` and returns the OBJ path.
pub(super) fn write_obj_bundle(root: &Path, obj: &[u8], image_bytes: &[u8]) -> PathBuf {
    fs::create_dir_all(root).expect("create OBJ fixture directory");
    fs::write(root.join("material.mtl"), b"newmtl Dental\nmap_Kd image.png\n")
        .expect("write OBJ material");
    fs::write(root.join("image.png"), image_bytes).expect("write OBJ image");
    let path = root.join("mesh.obj");
    fs::write(&path, obj).expect("write OBJ primary");
    path
}

/// Write `ply` as `mesh.ply` next to `atlas.png` holding `atlas_bytes` under `root`;
/// creates `root` and returns the PLY path.
pub(super) fn write_ply_bundle(root: &Path, ply: &[u8], atlas_bytes: &[u8]) -> PathBuf {
    fs::create_dir_all(root).expect("create PLY fixture directory");
    fs::write(root.join("atlas.png"), atlas_bytes).expect("write PLY atlas");
    let path = root.join("mesh.ply");
    fs::write(&path, ply).expect("write PLY primary");
    path
}

pub(super) fn colored_ply_cube() -> &'static [u8] {
    br"ply
format ascii 1.0
element vertex 8
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
element face 12
property list uchar int vertex_indices
end_header
-1 -1 -1 220 180 105
1 -1 -1 215 170 96
1 1 -1 205 160 88
-1 1 -1 210 166 92
-1 -1 1 235 196 122
1 -1 1 226 184 112
1 1 1 218 176 104
-1 1 1 230 190 118
3 0 2 1
3 0 3 2
3 4 5 6
3 4 6 7
3 0 1 5
3 0 5 4
3 1 2 6
3 1 6 5
3 2 3 7
3 2 7 6
3 3 0 4
3 3 4 7
"
}

/// Binary little-endian PLY point cloud with at least `min_bytes`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(super) fn large_binary_ply_point_grid(min_bytes: usize) -> Vec<u8> {
    const ROW_BYTES: usize = (4 * 3) + 3; // x,y,z f32 + r,g,b uchar
    const HEADER_RESERVE: usize = 256;

    // Headroom so the header bytes never push the total under `min_bytes`.
    let vertex_count = min_bytes.div_ceil(ROW_BYTES).saturating_add(4_096).max(1);
    let mut out = Vec::with_capacity(HEADER_RESERVE + vertex_count * ROW_BYTES);
    out.extend_from_slice(b"ply\n");
    out.extend_from_slice(b"format binary_little_endian 1.0\n");
    let _ = writeln!(out, "element vertex {vertex_count}");
    out.extend_from_slice(b"property float x\n");
    out.extend_from_slice(b"property float y\n");
    out.extend_from_slice(b"property float z\n");
    out.extend_from_slice(b"property uchar red\n");
    out.extend_from_slice(b"property uchar green\n");
    out.extend_from_slice(b"property uchar blue\n");
    out.extend_from_slice(b"end_header\n");

    let side = (vertex_count as f64).sqrt().ceil().max(1.0) as usize;
    for index in 0..vertex_count {
        let row = (index / side) as f32;
        let col = (index % side) as f32;
        let x = col * 0.05;
        let z = row * 0.05;
        out.extend_from_slice(&x.to_le_bytes());
        out.extend_from_slice(&0.0_f32.to_le_bytes());
        out.extend_from_slice(&z.to_le_bytes());
        out.extend_from_slice(&[210, 180, 120]);
    }
    out
}

/// Binary `little_endian` PLY surface with a real `face` element, at least `min_bytes`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(super) fn large_binary_ply_surface_grid(min_bytes: usize) -> Vec<u8> {
    const VERTEX_ROW_BYTES: usize = (4 * 3) + 3; // x,y,z f32 + r,g,b uchar
    const FACE_ROW_BYTES: usize = 1 + (4 * 3); // count uchar + 3 int indices
    const HEADER_RESERVE: usize = 256;

    // Two triangles per quad; grow until the packed bytes clear `min_bytes`.
    let mut side = 64usize;
    loop {
        let vertex_count = side * side;
        let quads = (side - 1) * (side - 1);
        let face_count = quads * 2;
        let packed = vertex_count * VERTEX_ROW_BYTES + face_count * FACE_ROW_BYTES;
        if packed >= min_bytes {
            let mut out = Vec::with_capacity(HEADER_RESERVE + packed);
            out.extend_from_slice(b"ply\n");
            out.extend_from_slice(b"format binary_little_endian 1.0\n");
            let _ = writeln!(out, "element vertex {vertex_count}");
            out.extend_from_slice(b"property float x\n");
            out.extend_from_slice(b"property float y\n");
            out.extend_from_slice(b"property float z\n");
            out.extend_from_slice(b"property uchar red\n");
            out.extend_from_slice(b"property uchar green\n");
            out.extend_from_slice(b"property uchar blue\n");
            let _ = writeln!(out, "element face {face_count}");
            out.extend_from_slice(b"property list uchar int vertex_indices\n");
            out.extend_from_slice(b"end_header\n");

            for index in 0..vertex_count {
                let row = (index / side) as f32;
                let col = (index % side) as f32;
                out.extend_from_slice(&(col * 0.05).to_le_bytes());
                out.extend_from_slice(&0.0_f32.to_le_bytes());
                out.extend_from_slice(&(row * 0.05).to_le_bytes());
                out.extend_from_slice(&[210, 180, 120]);
            }
            for r in 0..side - 1 {
                for c in 0..side - 1 {
                    let a = (r * side + c) as u32;
                    let b = a + 1;
                    let d = ((r + 1) * side + c) as u32;
                    let e = d + 1;
                    out.push(3);
                    out.extend_from_slice(&a.to_le_bytes());
                    out.extend_from_slice(&b.to_le_bytes());
                    out.extend_from_slice(&e.to_le_bytes());
                    out.push(3);
                    out.extend_from_slice(&a.to_le_bytes());
                    out.extend_from_slice(&e.to_le_bytes());
                    out.extend_from_slice(&d.to_le_bytes());
                }
            }
            return out;
        }
        side += 64;
    }
}

pub(super) fn point_cluster_with_outlier() -> Result<Mesh, CoreError> {
    let mut builder = MeshBuilder::new().with_name("outlier-cluster");
    for row in 0_u16..10 {
        for column in 0_u16..16 {
            let cluster_x = f32::from(column) * 0.12;
            let cluster_z = f32::from(row) * 0.12;
            let vertex_a = builder
                .push_vertex(Vertex::at(Vec3::new(cluster_x, 0.0, cluster_z)).with_normal(Vec3::Y));
            let vertex_b = builder.push_vertex(
                Vertex::at(Vec3::new(cluster_x + 0.08, 0.0, cluster_z)).with_normal(Vec3::Y),
            );
            let vertex_c = builder.push_vertex(
                Vertex::at(Vec3::new(cluster_x, 0.0, cluster_z + 0.08)).with_normal(Vec3::Y),
            );
            builder.push_triangle(vertex_a, vertex_b, vertex_c);
        }
    }

    let outlier = builder.push_vertex(Vertex::at(Vec3::new(80.0, 0.0, 80.0)).with_normal(Vec3::Y));
    let near_outlier_a =
        builder.push_vertex(Vertex::at(Vec3::new(80.1, 0.0, 80.0)).with_normal(Vec3::Y));
    let near_outlier_b =
        builder.push_vertex(Vertex::at(Vec3::new(80.0, 0.0, 80.1)).with_normal(Vec3::Y));
    builder.push_triangle(outlier, near_outlier_a, near_outlier_b);

    builder.build()
}
