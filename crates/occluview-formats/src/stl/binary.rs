//! Binary STL reader: 80-byte header, LE `u32` count, then 50-byte records.
//! Tolerates a non-ASCII header and an overstated count within the import budget
//! while every record is complete; refuses trailing bytes and partial records.

use super::ESTIMATED_BYTES_PER_TRIANGLE;
use crate::error::FormatError;
use glam::Vec3;
use occluview_core::{Mesh, Vertex};
use rayon::prelude::*;

const HEADER_SIZE: usize = 80;
const COUNT_SIZE: usize = 4;
const TRIANGLE_SIZE: usize = 50;
const FIRST_TRIANGLE_OFFSET: usize = HEADER_SIZE + COUNT_SIZE;

/// Read a binary STL from `bytes`.
///
/// # Errors
/// Returns `Err` when the data is truncated or has trailing bytes, contains a non-finite coordinate, exceeds the import memory budget, or the mesh build fails.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Read a binary STL using the requested normal shading policy.
///
/// # Errors
/// Returns `Err` for the same reasons as [`read`].
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(estimate_peak_bytes(bytes)?)?;
    read_admitted(bytes, shading)
}

/// Read a binary STL whose memory estimate the caller has already checked.
pub(super) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    if bytes.len() < FIRST_TRIANGLE_OFFSET {
        return Err(FormatError::Truncated {
            format: "STL (binary)",
            expected: FIRST_TRIANGLE_OFFSET,
            got: bytes.len(),
        });
    }

    let count_bytes: [u8; 4] = bytes[HEADER_SIZE..FIRST_TRIANGLE_OFFSET]
        .try_into()
        .map_err(|_| FormatError::Malformed {
            format: "STL (binary)",
            offset: HEADER_SIZE,
            reason: "count field is not 4 bytes".to_string(),
        })?;
    let triangle_count = u32::from_le_bytes(count_bytes) as usize;

    check_geometry_memory(triangle_count, bytes.len())?;

    // Scanners may overstate the count: read every complete record, but reject a partial one.
    let declared_end = FIRST_TRIANGLE_OFFSET + triangle_count * TRIANGLE_SIZE;
    if bytes.len() > declared_end {
        return Err(FormatError::Malformed {
            format: "STL (binary)",
            offset: declared_end,
            reason: "data remains after the declared triangle count".to_string(),
        });
    }
    if bytes.len() < declared_end {
        let payload_len = bytes.len() - FIRST_TRIANGLE_OFFSET;
        let available = payload_len / TRIANGLE_SIZE;
        let trailing = payload_len % TRIANGLE_SIZE;
        if trailing != 0 {
            return Err(FormatError::Truncated {
                format: "STL (binary)",
                expected: FIRST_TRIANGLE_OFFSET + (available + 1) * TRIANGLE_SIZE,
                got: bytes.len(),
            });
        }
        if available == 0 {
            return Err(FormatError::Truncated {
                format: "STL (binary)",
                expected: declared_end,
                got: bytes.len(),
            });
        }
        return read_triangles(bytes, available, shading);
    }

    read_triangles(bytes, triangle_count, shading)
}

/// Decode one 50-byte record into its normal and three vertices; the trailing
/// 2-byte attribute count is ignored.
fn decode_triangle_record(bytes: &[u8], start: usize) -> Result<(Vec3, [Vec3; 3]), FormatError> {
    let rec = bytes
        .get(start..start + TRIANGLE_SIZE)
        .ok_or(FormatError::Truncated {
            format: "STL (binary)",
            expected: start + TRIANGLE_SIZE,
            got: bytes.len(),
        })?;

    let mut floats = [0.0_f32; 12];
    for (slot, chunk) in floats.iter_mut().zip(rec.as_chunks::<4>().0.iter()) {
        let arr = *chunk;
        *slot = crate::finite_coordinate(f32::from_le_bytes(arr), "STL (binary)", start)?;
    }
    let normal = Vec3::from_array([floats[0], floats[1], floats[2]]);
    let a = Vec3::from_array([floats[3], floats[4], floats[5]]);
    let b = Vec3::from_array([floats[6], floats[7], floats[8]]);
    let c = Vec3::from_array([floats[9], floats[10], floats[11]]);
    Ok((normal, [a, b, c]))
}

fn read_triangles(
    bytes: &[u8],
    count: usize,
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    check_geometry_memory(count, bytes.len())?;
    let vertex_count = count
        .checked_mul(3)
        .ok_or(FormatError::MemoryBudgetExceeded {
            estimated_bytes: u64::MAX,
            limit: crate::memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES,
        })?;
    let mut vertices = vec![Vertex::default(); vertex_count];
    let mut indices = vec![0u32; vertex_count];

    vertices
        .par_chunks_mut(3)
        .zip(indices.par_chunks_mut(3))
        .enumerate()
        .try_for_each(
            |(i, (vertex_chunk, index_chunk))| -> Result<(), FormatError> {
                let start = FIRST_TRIANGLE_OFFSET + i * TRIANGLE_SIZE;
                let (normal, [a, b, c]) = decode_triangle_record(bytes, start)?;

                vertex_chunk[0] = Vertex::at(a).with_normal(normal);
                vertex_chunk[1] = Vertex::at(b).with_normal(normal);
                vertex_chunk[2] = Vertex::at(c).with_normal(normal);

                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "the import budget caps the triangle count, so i * 3 fits u32"
                )]
                let base = (i * 3) as u32;
                index_chunk[0] = base;
                index_chunk[1] = base + 1;
                index_chunk[2] = base + 2;

                Ok(())
            },
        )?;

    match shading {
        crate::MeshShading::Reconstructed => Mesh::new(Some("STL".to_string()), vertices, indices),
        crate::MeshShading::AsWritten => {
            Mesh::new_for_preview(Some("STL".to_string()), vertices, indices)
        }
    }
    .map_err(FormatError::Core)
}

/// Check source bytes plus the per-triangle estimate against the import budget.
fn check_geometry_memory(count: usize, source_bytes: usize) -> Result<(), FormatError> {
    let geometry_bytes = u64::try_from(count)
        .unwrap_or(u64::MAX)
        .saturating_mul(ESTIMATED_BYTES_PER_TRIANGLE);
    let source_bytes = u64::try_from(source_bytes).unwrap_or(u64::MAX);
    crate::memory::check_estimate(source_bytes.saturating_add(geometry_bytes))
}

/// Source bytes plus the declared count's per-triangle estimate; a file shorter
/// than the 84-byte prefix counts only its bytes.
pub(super) fn estimate_peak_bytes(bytes: &[u8]) -> Result<u64, FormatError> {
    if bytes.len() < FIRST_TRIANGLE_OFFSET {
        return Ok(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
    }
    let count_bytes: [u8; 4] = bytes[HEADER_SIZE..FIRST_TRIANGLE_OFFSET]
        .try_into()
        .map_err(|_| FormatError::Malformed {
            format: "STL (binary)",
            offset: HEADER_SIZE,
            reason: "count field is not 4 bytes".to_string(),
        })?;
    let count = u64::from(u32::from_le_bytes(count_bytes));
    Ok(u64::try_from(bytes.len())
        .unwrap_or(u64::MAX)
        .saturating_add(count.saturating_mul(ESTIMATED_BYTES_PER_TRIANGLE)))
}

#[cfg(test)]
mod tests;
