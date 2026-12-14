use glam::Vec3;
use occluview_core::{Mesh, Vertex};
use occluview_formats::FormatError;

use super::cluster::{
    sample_stride, RobustBoundsSampler, SurfaceGridCluster, CLUSTER_GRID_CELLS,
    ROBUST_BOUNDS_SAMPLE_LIMIT,
};

pub(super) const STL_HEADER_SIZE: usize = 80;

const STL_COUNT_SIZE: usize = 4;

const STL_TRIANGLE_SIZE: usize = 50;

pub(super) const STL_FIRST_TRIANGLE_OFFSET: usize = STL_HEADER_SIZE + STL_COUNT_SIZE;

/// Read a binary STL surrogate; a cluster with no surface returns `Err(Deferred)`.
pub(super) fn fast_binary_stl_thumbnail_mesh(bytes: &[u8]) -> Result<Mesh, FormatError> {
    if bytes.len() < STL_FIRST_TRIANGLE_OFFSET {
        return Err(FormatError::Truncated {
            format: "STL (binary)",
            expected: STL_FIRST_TRIANGLE_OFFSET,
            got: bytes.len(),
        });
    }
    let count_bytes: [u8; 4] = bytes[STL_HEADER_SIZE..STL_FIRST_TRIANGLE_OFFSET]
        .try_into()
        .map_err(|_| FormatError::Malformed {
            format: "STL (binary)",
            offset: STL_HEADER_SIZE,
            reason: "count field is not 4 bytes".to_string(),
        })?;
    let declared_count = u32::from_le_bytes(count_bytes) as usize;
    let actual_count = available_stl_triangle_count(bytes, declared_count)?;
    if actual_count == 0 {
        if declared_count == 0 && bytes.len() == STL_FIRST_TRIANGLE_OFFSET {
            return Err(FormatError::Deferred {
                format: "STL (binary)",
                reason: "binary STL declares no triangles".to_string(),
            });
        }
        return Err(FormatError::Truncated {
            format: "STL (binary)",
            expected: STL_FIRST_TRIANGLE_OFFSET + STL_TRIANGLE_SIZE,
            got: bytes.len(),
        });
    }

    // Robust bounds first, then weld onto a coarse grid so the surrogate stays solid.
    let (min, max) = stl_robust_bounds(bytes, actual_count)?;
    let mut cluster = SurfaceGridCluster::new("STL", min, max, CLUSTER_GRID_CELLS);

    for triangle_index in 0..actual_count {
        let (normal, a, b, c) = decode_stl_triangle(bytes, triangle_index)?;
        let color = [255, 255, 255, 255];
        let vertex = |position: [f32; 3]| Vertex {
            position,
            normal,
            color,
            uv: [0.0, 0.0],
        };
        cluster.push_triangle(vertex(a), vertex(b), vertex(c));
    }

    if cluster.triangle_count() == 0 {
        return Err(FormatError::Deferred {
            format: "STL (binary)",
            reason: "clustered fast surrogate produced no surface; defer to the full reader"
                .to_string(),
        });
    }

    cluster.build()
}

type StlTriangle = ([f32; 3], [f32; 3], [f32; 3], [f32; 3]);

/// Decode one triangle. `triangle_index` must be `< actual_count`.
fn decode_stl_triangle(bytes: &[u8], triangle_index: usize) -> Result<StlTriangle, FormatError> {
    let start = STL_FIRST_TRIANGLE_OFFSET + triangle_index * STL_TRIANGLE_SIZE;
    let record = bytes
        .get(start..start + STL_TRIANGLE_SIZE)
        .ok_or(FormatError::Truncated {
            format: "STL (binary)",
            expected: start + STL_TRIANGLE_SIZE,
            got: bytes.len(),
        })?;
    let mut floats = [0.0_f32; 12];
    for (slot, chunk) in floats
        .iter_mut()
        .zip(record[..48].as_chunks::<4>().0.iter())
    {
        let arr = *chunk;
        *slot = f32::from_le_bytes(arr);
    }
    Ok((
        [floats[0], floats[1], floats[2]],
        [floats[3], floats[4], floats[5]],
        [floats[6], floats[7], floats[8]],
        [floats[9], floats[10], floats[11]],
    ))
}

fn stl_robust_bounds(bytes: &[u8], count: usize) -> Result<(Vec3, Vec3), FormatError> {
    let stride = sample_stride(count, ROBUST_BOUNDS_SAMPLE_LIMIT / 3);
    let mut sampler = RobustBoundsSampler::with_capacity(ROBUST_BOUNDS_SAMPLE_LIMIT);
    let mut triangle_index = 0;
    while triangle_index < count {
        let (_, a, b, c) = decode_stl_triangle(bytes, triangle_index)?;
        sampler.push(a);
        sampler.push(b);
        sampler.push(c);
        triangle_index += stride;
    }
    sampler.finish().ok_or(FormatError::Malformed {
        format: "STL (binary)",
        offset: STL_FIRST_TRIANGLE_OFFSET,
        reason: "no finite triangle vertices".to_string(),
    })
}

/// Triangles the payload supplies: the declared count when every record is
/// present, otherwise whole records only. A partial record is an error.
fn available_stl_triangle_count(bytes: &[u8], declared_count: usize) -> Result<usize, FormatError> {
    let declared_end = STL_FIRST_TRIANGLE_OFFSET + declared_count * STL_TRIANGLE_SIZE;
    if bytes.len() > declared_end {
        return Err(FormatError::Malformed {
            format: "STL (binary)",
            offset: declared_end,
            reason: "data remains after the declared triangle count".to_string(),
        });
    }
    if bytes.len() == declared_end {
        return Ok(declared_count);
    }

    let payload_len = bytes.len() - STL_FIRST_TRIANGLE_OFFSET;
    let available = payload_len / STL_TRIANGLE_SIZE;
    let trailing = payload_len % STL_TRIANGLE_SIZE;
    if trailing != 0 {
        return Err(FormatError::Truncated {
            format: "STL (binary)",
            expected: STL_FIRST_TRIANGLE_OFFSET + (available + 1) * STL_TRIANGLE_SIZE,
            got: bytes.len(),
        });
    }
    Ok(available)
}
