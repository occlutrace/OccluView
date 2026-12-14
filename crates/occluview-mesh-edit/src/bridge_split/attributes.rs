use glam::{DVec2, DVec3};

use crate::EditVertex;

/// Payload bits of a vertex: normal and UV `f32` bits plus the color bytes.
/// Bit equality, so `0.0` and `-0.0` are different keys.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct VertexAttributeKey {
    normal: [u32; 3],
    color: [u8; 4],
    uv: [u32; 2],
}

impl From<EditVertex> for VertexAttributeKey {
    fn from(vertex: EditVertex) -> Self {
        Self {
            normal: vertex.normal.map(f32::to_bits),
            color: vertex.color,
            uv: vertex.uv.map(f32::to_bits),
        }
    }
}

/// Blend normal, color and UV at `t` (clamped to 0..1); the caller supplies the position.
/// The blended normal is normalized unless its squared length is at most `f64::EPSILON`,
/// in which case it is zero; each color channel rounds to the nearest `u8`.
pub(super) fn interpolate_vertex(
    first: EditVertex,
    second: EditVertex,
    t: f64,
    position: DVec3,
) -> EditVertex {
    let t = t.clamp(0.0, 1.0);
    let first_normal = DVec3::from_array(first.normal.map(f64::from));
    let second_normal = DVec3::from_array(second.normal.map(f64::from));
    let blended_normal = first_normal.lerp(second_normal, t);
    let normal = if blended_normal.length_squared() > f64::EPSILON {
        blended_normal.normalize()
    } else {
        DVec3::ZERO
    };
    let first_uv = DVec2::from_array(first.uv.map(f64::from));
    let second_uv = DVec2::from_array(second.uv.map(f64::from));
    let uv = first_uv.lerp(second_uv, t);
    let mut color = [0_u8; 4];
    for (channel, output) in color.iter_mut().enumerate() {
        let value = f64::from(first.color[channel])
            + (f64::from(second.color[channel]) - f64::from(first.color[channel])) * t;
        *output = rounded_u8(value);
    }

    EditVertex {
        position: position.as_vec3().to_array(),
        normal: normal.as_vec3().to_array(),
        color,
        uv: uv.as_vec2().to_array(),
    }
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rounded_u8(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use glam::DVec3;

    use crate::EditVertex;

    use super::interpolate_vertex;

    #[test]
    fn interpolate_vertex_clamps_t_and_zeroes_cancelled_normals() {
        let first = EditVertex {
            position: [0.0; 3],
            normal: [1.0, 0.0, 0.0],
            color: [10, 20, 30, 255],
            uv: [0.0, 1.0],
        };
        let second = EditVertex {
            position: [1.0; 3],
            normal: [-1.0, 0.0, 0.0],
            color: [11, 40, 60, 255],
            uv: [1.0, 0.0],
        };
        let position = DVec3::new(0.5, 0.5, 0.5);

        let blended = interpolate_vertex(first, second, 0.5, position);
        assert_eq!(blended.normal, [0.0; 3]);
        assert_eq!(blended.color, [11, 30, 45, 255]);
        assert_eq!(blended.uv, [0.5, 0.5]);
        assert_eq!(blended.position, [0.5; 3]);

        let clamped_low = interpolate_vertex(first, second, -1.0, position);
        assert_eq!(clamped_low.normal, first.normal);
        assert_eq!(clamped_low.color, first.color);
        assert_eq!(clamped_low.uv, first.uv);
        assert_eq!(clamped_low.position, [0.5; 3]);

        let clamped_high = interpolate_vertex(first, second, 2.0, position);
        assert_eq!(clamped_high.normal, second.normal);
        assert_eq!(clamped_high.color, second.color);
        assert_eq!(clamped_high.uv, second.uv);
        assert_eq!(clamped_high.position, [0.5; 3]);
    }
}
