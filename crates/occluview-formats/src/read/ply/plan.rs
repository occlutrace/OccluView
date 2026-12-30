//! Maps PLY vertex properties to position, normal, color and UV fields, skipping unknown names.
//! A nonempty vertex element with only list properties is refused.

use super::header::{Element, Property, ScalarType};
use crate::error::FormatError;

#[derive(Clone, Copy, Debug)]
pub(super) enum FieldPlan {
    Position(usize),
    Normal(usize),
    Color(usize),
    Uv(usize),
    Skip,
    /// A list: `ScalarType` is the count type, not the element type.
    List(ScalarType),
}

impl FieldPlan {
    pub(super) fn checked_vertex_plan(
        element: &Element,
        format: &'static str,
    ) -> Result<Vec<(FieldPlan, ScalarType)>, FormatError> {
        let plan = Self::vertex_plan(element);
        if plan.iter().all(|(field, _)| matches!(field, Self::List(_))) && element.count > 0 {
            return Err(FormatError::Malformed {
                format,
                offset: 0,
                reason: format!(
                    "vertex element declares {} rows and no scalar property to read them from",
                    element.count
                ),
            });
        }
        Ok(plan)
    }

    fn vertex_plan(element: &Element) -> Vec<(FieldPlan, ScalarType)> {
        element
            .properties
            .iter()
            .map(|p| match p {
                Property::Scalar { name, ty } => (route(name), *ty),
                Property::List {
                    count_ty, elem_ty, ..
                } => (Self::List(*count_ty), *elem_ty),
            })
            .collect()
    }
}

pub(super) fn uv_axis(name: &str) -> Option<usize> {
    match name {
        "s" | "texture_u" | "tu" => Some(0),
        "t" | "texture_v" | "tv" => Some(1),
        _ => None,
    }
}

pub(super) fn has_texture_coordinates(plan: &[(FieldPlan, ScalarType)]) -> bool {
    plan.iter()
        .any(|(field, _)| matches!(field, FieldPlan::Uv(_)))
}

/// Position of the list with the corners of a face. Writers name it `vertex_indices` or
/// `vertex_index`; the first name wins when a file has both.
pub(super) fn face_corner_list(element: &Element) -> Option<usize> {
    ["vertex_indices", "vertex_index"]
        .iter()
        .find_map(|wanted| {
            element
                .properties
                .iter()
                .position(|p| matches!(p, Property::List { name, .. } if name == wanted))
        })
}

fn route(name: &str) -> FieldPlan {
    match name {
        "x" => FieldPlan::Position(0),
        "y" => FieldPlan::Position(1),
        "z" => FieldPlan::Position(2),
        "nx" => FieldPlan::Normal(0),
        "ny" => FieldPlan::Normal(1),
        "nz" => FieldPlan::Normal(2),
        "red" | "r" => FieldPlan::Color(0),
        "green" | "g" => FieldPlan::Color(1),
        "blue" | "b" => FieldPlan::Color(2),
        "alpha" | "a" => FieldPlan::Color(3),
        // `u`/`v` clash with vertex letter names in some files.
        _ => uv_axis(name).map_or(FieldPlan::Skip, FieldPlan::Uv),
    }
}
