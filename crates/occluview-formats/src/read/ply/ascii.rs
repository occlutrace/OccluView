//! PLY ASCII data reader: reads the data section into a [`Mesh`]; face `texcoord`
//! lists become [`super::FaceTexCoords`].
#![expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    reason = "list counts and indices are range-checked before narrowing"
)]

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

use super::Faces;
use super::header::{Element, ParsedHeader, Property, ScalarType};
use super::plan::{FieldPlan, WideColors};
use crate::error::FormatError;

/// Read an ASCII PLY using the requested vertex shading mode.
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

    let has_face = parsed
        .elements
        .iter()
        .any(|e| e.name == "face" && e.count > 0);
    let builder_init = MeshBuilder::new()
        .with_name("PLY")
        .from_input_of(parsed.data.len());
    let mut builder = if has_face {
        builder_init
    } else {
        builder_init.as_point_cloud()
    };

    // Elements are read in declaration order; face texcoord lists apply after all rows.
    let mut faces = Faces::new(
        &parsed.elements,
        "PLY (ascii)",
        parsed.keep_corner_uvs,
        parsed.flip_uv_v,
    );
    let data_len = parsed.data.len();
    for element in &parsed.elements {
        match element.name.as_str() {
            "vertex" => {
                read_vertices(
                    &mut tokens,
                    element,
                    &mut builder,
                    parsed.flip_uv_v,
                    data_len,
                )?;
            }
            "face" => read_faces(&mut tokens, element, &mut builder, &mut faces, data_len)?,
            other => skip_element(&mut tokens, element, other, data_len)?,
        }
    }
    faces.finish(&mut builder)?;
    if tokens.next().is_some() {
        return Err(FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: "data remains after the declared elements".to_string(),
        });
    }
    faces.apply(&mut builder);

    shading.build(builder).map_err(FormatError::Core)
}

fn truncated(data_len: usize) -> FormatError {
    FormatError::Truncated {
        format: "PLY (ascii)",
        expected: data_len + 1,
        got: data_len,
    }
}

fn read_vertices<'a, I>(
    tokens: &mut I,
    element: &Element,
    builder: &mut MeshBuilder,
    flip_v: bool,
    data_len: usize,
) -> Result<(), FormatError>
where
    I: Iterator<Item = &'a str> + Clone,
{
    let mut plan = FieldPlan::checked_vertex_plan(element, "PLY (ascii)")?;
    if let Some(open) = WideColors::open_in(&plan) {
        wide_colors(tokens.clone(), &plan, element.count, open, data_len)?.apply(&mut plan);
    }
    let has_uvs = super::plan::has_texture_coordinates(&plan);
    if has_uvs {
        builder.mark_texture_coordinates();
    }
    for _ in 0..element.count {
        let mut fields = VertexFields::default();
        for (route, ty) in &plan {
            if let FieldPlan::List(count_ty) = route {
                let count = read_count_token(tokens, *count_ty, data_len)?;
                for _ in 0..count {
                    let tok = tokens.next().ok_or(truncated(data_len))?;
                    apply_scalar(tok, *ty, FieldPlan::Skip, &mut fields)?;
                }
                continue;
            }
            let tok = tokens.next().ok_or(truncated(data_len))?;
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
            let uv = if flip_v {
                crate::support::texture_coordinates::flip_vertical(fields.uv)
            } else {
                fields.uv
            };
            v = v.with_uv(uv);
        }
        builder.push_vertex(v);
    }
    Ok(())
}

/// Which color ranges the values of the vertex rows show to be wide, stopping once all `open` are.
fn wide_colors<'a>(
    mut tokens: impl Iterator<Item = &'a str>,
    plan: &[(FieldPlan, ScalarType)],
    rows: usize,
    open: WideColors,
    data_len: usize,
) -> Result<WideColors, FormatError> {
    let mut seen = WideColors::default();
    for _ in 0..rows {
        for (route, ty) in plan {
            if let FieldPlan::List(count_ty) = route {
                for _ in 0..read_count_token(&mut tokens, *count_ty, data_len)? {
                    tokens.next().ok_or_else(|| truncated(data_len))?;
                }
                continue;
            }
            let tok = tokens.next().ok_or_else(|| truncated(data_len))?;
            // A token that does not parse is refused when the rows are read.
            if matches!(ty, ScalarType::Float | ScalarType::Double) {
                if let Ok(value) = tok.parse() {
                    seen.see_float(*route, value);
                }
            } else if let Ok(value) = tok.parse() {
                seen.see_integer(*route, *ty, value);
            }
        }
        if seen == open {
            break;
        }
    }
    Ok(seen)
}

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

/// All-zero is the missing-normal sentinel; the vertex keeps its default normal.
fn has_nonzero_normal(normal: &[f32; 3]) -> bool {
    normal.iter().any(|&n| n != 0.0)
}

fn read_faces<'a, I>(
    tokens: &mut I,
    element: &Element,
    builder: &mut MeshBuilder,
    faces: &mut Faces,
    data_len: usize,
) -> Result<(), FormatError>
where
    I: Iterator<Item = &'a str>,
{
    // The corner list is found by name; every list must be consumed or rows misalign.
    let Some(indices_prop_idx) = super::plan::face_corner_list(element) else {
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
        if element
            .properties
            .iter()
            .any(|p| matches!(p, Property::List { .. }))
        {
            return Err(FormatError::Malformed {
                format: "PLY (ascii)",
                offset: 0,
                reason: "face element has no vertex_indices list".to_string(),
            });
        }
        return skip_element(tokens, element, "face", data_len);
    };

    let mut corners: Vec<u32> = Vec::with_capacity(4);
    let mut coords: Vec<f32> = Vec::with_capacity(8);
    let mut ignored = VertexFields::default();
    let texcoord_prop_idx = element
        .properties
        .iter()
        .position(|p| matches!(p, Property::List { name, .. } if name == "texcoord"));

    for _ in 0..element.count {
        corners.clear();
        coords.clear();
        for (i, prop) in element.properties.iter().enumerate() {
            let Property::List {
                count_ty, elem_ty, ..
            } = prop
            else {
                if let Property::Scalar { ty, .. } = prop {
                    let tok = tokens.next().ok_or_else(|| truncated(data_len))?;
                    apply_scalar(tok, *ty, FieldPlan::Skip, &mut ignored)?;
                }
                continue;
            };
            let n = read_count_token(tokens, *count_ty, data_len)?;
            if i == indices_prop_idx {
                // Read every corner before triangulating: `FaceTexCoords` needs them all.
                for _ in 0..n {
                    corners.push(read_u32_token(tokens, *elem_ty, data_len)?);
                }
            } else if Some(i) == texcoord_prop_idx {
                for _ in 0..n {
                    coords.push(read_texcoord_token(tokens, *elem_ty, data_len)?);
                }
            } else {
                for _ in 0..n {
                    let tok = tokens.next().ok_or_else(|| truncated(data_len))?;
                    apply_scalar(tok, *elem_ty, FieldPlan::Skip, &mut ignored)?;
                }
            }
        }
        let face_coords = texcoord_prop_idx.map(|_| coords.as_slice());
        faces.push_face(builder, &corners, face_coords, 0)?;
    }
    Ok(())
}

fn read_texcoord_token<'a, I>(
    tokens: &mut I,
    ty: ScalarType,
    data_len: usize,
) -> Result<f32, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let tok = tokens.next().ok_or(truncated(data_len))?;
    if !matches!(ty, ScalarType::Float | ScalarType::Double) && tok.parse::<i64>().is_err() {
        return Err(FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: "texture coordinate is not an integer".to_string(),
        });
    }
    tok.parse::<f32>()
        .map_err(|_| FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: "texture coordinate is not a number".to_string(),
        })
        .and_then(|value| crate::finite_coordinate(value, "PLY (ascii)", 0))
}

fn read_u32_token<'a, I>(
    tokens: &mut I,
    ty: ScalarType,
    data_len: usize,
) -> Result<u32, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    read_integral_token(tokens, ty, data_len, "list index")
}

fn read_count_token<'a, I>(
    tokens: &mut I,
    ty: ScalarType,
    data_len: usize,
) -> Result<u32, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    read_integral_token(tokens, ty, data_len, "list count")
}

fn read_integral_token<'a, I>(
    tokens: &mut I,
    ty: ScalarType,
    data_len: usize,
    what: &str,
) -> Result<u32, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let tok = tokens.next().ok_or(truncated(data_len))?;
    if !matches!(ty, ScalarType::Float | ScalarType::Double) {
        return parse_index(tok);
    }
    // A double holds every u32 exactly; a float is rounded as the file declares it.
    let value = if matches!(ty, ScalarType::Double) {
        tok.parse::<f64>().ok()
    } else {
        tok.parse::<f32>().ok().map(f64::from)
    }
    .ok_or_else(|| FormatError::Malformed {
        format: "PLY (ascii)",
        offset: 0,
        reason: format!("bad {what}"),
    })?;
    if value >= 0.0 && value <= f64::from(u32::MAX) && value.fract() == 0.0 {
        Ok(value as u32)
    } else {
        Err(FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: format!("{what} must be a non-negative integer"),
        })
    }
}

fn skip_element<'a, I>(
    tokens: &mut I,
    element: &Element,
    _name: &str,
    data_len: usize,
) -> Result<(), FormatError>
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
            reason: "cannot skip unknown list element".to_string(),
        });
    }
    if element.properties.is_empty() {
        return Ok(());
    }
    if element
        .count
        .checked_mul(element.properties.len())
        .is_none()
    {
        return Err(FormatError::Malformed {
            format: "PLY (ascii)",
            offset: 0,
            reason: "unknown scalar element declares too many values".to_string(),
        });
    }
    let mut ignored = VertexFields::default();
    for _ in 0..element.count {
        for property in &element.properties {
            let Property::Scalar { ty, .. } = property else {
                continue;
            };
            let tok = tokens.next().ok_or_else(|| truncated(data_len))?;
            apply_scalar(tok, *ty, FieldPlan::Skip, &mut ignored)?;
        }
    }
    Ok(())
}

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
                reason: "bad float".to_string(),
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
                reason: "bad integer".to_string(),
            })?;
            if let FieldPlan::Color { channel, white } = route {
                fields.color[channel] = super::color::from_integer(v, white);
            } else {
                // An integer property must parse as an integer; the token is then parsed as f32.
                let value = tok.parse::<f32>().map_err(|_| FormatError::Malformed {
                    format: "PLY (ascii)",
                    offset: 0,
                    reason: "bad integer".to_string(),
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
        FieldPlan::Color { channel, white } => {
            fields.color[channel] = super::color::from_float(value, white);
        }
        _ => {}
    }
}

fn parse_index(tok: &str) -> Result<u32, FormatError> {
    tok.parse::<u32>().map_err(|_| FormatError::Malformed {
        format: "PLY (ascii)",
        offset: 0,
        reason: "bad index".to_string(),
    })
}

#[cfg(test)]
mod tests;
