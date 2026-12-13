use super::header::{Element, Property, ScalarType};
use crate::error::FormatError;

/// How one declared vertex property is read and which `Vertex` field
/// receives its value. The paired `ScalarType` is the property's own type,
/// or the list element type for [`FieldPlan::List`].
#[derive(Clone, Copy, Debug)]
pub(crate) enum FieldPlan {
    /// Route to position component (index 0..3).
    Position(usize),
    /// Route to normal component (index 0..3).
    Normal(usize),
    /// Route to color channel (index 0..3 for r/g/b/a).
    Color(usize),
    /// Route to UV coordinate component (index 0..1).
    Uv(usize),
    /// Read but discard (unknown property like `confidence`).
    Skip,
    /// Consume a list with this count type; its element type is in the plan.
    List(ScalarType),
}

impl FieldPlan {
    /// Build a plan for a vertex element, refusing a non-empty element that
    /// reads no scalar property. A row with no property at all consumes no
    /// input, so the loop at the call site would run `element.count` times
    /// without reaching the truncation check; an element with only list
    /// properties has no position to read.
    pub(crate) fn checked_vertex_plan(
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

    /// Build a plan from a vertex element's property list.
    pub(crate) fn vertex_plan(element: &Element) -> Vec<(FieldPlan, ScalarType)> {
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
        // UV names. `s`/`t` are the common PLY names, `texture_u`/`texture_v`
        // come from some scanners. Bare `u`/`v` are not mapped: they clash
        // with vertex letter names in some files.
        "s" | "texture_u" | "tu" => FieldPlan::Uv(0),
        "t" | "texture_v" | "tv" => FieldPlan::Uv(1),
        _ => FieldPlan::Skip,
    }
}
