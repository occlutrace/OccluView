//! Large fixture builders, temp-file writers and outlier meshes for `render_thumb` tests.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use glam::Vec3;
use occluview_core::{CoreError, Mesh, MeshBuilder, Vertex};

pub(crate) fn large_colored_obj_tiles(min_bytes: usize) -> Vec<u8> {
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
            let _ignored = writeln!(out, "v {} {} {} {} {} {}", x + dx, y + dy, z + dz, r, g, b);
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
            let _ignored = writeln!(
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

/// OBJ whose face lines precede the vertices they reference.
pub(crate) fn obj_with_early_faces(min_bytes: usize) -> Vec<u8> {
    let mut out = String::with_capacity(min_bytes + (min_bytes / 8).max(1024));
    out.push_str("# OccluView OBJ thumbnail stress fixture\n");
    out.push_str("mtllib missing-materials.mtl\nusemtl scan\n");
    let mut base_index = 1u32;
    let mut tile = 0u32;
    while out.len() < min_bytes {
        let _ignored = writeln!(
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
            let _ignored = writeln!(out, "vt {dx} {dy}");
            let _ignored = writeln!(out, "v {} {} {} {} {} {}", x + dx, y + dy, z, r, g, b);
        }
        base_index += 3;
        tile += 1;
    }
    out.into_bytes()
}

pub(crate) fn noisy_obj_with_early_faces(min_bytes: usize) -> Vec<u8> {
    let mut out = Vec::from(&b"\xef\xbb\xbf# scanner metadata "[..]);
    out.extend_from_slice(&[0xff, 0xfe, b'\n']);
    let body_target = min_bytes.saturating_sub(out.len());
    out.extend_from_slice(&obj_with_early_faces(body_target));
    while out.len() < min_bytes {
        out.extend_from_slice(b"# thumbnail padding\n");
    }
    out
}

pub(crate) fn unique_fixture_id() -> String {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let sequence = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    format!("{}-{nanos}-{sequence}", std::process::id())
}

pub(crate) fn write_temp_fixture(extension: &str, bytes: &[u8]) -> PathBuf {
    let unique = unique_fixture_id();
    let path = std::env::temp_dir().join(format!(
        "occluview-shell-full-fidelity-{unique}.{extension}"
    ));
    fs::write(&path, bytes).expect("write temp fixture");
    path
}

pub(crate) fn write_mixed_folder_fixture(name: &str, bytes: &[u8]) -> PathBuf {
    let unique = unique_fixture_id();
    let path = std::env::temp_dir().join(format!("occluview-mixed-folder-{unique}-{name}"));
    fs::write(&path, bytes).expect("write mixed folder fixture");
    path
}

#[test]
fn concurrent_fixture_writes_use_distinct_paths() {
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(16));
    let handles: Vec<_> = (0..16)
        .map(|_| {
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                write_temp_fixture("stl", b"x")
            })
        })
        .collect();
    let paths: Vec<PathBuf> = handles
        .into_iter()
        .map(|handle| handle.join().expect("fixture writer thread"))
        .collect();
    for (index, path) in paths.iter().enumerate() {
        for other in &paths[index + 1..] {
            assert_ne!(path, other, "concurrent fixture writes shared a path");
        }
    }
    for path in paths {
        drop(fs::remove_file(path));
    }
}

/// Write `mesh.obj`, `material.mtl` and `image.png` under `root`; returns the OBJ path.
pub(crate) fn write_obj_bundle(root: &Path, obj: &[u8], image_bytes: &[u8]) -> PathBuf {
    fs::create_dir_all(root).expect("create OBJ fixture directory");
    fs::write(
        root.join("material.mtl"),
        b"newmtl Dental\nmap_Kd image.png\n",
    )
    .expect("write OBJ material");
    fs::write(root.join("image.png"), image_bytes).expect("write OBJ image");
    let path = root.join("mesh.obj");
    fs::write(&path, obj).expect("write OBJ primary");
    path
}

/// Write `mesh.ply` and `atlas.png` under `root`; returns the PLY path.
pub(crate) fn write_ply_bundle(root: &Path, ply: &[u8], atlas_bytes: &[u8]) -> PathBuf {
    fs::create_dir_all(root).expect("create PLY fixture directory");
    fs::write(root.join("atlas.png"), atlas_bytes).expect("write PLY atlas");
    let path = root.join("mesh.ply");
    fs::write(&path, ply).expect("write PLY primary");
    path
}

pub(crate) fn colored_ply_cube() -> &'static [u8] {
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

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture dimensions and float coordinates are bounded by fixture byte targets"
)]
pub(crate) fn large_binary_ply_point_grid(min_bytes: usize) -> Vec<u8> {
    const ROW_BYTES: usize = (4 * 3) + 3;
    const HEADER_RESERVE: usize = 256;

    let vertex_count = min_bytes.div_ceil(ROW_BYTES).saturating_add(4_096).max(1);
    let mut out = Vec::with_capacity(HEADER_RESERVE + vertex_count * ROW_BYTES);
    out.extend_from_slice(b"ply\n");
    out.extend_from_slice(b"format binary_little_endian 1.0\n");
    drop(writeln!(out, "element vertex {vertex_count}"));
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

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture dimensions and float coordinates are bounded by fixture byte targets"
)]
pub(crate) fn large_binary_ply_surface_grid(min_bytes: usize) -> Vec<u8> {
    const VERTEX_ROW_BYTES: usize = (4 * 3) + 3;
    const FACE_ROW_BYTES: usize = 1 + (4 * 3);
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
            drop(writeln!(out, "element vertex {vertex_count}"));
            out.extend_from_slice(b"property float x\n");
            out.extend_from_slice(b"property float y\n");
            out.extend_from_slice(b"property float z\n");
            out.extend_from_slice(b"property uchar red\n");
            out.extend_from_slice(b"property uchar green\n");
            out.extend_from_slice(b"property uchar blue\n");
            drop(writeln!(out, "element face {face_count}"));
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

pub(crate) fn point_cluster_with_outlier() -> Result<Mesh, CoreError> {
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
