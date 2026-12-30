//! Big-endian OFF binary reader.

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

use super::{add_face_workspace, bounded_capacity};
use crate::error::FormatError;
use crate::support::polygon::triangulate;

/// Read admitted `OFF BINARY` bytes with any BOM already stripped; the prefix is already verified.
pub(super) fn read_binary(bytes: &[u8]) -> Result<Mesh, FormatError> {
    let (v_count, f_count, mut cur) = parse_binary_header(bytes)?;

    let mut builder = MeshBuilder::new()
        .with_name("OFF")
        .from_input_of(bytes.len());
    let mut positions = Vec::with_capacity(bounded_capacity::<Vec3>(v_count, bytes.len()));
    for _ in 0..v_count {
        let x = read_f32_be(bytes, &mut cur)?;
        let y = read_f32_be(bytes, &mut cur)?;
        let z = read_f32_be(bytes, &mut cur)?;
        let position = Vec3::new(x, y, z);
        positions.push(position);
        builder.push_vertex(Vertex::at(position));
    }

    let mut triangles = Vec::new();
    let mut points: Vec<Vec3> = Vec::new();
    for _ in 0..f_count {
        let n = read_count(bytes, &mut cur)?;
        if n < 3 {
            for k in 0..n {
                read_face_vertex(bytes, &mut cur, k, v_count)?;
            }
            let color_components = read_face_color_count(bytes, &mut cur)?;
            for _ in 0..color_components {
                // Color component value is unused, read errors still propagate.
                let _ = read_f32_be(bytes, &mut cur)?;
            }
            continue;
        }
        let mut idxs: Vec<u32> =
            Vec::with_capacity(bounded_capacity::<u32>(n, bytes.len().saturating_sub(cur)));
        for k in 0..n {
            let idx = read_face_vertex(bytes, &mut cur, k, v_count)?;
            idxs.push(idx);
        }
        let color_components = read_face_color_count(bytes, &mut cur)?;
        for _ in 0..color_components {
            // Color component value is unused, read errors still propagate.
            let _ = read_f32_be(bytes, &mut cur)?;
        }
        points.clear();
        points.extend(idxs.iter().map(|&idx| positions[idx as usize]));
        triangulate(&points, &mut triangles, "OFF (binary)", cur)?;
        for &[a, b, c] in &triangles {
            builder.push_triangle(idxs[a], idxs[b], idxs[c]);
        }
    }

    if cur != bytes.len() {
        return Err(FormatError::Malformed {
            format: "OFF (binary)",
            offset: cur,
            reason: "data remains after the declared elements".to_string(),
        });
    }
    builder.build().map_err(FormatError::Core)
}

fn parse_binary_header(bytes: &[u8]) -> Result<(usize, usize, usize), FormatError> {
    // The header line starts with "OFF BINARY" and may carry a comment before
    // the newline; the counts begin after it.
    let prefix = b"OFF BINARY";
    let Some(&after_prefix) = bytes.get(prefix.len()) else {
        return Err(FormatError::Truncated {
            format: "OFF (binary)",
            expected: prefix.len() + 1,
            got: bytes.len(),
        });
    };
    if !after_prefix.is_ascii_whitespace() {
        return Err(FormatError::BadSignature {
            format: "OFF (binary)",
            offset: 0,
        });
    }
    let header_end = bytes[prefix.len()..]
        .iter()
        .position(|&byte| byte == b'\n')
        .ok_or(FormatError::Truncated {
            format: "OFF (binary)",
            expected: bytes.len() + 1,
            got: bytes.len(),
        })?;
    let cursor_start = prefix.len() + header_end + 1;
    if bytes.len() < cursor_start + 12 {
        return Err(FormatError::Truncated {
            format: "OFF (binary)",
            expected: cursor_start + 12,
            got: bytes.len(),
        });
    }
    let mut cur = cursor_start;
    let v_count = read_count(bytes, &mut cur)?;
    let f_count = read_count(bytes, &mut cur)?;
    let edge_count = read_i32_be(bytes, &mut cur)?;
    if edge_count > 0 {
        return Err(FormatError::Malformed {
            format: "OFF (binary)",
            offset: cur - 4,
            reason: "edge records are not supported; expected an edge count of 0".to_string(),
        });
    }
    Ok((v_count, f_count, cur))
}

fn read_count(bytes: &[u8], off: &mut usize) -> Result<usize, FormatError> {
    usize::try_from(read_i32_be(bytes, off)?).map_err(|_| FormatError::Malformed {
        format: "OFF (binary)",
        offset: *off - 4,
        reason: "structural counts must be nonnegative integers".to_string(),
    })
}

fn read_i32_be(bytes: &[u8], off: &mut usize) -> Result<i32, FormatError> {
    // `.get()` so truncation yields `Truncated`, not a panic.
    let arr: [u8; 4] = bytes
        .get(*off..*off + 4)
        .and_then(|slice| slice.try_into().ok())
        .ok_or(FormatError::Truncated {
            format: "OFF (binary)",
            expected: *off + 4,
            got: bytes.len(),
        })?;
    *off += 4;
    Ok(i32::from_be_bytes(arr))
}

/// Colour values that follow a face: 0 to 4.
fn read_face_color_count(bytes: &[u8], cur: &mut usize) -> Result<usize, FormatError> {
    let offset = *cur;
    let count = read_count(bytes, cur)?;
    if count > 4 {
        return Err(FormatError::Malformed {
            format: "OFF (binary)",
            offset,
            reason: "face color has more than 4 components".to_string(),
        });
    }
    Ok(count)
}

fn read_face_vertex(
    bytes: &[u8],
    off: &mut usize,
    at_index: usize,
    v_count: usize,
) -> Result<u32, FormatError> {
    let raw = read_i32_be(bytes, off)?;
    let offset = *off - 4;
    let idx = u32::try_from(raw).map_err(|_| FormatError::Malformed {
        format: "OFF (binary)",
        offset,
        reason: format!("negative vertex index {raw} in face"),
    })?;
    super::validate_face_index(idx, at_index, v_count)?;
    Ok(idx)
}

fn read_f32_be(b: &[u8], off: &mut usize) -> Result<f32, FormatError> {
    let arr: [u8; 4] = b
        .get(*off..*off + 4)
        .and_then(|slice| slice.try_into().ok())
        .ok_or(FormatError::Truncated {
            format: "OFF (binary)",
            expected: *off + 4,
            got: b.len(),
        })?;
    *off += 4;
    crate::finite_coordinate(f32::from_be_bytes(arr), "OFF (binary)", *off - 4)
}

pub(super) fn triangulation_workspace_bytes(bytes: &[u8]) -> u64 {
    let Ok((v_count, f_count, mut cur)) = parse_binary_header(bytes) else {
        return 0;
    };
    let Some(vertex_bytes) = v_count.checked_mul(3).and_then(|n| n.checked_mul(4)) else {
        return 0;
    };
    if skip_bytes(bytes, &mut cur, vertex_bytes).is_err() {
        return 0;
    }
    let mut workspace = 0_u64;
    let mut points_capacity = 0_usize;
    let mut triangles_capacity = 0_usize;
    for _ in 0..f_count {
        let Ok(corners) = read_count(bytes, &mut cur) else {
            break;
        };
        let index_initial = if corners >= 3 {
            bounded_capacity::<u32>(corners, bytes.len().saturating_sub(cur))
        } else {
            0
        };
        if skip_bytes(bytes, &mut cur, corners.saturating_mul(4)).is_err() {
            break;
        }
        let Ok(color_components) = read_count(bytes, &mut cur) else {
            break;
        };
        if skip_bytes(bytes, &mut cur, color_components.saturating_mul(4)).is_err() {
            break;
        }
        if corners < 3 {
            continue;
        }
        points_capacity =
            crate::support::memory::vec_capacity_to_hold::<Vec3>(points_capacity, corners);
        triangles_capacity = crate::support::memory::vec_capacity_from::<[usize; 3]>(
            triangles_capacity,
            corners.saturating_sub(2),
        );
        add_face_workspace(
            &mut workspace,
            corners,
            index_initial,
            points_capacity,
            triangles_capacity,
        );
    }
    workspace
}

fn skip_bytes(bytes: &[u8], cur: &mut usize, count: usize) -> Result<(), ()> {
    let end = (*cur).checked_add(count).ok_or(())?;
    if end > bytes.len() {
        return Err(());
    }
    *cur = end;
    Ok(())
}
