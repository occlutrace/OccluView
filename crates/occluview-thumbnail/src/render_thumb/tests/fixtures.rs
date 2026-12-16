//! Input fixtures for the `render_thumb` tests: STL, OBJ, PLY and GLB bytes, temp-file
//! writers, and the outlier mesh used by the framing tests.

use occluview_core::test_support::{
    append_binary_stl_facet, append_binary_stl_triangle, minimal_triangle_glb_chunks,
};
use std::fmt::Write as _;

mod large;

pub(super) use large::{
    colored_ply_cube, large_binary_ply_point_grid, large_binary_ply_surface_grid,
    large_colored_obj_tiles, noisy_obj_with_early_faces, obj_with_early_faces,
    point_cluster_with_outlier, unique_fixture_id, write_mixed_folder_fixture, write_obj_bundle,
    write_ply_bundle, write_temp_fixture,
};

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

pub(super) fn tag_stl_header(bytes: &mut [u8], tag: &[u8]) {
    bytes[..tag.len()].copy_from_slice(tag);
}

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

/// Binary STL of a tessellated 30 mm plane with at least `min_bytes`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture dimensions and float coordinates are bounded by fixture byte targets"
)]
pub(super) fn large_binary_stl_tessellated_plane(min_bytes: usize) -> Vec<u8> {
    const SPAN_MM: f32 = 30.0;
    const TRIANGLE_BYTES: usize = 50;

    let cell_target = min_bytes.saturating_sub(84).div_ceil(2 * TRIANGLE_BYTES);
    let side_cells = (cell_target as f64).sqrt().ceil().max(1.0) as u32;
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

#[test]
fn tessellated_plane_covers_requested_min_bytes() {
    for min_bytes in [185, 1000] {
        assert!(large_binary_stl_tessellated_plane(min_bytes).len() >= min_bytes);
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture dimensions and float coordinates are bounded by fixture byte targets"
)]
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

fn append_counted_binary_stl_facet(out: &mut Vec<u8>, a: [f32; 3], b: [f32; 3], c: [f32; 3]) {
    let count = u32::from_le_bytes(out[80..84].try_into().expect("stl count field")) + 1;
    out[80..84].copy_from_slice(&count.to_le_bytes());
    append_binary_stl_facet(out, [0.0, 0.0, 1.0], a, b, c);
}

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

#[allow(
    clippy::cast_possible_truncation,
    reason = "fixture triangle arithmetic stays within its bounded byte target"
)]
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

pub(super) fn all_degenerate_binary_stl() -> Vec<u8> {
    let mut out = vec![0u8; 84];
    let header = b"OccluView all-degenerate STL";
    out[..header.len()].copy_from_slice(header);
    let mut count = 0u32;
    for i in 0..64u32 {
        let point = [i as f32 * 0.1, 0.0, i as f32 * 0.2];
        append_binary_stl_facet(&mut out, [0.0, 0.0, 1.0], point, point, point);
        count += 1;
    }
    for _ in 0..8 {
        let nan = [f32::NAN, f32::NAN, f32::NAN];
        append_binary_stl_facet(&mut out, [0.0, 0.0, 1.0], nan, nan, nan);
        count += 1;
    }
    out[80..84].copy_from_slice(&count.to_le_bytes());
    out
}

/// Minimal ASCII OBJ with one triangle facing +Z.
pub(super) fn triangle_obj() -> &'static [u8] {
    b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"
}

pub(super) fn obj_grid_surface_with_far_outlier(side: usize) -> Vec<u8> {
    let mut out = String::with_capacity(side * side * 24);
    let step = 20.0 / side as f32;
    for row in 0..side {
        for col in 0..side {
            let _ignored = writeln!(out, "v {} 0 {}", col as f32 * step, row as f32 * step);
        }
    }
    let base = side * side;
    let _ignored = writeln!(out, "v 1000000 1000000 1000000");
    let _ignored = writeln!(out, "v 1000001 1000000 1000000");
    let _ignored = writeln!(out, "v 1000000 1000001 1000000");
    let vid = |row: usize, col: usize| row * side + col + 1;
    for row in 0..side - 1 {
        for col in 0..side - 1 {
            let _ignored = writeln!(
                out,
                "f {} {} {}",
                vid(row, col),
                vid(row, col + 1),
                vid(row + 1, col + 1)
            );
            let _ignored = writeln!(
                out,
                "f {} {} {}",
                vid(row, col),
                vid(row + 1, col + 1),
                vid(row + 1, col)
            );
        }
    }
    let _ignored = writeln!(out, "f {} {} {}", base + 1, base + 2, base + 3);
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
