//! PLY ASCII data reader.
//!
//! Reads the data section of an ASCII-format header into a [`Mesh`]. Face
//! `texcoord` lists become [`FaceTexCoords`]; unknown elements with only scalar
//! properties are skipped, one that declares a list is refused.
// Color channels are clamped to 0..=255; counts fit the admitted input.
#![allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

use super::header::{Element, ParsedHeader, Property, ScalarType};
use super::plan::FieldPlan;
use super::FaceTexCoords;
use crate::error::FormatError;

/// Read an ASCII PLY into a [`Mesh`].
pub(super) fn read(parsed: &ParsedHeader<'_>) -> Result<Mesh, FormatError> {
    read_shaded(parsed, crate::MeshShading::Reconstructed)
}

/// As [`read`], choosing how vertex normals are produced.
pub(super) fn read_shaded(
    parsed: &ParsedHeader<'_>,
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    let data_text = std::str::from_utf8(parsed.data).map_err(|_| FormatError::Malformed {
        format: "PLY (ascii)",
        offset: 0,
        reason: "data section is not valid UTF-8".to_string(),
    })?;

    let mut tokens = data_text.split_ascii_whitespace();

    // No face element: build a point cloud.
    let has_face = parsed.elements.iter().any(|e| e.name == "face");
    let builder_init = MeshBuilder::new()
        .with_name("PLY")
        .from_input_of(parsed.data.len());
    let mut builder = if has_face {
        builder_init
    } else {
        builder_init.as_point_cloud()
    };

    // Elements are read in declaration order; face texcoord lists apply after all rows.
    let mut uvs = FaceTexCoords::new(parsed.keep_corner_uvs, parsed.flip_uv_v);
    for element in &parsed.elements {
        match element.name.as_str() {
            "vertex" => read_vertices(&mut tokens, element, &mut builder, parsed.flip_uv_v)?,
            "face" => read_faces(&mut tokens, element, &mut builder, &mut uvs)?,
            // Unknown elements: scalar-only rows are skipped, a list is refused.
            other => skip_element(&mut tokens, element, other)?,
        }
    }
    if tokens.next().is_some() {
        return Err(FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: "data remains after the declared elements".to_string(),
        });
    }
    uvs.apply(&mut builder);

    shading.build(builder).map_err(FormatError::Core)
}

fn read_vertices<'a, I>(
    tokens: &mut I,
    element: &Element,
    builder: &mut MeshBuilder,
    flip_v: bool,
) -> Result<(), FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let plan = FieldPlan::checked_vertex_plan(element, "PLY (ascii)")?;
    let has_uvs = plan
        .iter()
        .any(|(field, _)| matches!(field, FieldPlan::Uv(_)));
    for _ in 0..element.count {
        let mut fields = VertexFields::default();
        for (route, ty) in &plan {
            if matches!(route, FieldPlan::List(_)) {
                let count = read_u32_token(tokens)?;
                for _ in 0..count {
                    let tok = tokens.next().ok_or(FormatError::Truncated {
                        format: "PLY (ascii)",
                        expected: element.count,
                        got: 0,
                    })?;
                    apply_scalar(tok, *ty, FieldPlan::Skip, &mut fields)?;
                }
                continue;
            }
            let tok = tokens.next().ok_or(FormatError::Truncated {
                format: "PLY (ascii)",
                expected: element.count,
                got: 0,
            })?;
            apply_scalar(tok, *ty, *route, &mut fields)?;
        }
        let mut v = Vertex::at(Vec3::from_array(fields.position));
        if has_nonzero_normal(&fields.normal) {
            v = v.with_normal(Vec3::from_array(fields.normal));
        }
        if fields.color != [255, 255, 255, 255] {
            v = v.with_color(fields.color);
        }
        if has_uvs {
            builder.mark_texture_coordinates();
            let uv = if flip_v {
                crate::texture_coordinates::flip_vertical(fields.uv)
            } else {
                fields.uv
            };
            v = v.with_uv(uv);
        }
        builder.push_vertex(v);
    }
    Ok(())
}

/// Scratch fields for one vertex row.
#[derive(Clone, Debug)]
struct VertexFields {
    position: [f32; 3],
    normal: [f32; 3],
    color: [u8; 4],
    uv: [f32; 2],
}

impl Default for VertexFields {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            normal: [0.0; 3],
            color: [255, 255, 255, 255],
            uv: [0.0, 0.0],
        }
    }
}

/// All-zero means the row declared no usable normal, so shading fills one in.
fn has_nonzero_normal(normal: &[f32; 3]) -> bool {
    normal.iter().any(|&n| n != 0.0)
}

fn read_faces<'a, I>(
    tokens: &mut I,
    element: &Element,
    builder: &mut MeshBuilder,
    uvs: &mut FaceTexCoords,
) -> Result<(), FormatError>
where
    I: Iterator<Item = &'a str>,
{
    // Read `vertex_indices` by name; every list must be consumed or rows misalign.
    let Some(indices_prop_idx) = element
        .properties
        .iter()
        .position(|p| matches!(p, Property::List { name, .. } if name == "vertex_indices"))
    else {
        if element.properties.is_empty() && element.count > 0 {
            return Err(FormatError::Malformed {
                format: "PLY (ascii)",
                offset: 0,
                reason: format!(
                    "face element declares {} rows and no property to read them from",
                    element.count
                ),
            });
        }
        return skip_element(tokens, element, "face");
    };

    // Reused per row: corner indices and, when declared, their texcoords.
    let mut corners: Vec<u32> = Vec::with_capacity(4);
    let mut coords: Vec<f32> = Vec::with_capacity(8);
    let texcoord_prop_idx = element
        .properties
        .iter()
        .position(|p| matches!(p, Property::List { name, .. } if name == "texcoord"));

    for _ in 0..element.count {
        // Consume every declared property in order; only vertex_indices and texcoord are kept.
        corners.clear();
        coords.clear();
        for (i, prop) in element.properties.iter().enumerate() {
            let Property::List { elem_ty, .. } = prop else {
                if tokens.next().is_none() {
                    return Err(FormatError::Truncated {
                        format: "PLY (ascii)",
                        expected: element.count,
                        got: 0,
                    });
                }
                continue;
            };
            let count_tok = tokens.next().ok_or(FormatError::Truncated {
                format: "PLY (ascii)",
                expected: element.count,
                got: 0,
            })?;
            let n = parse_index(count_tok)?;
            if i == indices_prop_idx {
                // Read every corner before fan-triangulating: `FaceTexCoords` needs them all.
                for _ in 0..n {
                    corners.push(read_u32_token(tokens)?);
                }
                if n >= 3 {
                    let f0 = corners[0];
                    for pair in corners[1..].windows(2) {
                        builder.push_triangle(f0, pair[0], pair[1]);
                    }
                }
            } else if Some(i) == texcoord_prop_idx {
                for _ in 0..n {
                    coords.push(read_texcoord_token(tokens, *elem_ty)?);
                }
            } else {
                // Other lists (confidence, ...): discard n values.
                let _ = elem_ty;
                for _ in 0..n {
                    if tokens.next().is_none() {
                        return Err(FormatError::Truncated {
                            format: "PLY (ascii)",
                            expected: element.count,
                            got: 0,
                        });
                    }
                }
            }
        }
        // `u v` per corner, in corner order; declared before or after the indices.
        if texcoord_prop_idx.is_some() {
            uvs.face(&corners, &coords)?;
        }
    }
    Ok(())
}

/// Read one texture-coordinate token.
fn read_texcoord_token<'a, I>(tokens: &mut I, ty: ScalarType) -> Result<f32, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let tok = tokens.next().ok_or(FormatError::Truncated {
        format: "PLY (ascii)",
        expected: 0,
        got: 0,
    })?;
    if !matches!(ty, ScalarType::Float | ScalarType::Double) && tok.parse::<i64>().is_err() {
        return Err(FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: format!("texture coordinate {tok:?} is not an integer"),
        });
    }
    tok.parse::<f32>()
        .map_err(|_| FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: format!("texture coordinate {tok:?} is not a number"),
        })
        .and_then(|value| crate::finite_coordinate(value, "PLY (ascii)", 0))
}

/// Read one vertex-index token.
fn read_u32_token<'a, I>(tokens: &mut I) -> Result<u32, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let tok = tokens.next().ok_or(FormatError::Truncated {
        format: "PLY (ascii)",
        expected: 0,
        got: 0,
    })?;
    parse_index(tok)
}

fn skip_element<'a, I>(tokens: &mut I, element: &Element, name: &str) -> Result<(), FormatError>
where
    I: Iterator<Item = &'a str>,
{
    // Skip only when every property is scalar; a list makes the token count variable.
    if element
        .properties
        .iter()
        .any(|p| matches!(p, Property::List { .. }))
    {
        return Err(FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: format!("cannot skip unknown list element {name:?}"),
        });
    }
    let tokens_to_skip = element
        .count
        .checked_mul(element.properties.len())
        .ok_or_else(|| FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: format!("unknown scalar element {name:?} declares too many values"),
        })?;
    for _ in 0..tokens_to_skip {
        if tokens.next().is_none() {
            return Err(FormatError::Truncated {
                format: "PLY (ascii)",
                expected: tokens_to_skip,
                got: 0,
            });
        }
    }
    Ok(())
}

/// Route one parsed property value into `fields`.
fn apply_scalar(
    tok: &str,
    ty: ScalarType,
    route: FieldPlan,
    fields: &mut VertexFields,
) -> Result<(), FormatError> {
    match ty {
        ScalarType::Float | ScalarType::Double => {
            let v: f32 = tok.parse().map_err(|_| FormatError::Malformed {
                format: "PLY (ascii)",
                offset: 0,
                reason: format!("bad float: {tok:?}"),
            })?;
            let v = crate::finite_coordinate(v, "PLY (ascii)", 0)?;
            apply_float(v, route, fields);
        }
        ScalarType::Uchar
        | ScalarType::Char
        | ScalarType::Ushort
        | ScalarType::Short
        | ScalarType::Uint
        | ScalarType::Int => {
            let v: i64 = tok.parse().map_err(|_| FormatError::Malformed {
                format: "PLY (ascii)",
                offset: 0,
                reason: format!("bad integer: {tok:?}"),
            })?;
            if let FieldPlan::Color(i) = route {
                if i < 4 {
                    fields.color[i] = v.clamp(0, 255) as u8;
                }
            } else {
                // Validate as an integer, then widen to f32.
                let value = tok.parse::<f32>().map_err(|_| FormatError::Malformed {
                    format: "PLY (ascii)",
                    offset: 0,
                    reason: format!("bad integer: {tok:?}"),
                })?;
                apply_float(value, route, fields);
            }
        }
    }
    Ok(())
}

fn apply_float(value: f32, route: FieldPlan, fields: &mut VertexFields) {
    match route {
        FieldPlan::Position(i) if i < 3 => fields.position[i] = value,
        FieldPlan::Normal(i) if i < 3 => fields.normal[i] = value,
        FieldPlan::Uv(i) if i < 2 => fields.uv[i] = value,
        _ => {}
    }
}

fn parse_index(tok: &str) -> Result<u32, FormatError> {
    tok.parse::<u32>().map_err(|_| FormatError::Malformed {
        format: "PLY (ascii)",
        offset: 0,
        reason: format!("bad index: {tok:?}"),
    })
}

#[cfg(test)]
mod tests;
