//! Maps PLY vertex properties to position, normal, color and UV fields, skipping unknown names.
//! A nonempty vertex element with only list properties is refused.

use super::color::{BYTE_WHITE, FLOAT_BYTE_SCALE_ABOVE, sixteen_bit_white};
use super::header::{Element, Property, ScalarType};
use crate::error::FormatError;

#[derive(Clone, Copy, Debug)]
pub(super) enum FieldPlan {
    Position(usize),
    Normal(usize),
    Color {
        channel: usize,
        /// Integer value of full intensity.
        white: i64,
    },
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

    pub(super) fn byte_color(channel: usize) -> Self {
        Self::Color {
            channel,
            white: BYTE_WHITE,
        }
    }

    /// A float color counts 0..1 until the values of its file show otherwise.
    fn scaled_for(self, ty: ScalarType) -> Self {
        match self {
            Self::Color { channel, .. } if is_float(ty) => Self::Color { channel, white: 1 },
            other => other,
        }
    }

    fn vertex_plan(element: &Element) -> Vec<(FieldPlan, ScalarType)> {
        element
            .properties
            .iter()
            .map(|p| match p {
                Property::Scalar { name, ty } => (route(name).scaled_for(*ty), *ty),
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

fn is_float(ty: ScalarType) -> bool {
    matches!(ty, ScalarType::Float | ScalarType::Double)
}

/// The color kinds of a file whose values use the wider of their two ranges.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct WideColors {
    /// Some 16-bit color is above 255, so 16-bit colors use their whole type.
    sixteen_bit: bool,
    /// Some float color is well above 1, so float colors count 0..255.
    float: bool,
}

impl WideColors {
    /// The kinds the plan has at all; `None` when no color range depends on the values.
    pub(super) fn open_in(plan: &[(FieldPlan, ScalarType)]) -> Option<Self> {
        let has = |wanted: fn(ScalarType) -> bool| {
            plan.iter()
                .any(|(field, ty)| matches!(field, FieldPlan::Color { .. }) && wanted(*ty))
        };
        let open = Self {
            sixteen_bit: has(|ty| sixteen_bit_white(ty).is_some()),
            float: has(is_float),
        };
        (open != Self::default()).then_some(open)
    }

    pub(super) fn see_integer(&mut self, field: FieldPlan, ty: ScalarType, value: i64) {
        self.sixteen_bit |= matches!(field, FieldPlan::Color { .. })
            && sixteen_bit_white(ty).is_some()
            && value > BYTE_WHITE;
    }

    pub(super) fn see_float(&mut self, field: FieldPlan, value: f32) {
        self.float |= matches!(field, FieldPlan::Color { .. })
            && value.is_finite()
            && value > FLOAT_BYTE_SCALE_ABOVE;
    }

    /// Give every color of a wide kind its full intensity.
    pub(super) fn apply(self, plan: &mut [(FieldPlan, ScalarType)]) {
        for (field, ty) in plan {
            let FieldPlan::Color { white, .. } = field else {
                continue;
            };
            if self.float && is_float(*ty) {
                *white = BYTE_WHITE;
            }
            if self.sixteen_bit
                && let Some(full) = sixteen_bit_white(*ty)
            {
                *white = full;
            }
        }
    }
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
        "red" | "r" => FieldPlan::byte_color(0),
        "green" | "g" => FieldPlan::byte_color(1),
        "blue" | "b" => FieldPlan::byte_color(2),
        "alpha" | "a" => FieldPlan::byte_color(3),
        // `u`/`v` clash with vertex letter names in some files.
        _ => uv_axis(name).map_or(FieldPlan::Skip, FieldPlan::Uv),
    }
}
