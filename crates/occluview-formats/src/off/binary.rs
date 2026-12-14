use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

use super::bounded_capacity;
use crate::error::FormatError;

/// Read admitted `OFF BINARY` bytes with any BOM already stripped; the prefix is already verified.
#[expect(
    clippy::too_many_lines,
    reason = "one record loop for counts, vertices, and faces"
)]
pub(super) fn read_binary(bytes: &[u8]) -> Result<Mesh, FormatError> {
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
        Ok(i32::from_be_bytes(arr))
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

    let mut builder = MeshBuilder::new()
        .with_name("OFF")
        .from_input_of(bytes.len());
    for _ in 0..v_count {
        let x = read_f32_be(bytes, &mut cur)?;
        let y = read_f32_be(bytes, &mut cur)?;
        let z = read_f32_be(bytes, &mut cur)?;
        builder.push_vertex(Vertex::at(Vec3::new(x, y, z)));
    }

    for _ in 0..f_count {
        let n = read_count(&mut cur)?;
        if n < 3 {
            for _ in 0..n {
                let _ = read_i32(bytes, &mut cur)?;
            }
            let color_components = read_count(&mut cur)?;
            for _ in 0..color_components {
                let _ = read_f32_be(bytes, &mut cur)?;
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
        let color_components = read_count(&mut cur)?;
        for _ in 0..color_components {
            let _ = read_f32_be(bytes, &mut cur)?;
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
