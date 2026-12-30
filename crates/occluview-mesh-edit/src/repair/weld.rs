//! Pass 1: weld duplicate vertices by position, color and UV.

use glam::DVec3;

use super::RepairReport;
use crate::{EditVertex, MeshEditBuffers, MeshEditError};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum WeldKey {
    Exact([u32; 3], [u8; 4], Option<[u32; 2]>),
    Quantized([u64; 3], [u8; 4], Option<[u32; 2]>),
}

/// Merge vertices with equal weld keys into the lowest-index representative and
/// remap indices; `weld_epsilon` is in millimeters.
pub(super) fn merge_vertices(
    mesh: &mut MeshEditBuffers,
    weld_epsilon: f32,
    exact_only: bool,
    report: &mut RepairReport,
) -> Result<(), MeshEditError> {
    let vertex_count = mesh.vertices.len();
    if vertex_count == 0 {
        return Ok(());
    }
    let epsilon = effective_epsilon(&mesh.vertices, weld_epsilon);
    let representative_of = representatives(&mesh.vertices, |vertex| {
        weld_key(vertex, epsilon, exact_only)
    });

    let welded = representative_of
        .iter()
        .enumerate()
        .filter(|&(index, &representative)| index != representative)
        .count();
    if welded == 0 {
        return Ok(());
    }

    let mut new_index = vec![0_u32; vertex_count];
    let mut kept: Vec<EditVertex> = Vec::with_capacity(vertex_count - welded);
    for (index, &representative) in representative_of.iter().enumerate() {
        if representative == index {
            new_index[index] =
                u32::try_from(kept.len()).map_err(|_| MeshEditError::MalformedMesh {
                    reason: "welded vertex count exceeds u32::MAX".to_string(),
                })?;
            kept.push(mesh.vertices[index]);
        }
    }
    for index in &mut mesh.indices {
        *index = new_index[representative_of[*index as usize]];
    }
    mesh.vertices = kept;
    report.welded_vertices += welded;
    Ok(())
}

/// Representative index of every vertex when vertices that differ only by UV count as one;
/// `None` when the mesh carries a single UV and so has no seam.
pub(super) fn surface_representatives(
    vertices: &[EditVertex],
    weld_epsilon: f32,
    exact_only: bool,
) -> Option<Vec<u32>> {
    let uv_bits = |vertex: &EditVertex| vertex.uv.map(f32::to_bits);
    let first = uv_bits(vertices.first()?);
    if vertices.iter().all(|vertex| uv_bits(vertex) == first) {
        return None;
    }
    let epsilon = effective_epsilon(vertices, weld_epsilon);
    representatives(vertices, |vertex| {
        surface_key(vertex, epsilon, exact_only, None)
    })
    .into_iter()
    .map(|representative| u32::try_from(representative).ok())
    .collect()
}

/// Lowest index with the same key, for every vertex.
fn representatives(vertices: &[EditVertex], key: impl Fn(&EditVertex) -> WeldKey) -> Vec<usize> {
    let mut keyed: Vec<(WeldKey, usize)> = vertices
        .iter()
        .enumerate()
        .map(|(index, vertex)| (key(vertex), index))
        .collect();
    keyed.sort_unstable();

    let mut representative_of: Vec<usize> = (0..vertices.len()).collect();
    for run in keyed.chunk_by(|a, b| a.0 == b.0) {
        for entry in &run[1..] {
            representative_of[entry.1] = run[0].1;
        }
    }
    representative_of
}

fn effective_epsilon(vertices: &[EditVertex], weld_epsilon: f32) -> f64 {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for vertex in vertices {
        let position = DVec3::from_array(vertex.position.map(f64::from));
        min = min.min(position);
        max = max.max(position);
    }
    let scaled = (max - min).length() * 1e-3;
    if scaled.is_finite() && scaled > 0.0 {
        f64::from(weld_epsilon).min(scaled)
    } else {
        f64::from(weld_epsilon)
    }
}

fn weld_key(vertex: &EditVertex, epsilon: f64, exact_only: bool) -> WeldKey {
    surface_key(
        vertex,
        epsilon,
        exact_only,
        Some(vertex.uv.map(f32::to_bits)),
    )
}

fn surface_key(
    vertex: &EditVertex,
    epsilon: f64,
    exact_only: bool,
    uv: Option<[u32; 2]>,
) -> WeldKey {
    if exact_only {
        return WeldKey::Exact(vertex.position.map(exact_position_key), vertex.color, uv);
    }
    WeldKey::Quantized(
        vertex.position.map(|value| axis_key(value, epsilon)),
        vertex.color,
        uv,
    )
}

fn exact_position_key(value: f32) -> u32 {
    if value == 0.0 { 0 } else { value.to_bits() }
}

fn axis_key(value: f32, epsilon: f64) -> u64 {
    if !value.is_finite() {
        return 0;
    }
    let scaled = (f64::from(value) / epsilon).round();
    (scaled + 0.0).to_bits()
}
