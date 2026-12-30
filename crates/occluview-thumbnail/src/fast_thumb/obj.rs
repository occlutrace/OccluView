//! Fast OBJ thumbnail path with welded faces or sampled point cloud fallback.

use std::cmp::Ordering;

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_formats::obj::color::ColorChannels;
use occluview_formats::{FormatError, triangulate_polygon};

use super::cluster::{
    CLUSTER_GRID_CELLS, FAST_POINT_CLOUD_TARGET, ROBUST_BOUNDS_SAMPLE_LIMIT, RobustBoundsSampler,
    SurfaceGridCluster, sample_stride,
};
use super::push_finite_point;

/// Read an OBJ surrogate: welded triangles when the file has faces, else sampled points.
/// `Err(Deferred)` leaves the file to the canonical reader.
pub(super) fn fast_obj_thumbnail_mesh(bytes: &[u8]) -> Result<Mesh, FormatError> {
    let text = String::from_utf8_lossy(bytes);
    let (total_vertices, face_records) = obj_vertex_and_face_counts(&text);
    if total_vertices == 0 {
        return Err(FormatError::Malformed {
            format: "OBJ",
            offset: 0,
            reason: "file declares no vertices".to_string(),
        });
    }

    let body = text.trim_start_matches('\u{feff}');
    let bom_len = text.len() - body.len();
    let raw_body = &bytes[bom_len..];
    let mut colors = ColorChannels::default();
    let mut source_vertices = read_obj_vertices(body, raw_body, bom_len, &mut colors)?;
    if let Some(mut unit_colors) = colors.second_pass() {
        source_vertices = read_obj_vertices(body, raw_body, bom_len, &mut unit_colors)?;
    }

    if face_records == 0 {
        return sampled_obj_point_cloud(&source_vertices);
    }

    let (min, max) = obj_robust_bounds(&source_vertices);
    let mut cluster = SurfaceGridCluster::new("OBJ", min, max, CLUSTER_GRID_CELLS);
    cluster_obj_faces(body, raw_body, bom_len, &source_vertices, &mut cluster)?;

    // No renderable surface: defer to the full reader.
    if cluster.triangle_count() == 0 {
        return Err(FormatError::Deferred {
            format: "OBJ",
            reason: "clustered fast surrogate produced no surface; defer to the full reader"
                .to_string(),
        });
    }

    cluster.build()
}

fn read_obj_vertices(
    body: &str,
    raw_body: &[u8],
    bom_len: usize,
    colors: &mut ColorChannels,
) -> Result<Vec<Vertex>, FormatError> {
    let mut source_vertices = Vec::new();
    let mut cursor = bom_len;
    for (line, raw_line) in body
        .split_inclusive('\n')
        .zip(raw_body.split_inclusive(|byte| *byte == b'\n'))
    {
        let line_offset = cursor;
        cursor += raw_line.len();
        let Some((tag, mut tokens)) = obj_line_tokens(line) else {
            continue;
        };
        if tag != "v" {
            continue;
        }
        let vertex = obj_vertex_from_tokens(&mut tokens, colors).ok_or(FormatError::Malformed {
            format: "OBJ",
            offset: line_offset,
            reason: "malformed vertex line".to_string(),
        })?;
        source_vertices.push(vertex);
    }
    Ok(source_vertices)
}

fn cluster_obj_faces(
    body: &str,
    raw_body: &[u8],
    bom_len: usize,
    source_vertices: &[Vertex],
    cluster: &mut SurfaceGridCluster,
) -> Result<(), FormatError> {
    let mut seen_vertices = 0usize;
    let mut cursor = bom_len;
    let mut points = Vec::new();
    let mut triangles = Vec::new();
    for (line, raw_line) in body
        .split_inclusive('\n')
        .zip(raw_body.split_inclusive(|byte| *byte == b'\n'))
    {
        let line_offset = cursor;
        cursor += raw_line.len();
        let Some((tag, mut tokens)) = obj_line_tokens(line) else {
            continue;
        };
        if tag == "v" {
            seen_vertices += 1;
            continue;
        }
        if tag != "f" {
            continue;
        }

        let indices = obj_face_indices(&mut tokens, source_vertices.len(), seen_vertices).ok_or(
            FormatError::Malformed {
                format: "OBJ",
                offset: line_offset,
                reason: "malformed face line".to_string(),
            },
        )?;
        points.clear();
        points.extend(
            indices
                .iter()
                .map(|&index| Vec3::from_array(source_vertices[index].position)),
        );
        triangulate_polygon(&points, &mut triangles, "OBJ", line_offset)?;
        for &[a, b, c] in &triangles {
            cluster.push_triangle(
                source_vertices[indices[a]],
                source_vertices[indices[b]],
                source_vertices[indices[c]],
            );
        }
    }
    Ok(())
}

/// Outlier-robust bounds over a strided sample; non-finite positions are skipped.
fn obj_robust_bounds(source_vertices: &[Vertex]) -> (Vec3, Vec3) {
    let stride = sample_stride(source_vertices.len(), ROBUST_BOUNDS_SAMPLE_LIMIT);
    let mut sampler = RobustBoundsSampler::with_capacity(ROBUST_BOUNDS_SAMPLE_LIMIT);
    for vertex in source_vertices.iter().step_by(stride) {
        sampler.push(vertex.position);
    }
    // An empty sample becomes a point box; such a mesh emits no triangles and declines above.
    sampler.finish().unwrap_or((Vec3::ZERO, Vec3::ZERO))
}

fn obj_vertex_and_face_counts(text: &str) -> (usize, usize) {
    let mut vertices = 0usize;
    let mut faces = 0usize;
    for line in text.lines() {
        let Some((tag, _)) = obj_line_tokens(line) else {
            continue;
        };
        match tag {
            "v" => vertices += 1,
            "f" => faces += 1,
            _ => {}
        }
    }
    (vertices, faces)
}

fn obj_line_tokens(line: &str) -> Option<(&str, impl Iterator<Item = &str>)> {
    let line = line
        .trim_start_matches('\u{feff}')
        .split('#')
        .next()
        .unwrap_or(line)
        .trim();
    if line.is_empty() {
        return None;
    }
    let mut tokens = line.split_ascii_whitespace();
    let tag = tokens.next()?;
    Some((tag, tokens))
}

fn obj_face_indices<'a>(
    tokens: &mut impl Iterator<Item = &'a str>,
    vertex_count: usize,
    preceding_vertex_count: usize,
) -> Option<Vec<usize>> {
    let mut indices = Vec::new();
    for token in tokens {
        let head = token.split('/').next()?;
        let raw = head.parse::<i32>().ok()?;
        let index = match raw.cmp(&0) {
            Ordering::Greater => usize::try_from(raw - 1).ok()?,
            Ordering::Less => {
                let from_end = usize::try_from(raw.unsigned_abs()).ok()?;
                preceding_vertex_count.checked_sub(from_end)?
            }
            Ordering::Equal => return None,
        };
        if index >= vertex_count {
            return None;
        }
        indices.push(index);
    }
    Some(indices)
}

fn sampled_obj_point_cloud(source_vertices: &[Vertex]) -> Result<Mesh, FormatError> {
    let stride = sample_stride(source_vertices.len(), FAST_POINT_CLOUD_TARGET);
    let mut builder = MeshBuilder::new()
        .with_name("OBJ")
        .as_point_cloud()
        .reserve(source_vertices.len().div_ceil(stride), 0);

    for (index, vertex) in source_vertices.iter().copied().enumerate() {
        if index % stride == 0 {
            push_finite_point(&mut builder, vertex);
        }
    }

    builder.build_for_preview().map_err(FormatError::Core)
}

fn obj_vertex_from_tokens<'a>(
    tokens: &mut impl Iterator<Item = &'a str>,
    colors: &mut ColorChannels,
) -> Option<Vertex> {
    let x = tokens.next()?.parse::<f32>().ok()?;
    let y = tokens.next()?.parse::<f32>().ok()?;
    let z = tokens.next()?.parse::<f32>().ok()?;
    let mut vertex = Vertex::at(Vec3::new(x, y, z));
    let r = tokens.next();
    let g = tokens.next();
    let b = tokens.next();
    if let (Some(r), Some(g), Some(b)) = (r, g, b) {
        vertex = vertex.with_color([colors.read(r)?, colors.read(g)?, colors.read(b)?, 255]);
    }
    Some(vertex)
}
