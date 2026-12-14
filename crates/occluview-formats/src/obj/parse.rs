//! OBJ line parsers, one helper per directive, used by `super::read`. Malformed syntax
//! carries the byte offset of the offending line; an index past the end of its array
//! surfaces as `CoreError::IndexOutOfRange` with the face corner position.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "OBJ indices are i64 and color channels parse as i32 or f32"
)]

use glam::Vec3;

use occluview_core::MeshBuilder;

use crate::error::FormatError;

/// Parse a `v` line into a position and an optional RGB color. Three extra
/// tokens are channels: integers `0..=255` or floats `0.0..=1.0`, clamped to
/// that range; one or two extra tokens are ignored.
pub(super) fn vertex_line<'a, I>(
    tokens: &mut I,
    offset: usize,
    raw: &str,
) -> Result<(Vec3, Option<[u8; 4]>), FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let px = next_finite_coordinate(tokens, offset, raw)?;
    let py = next_finite_coordinate(tokens, offset, raw)?;
    let pz = next_finite_coordinate(tokens, offset, raw)?;
    let pos = Vec3::new(px, py, pz);

    let cr = tokens.next();
    let cg = tokens.next();
    let cb = tokens.next();
    let color = match (cr, cg, cb) {
        (Some(rk), Some(gk), Some(bk)) => {
            let r = parse_color_channel(rk, offset, raw)?;
            let g = parse_color_channel(gk, offset, raw)?;
            let b = parse_color_channel(bk, offset, raw)?;
            Some([r, g, b, 255])
        }
        _ => None,
    };
    Ok((pos, color))
}

pub(super) fn normal_line<'a, I>(
    tokens: &mut I,
    offset: usize,
    raw: &str,
) -> Result<Vec3, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let nx = next_finite_coordinate(tokens, offset, raw)?;
    let ny = next_finite_coordinate(tokens, offset, raw)?;
    let nz = next_finite_coordinate(tokens, offset, raw)?;
    Ok(Vec3::new(nx, ny, nz))
}

/// Parse a `vt` line into `[u, 1 - v]`, flipping OBJ's bottom-left origin to the
/// mesh's top-left origin; a missing V defaults to 0 before the flip. A bad
/// entry is refused because dropping it would renumber later texcoords.
pub(super) fn texcoord_line<'a, I>(
    tokens: &mut I,
    offset: usize,
    raw: &str,
) -> Result<[f32; 2], FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let mut tokens = tokens.peekable();
    let u = next_finite_coordinate(&mut tokens, offset, raw)?;
    let v = if tokens.peek().is_some() {
        next_finite_coordinate(&mut tokens, offset, raw)?
    } else {
        0.0
    };
    Ok(crate::texture_coordinates::flip_vertical([u, v]))
}

/// Mesh data parsed so far, passed into `face_line` to resolve indices.
pub(super) struct MeshArrays<'a> {
    pub(super) positions: &'a [Vec3],
    pub(super) normals: &'a [Vec3],
    pub(super) colors: &'a [[u8; 4]],
    pub(super) texcoords: &'a [[f32; 2]],
}

/// Parse an `f` line, fan-triangulating polygons with more than 3 corners.
/// Malformed for a bad, zero or too-negative index, a reference with more than
/// three `/`-separated components, or a face under 3 corners;
/// `occluview_core::CoreError::IndexOutOfRange` for an index past the end of its array.
pub(super) fn face_line<'a, I>(
    tokens: &mut I,
    data: &MeshArrays<'_>,
    builder: &mut MeshBuilder,
    offset: usize,
    raw: &str,
) -> Result<(), FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let positions = data.positions;
    let normals = data.normals;
    let colors = data.colors;
    let texcoords = data.texcoords;

    let mut face_vertices: Vec<u32> = Vec::with_capacity(4);
    for (corner, tok) in tokens.enumerate() {
        let mut parts = tok.split('/');
        let v_str = parts.next().unwrap_or("");
        let texcoord_idx_str = parts.next();
        let normal_idx_str = parts.next();
        if parts.next().is_some() {
            return Err(FormatError::Malformed {
                format: "OBJ",
                offset,
                reason: format!("too many components in face reference {tok:?}"),
            });
        }

        let v_idx = resolve_obj_index(v_str, positions.len(), offset, corner, raw)?;
        let normal = match normal_idx_str {
            Some(s) if !s.is_empty() => {
                Some(normals[resolve_obj_index(s, normals.len(), offset, corner, raw)?])
            }
            _ => None,
        };
        let uv = match texcoord_idx_str {
            Some(s) if !s.is_empty() => {
                Some(texcoords[resolve_obj_index(s, texcoords.len(), offset, corner, raw)?])
            }
            _ => None,
        };

        let pos = positions[v_idx];
        let color = colors.get(v_idx).copied().unwrap_or([255, 255, 255, 255]);
        let mut v = occluview_core::Vertex::at(pos);
        if let Some(n) = normal {
            v = v.with_normal(n);
        }
        if color != [255, 255, 255, 255] {
            v = v.with_color(color);
        }
        if let Some(uv) = uv {
            builder.mark_texture_coordinates();
            v = v.with_uv(uv);
        }
        let h = builder.push_vertex(v);
        face_vertices.push(h);
    }

    if face_vertices.len() < 3 {
        return Err(FormatError::Malformed {
            format: "OBJ",
            offset,
            reason: format!("face with < 3 vertices: {raw:?}"),
        });
    }

    let f0 = face_vertices[0];
    for window in face_vertices[1..].windows(2) {
        builder.push_triangle(f0, window[0], window[1]);
    }
    Ok(())
}

/// Resolve an OBJ index (1-based, or negative relative to the end) to a 0-based
/// index into a `len`-sized array.
fn resolve_obj_index(
    s: &str,
    len: usize,
    offset: usize,
    corner: usize,
    raw: &str,
) -> Result<usize, FormatError> {
    let n: i64 = s.parse().map_err(|_| FormatError::Malformed {
        format: "OBJ",
        offset,
        reason: format!("bad index {s:?} in: {raw:?}"),
    })?;
    // `usize` is 32 bits on some targets: narrowing `i64` would wrap to a
    // small value and slip past the `idx >= len` check below, silently
    // selecting the wrong vertex. Refuse anything that cannot fit first.
    if usize::try_from(n.unsigned_abs()).is_err() {
        return Err(FormatError::Malformed {
            format: "OBJ",
            offset,
            reason: format!("index {n} does not fit this platform's usize: {raw:?}"),
        });
    }
    let idx = match n.cmp(&0) {
        std::cmp::Ordering::Greater => (n - 1) as usize,
        std::cmp::Ordering::Less => {
            len.checked_sub(n.unsigned_abs() as usize)
                .ok_or_else(|| FormatError::Malformed {
                    format: "OBJ",
                    offset,
                    reason: format!("negative index {n} underflows (len={len}): {raw:?}"),
                })?
        }
        std::cmp::Ordering::Equal => {
            return Err(FormatError::Malformed {
                format: "OBJ",
                offset,
                reason: format!("zero is not a valid OBJ index: {raw:?}"),
            });
        }
    };
    if idx >= len {
        return Err(FormatError::Core(
            occluview_core::CoreError::IndexOutOfRange {
                at_index: corner,
                value: u32::try_from(idx).unwrap_or(u32::MAX),
                vertex_count: len as u32,
            },
        ));
    }
    Ok(idx)
}

fn next_finite_coordinate<'a, I>(
    tokens: &mut I,
    offset: usize,
    raw: &str,
) -> Result<f32, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let tok = tokens.next().ok_or_else(|| FormatError::Malformed {
        format: "OBJ",
        offset,
        reason: format!("missing number in: {raw:?}"),
    })?;
    let value = tok.parse::<f32>().map_err(|_| FormatError::Malformed {
        format: "OBJ",
        offset,
        reason: format!("bad number {tok:?} in: {raw:?}"),
    })?;
    crate::finite_coordinate(value, "OBJ", offset)
}

fn parse_color_channel(s: &str, offset: usize, raw: &str) -> Result<u8, FormatError> {
    // Integer `0..=255`, otherwise a float `0..=1` scaled to `0..=255`.
    if let Ok(v) = s.parse::<i32>() {
        return Ok(v.clamp(0, 255) as u8);
    }
    if let Ok(f) = s.parse::<f32>() {
        let f = crate::finite_coordinate(f, "OBJ", offset)?;
        return Ok((f.clamp(0.0, 1.0) * 255.0).round() as u8);
    }
    Err(FormatError::Malformed {
        format: "OBJ",
        offset,
        reason: format!("bad color channel {s:?} in: {raw:?}"),
    })
}

#[cfg(test)]
mod tests;
