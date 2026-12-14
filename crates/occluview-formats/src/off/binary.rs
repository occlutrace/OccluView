use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

use super::bounded_capacity;
use crate::error::FormatError;

pub(super) fn read_binary(bytes: &[u8]) -> Result<Mesh, FormatError> {
    // Skip the "OFF BINARY\n" header (11 bytes), plus the '\r' of a CRLF
    // line ending: the counts begin after the newline, never inside them.
    let header = b"OFF BINARY\n";
    let cursor_start = header.len() + usize::from(bytes.starts_with(b"OFF BINARY\r\n"));
    if bytes.len() < cursor_start + 12 {
        return Err(FormatError::Truncated {
            format: "OFF (binary)",
            expected: cursor_start + 12,
            got: bytes.len(),
        });
    }
    let mut cur = cursor_start;
    let read_i32 = |b: &[u8], off: &mut usize| -> Result<i32, FormatError> {
        // `.get()` so truncation yields `Truncated`, not a panic.
        let arr: [u8; 4] = b
            .get(*off..*off + 4)
            .and_then(|slice| slice.try_into().ok())
            .ok_or(FormatError::Truncated {
                format: "OFF (binary)",
                expected: *off + 4,
                got: b.len(),
            })?;
        *off += 4;
        Ok(i32::from_le_bytes(arr))
    };

    let read_count = |off: &mut usize| -> Result<usize, FormatError> {
        usize::try_from(read_i32(bytes, off)?).map_err(|_| FormatError::Malformed {
            format: "OFF (binary)",
            offset: *off - 4,
            reason: "structural counts must be nonnegative integers".to_string(),
        })
    };
    let v_count = read_count(&mut cur)?;
    let f_count = read_count(&mut cur)?;
    let edge_count = read_i32(bytes, &mut cur)?;
    if edge_count > 0 {
        return Err(FormatError::Malformed {
            format: "OFF (binary)",
            offset: cur - 4,
            reason: "edge records are not supported; expected an edge count of 0".to_string(),
        });
    }

    let mut positions: Vec<Vec3> = Vec::with_capacity(bounded_capacity::<Vec3>(
        v_count,
        bytes.len().saturating_sub(cur),
    ));
    for _ in 0..v_count {
        let x = read_f64_le(bytes, &mut cur)?;
        let y = read_f64_le(bytes, &mut cur)?;
        let z = read_f64_le(bytes, &mut cur)?;
        positions.push(Vec3::new(x as f32, y as f32, z as f32));
    }

    let mut builder = MeshBuilder::new()
        .with_name("OFF")
        .from_input_of(bytes.len());
    for p in &positions {
        builder.push_vertex(Vertex::at(*p));
    }

    for _ in 0..f_count {
        let n = read_count(&mut cur)?;
        if n < 3 {
            for _ in 0..n {
                let _ = read_i32(bytes, &mut cur)?;
            }
            continue;
        }
        let mut idxs: Vec<u32> =
            Vec::with_capacity(bounded_capacity::<u32>(n, bytes.len().saturating_sub(cur)));
        for k in 0..n {
            let raw = read_i32(bytes, &mut cur)?;
            let idx = u32::try_from(raw).map_err(|_| FormatError::Malformed {
                format: "OFF (binary)",
                offset: cur - 4,
                reason: format!("negative vertex index {raw} in face"),
            })?;
            if idx as usize >= v_count {
                return Err(FormatError::Core(
                    occluview_core::CoreError::IndexOutOfRange {
                        at_index: k,
                        value: idx,
                        vertex_count: v_count as u32,
                    },
                ));
            }
            idxs.push(idx);
        }
        let f0 = idxs[0];
        for w in idxs[1..].windows(2) {
            builder.push_triangle(f0, w[0], w[1]);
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

fn read_f64_le(b: &[u8], off: &mut usize) -> Result<f64, FormatError> {
    let arr: [u8; 8] = b
        .get(*off..*off + 8)
        .and_then(|slice| slice.try_into().ok())
        .ok_or(FormatError::Truncated {
            format: "OFF (binary)",
            expected: *off + 8,
            got: b.len(),
        })?;
    *off += 8;
    let value = f64::from_le_bytes(arr);
    crate::finite_coordinate(value as f32, "OFF (binary)", *off - 8)?;
    Ok(value)
}
