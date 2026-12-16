//! Affine placement and winding reversal for robust meshes.

use glam::{DMat3, DVec3};

use super::{RobustCsgError, RobustMesh};

/// Apply a column-major affine transform, optionally reversing winding; fails on
/// non-finite positions.
pub(super) fn transform_mesh(
    mesh: &RobustMesh,
    transform: &[f64; 12],
    reverse_winding: bool,
) -> Result<RobustMesh, RobustCsgError> {
    let positions = mesh
        .positions
        .iter()
        .map(|&position| {
            let transformed = [
                transform[0] * position[0]
                    + transform[3] * position[1]
                    + transform[6] * position[2]
                    + transform[9],
                transform[1] * position[0]
                    + transform[4] * position[1]
                    + transform[7] * position[2]
                    + transform[10],
                transform[2] * position[0]
                    + transform[5] * position[1]
                    + transform[8] * position[2]
                    + transform[11],
            ];
            DVec3::from_array(transformed)
                .is_finite()
                .then_some(transformed)
                .ok_or_else(|| invalid_transform("transformed position is non-finite"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut indices = mesh.indices.clone();
    if reverse_winding {
        for triangle in indices.as_chunks_mut::<3>().0 {
            triangle.swap(1, 2);
        }
    }
    Ok(RobustMesh { positions, indices })
}

/// Return the linear determinant (negative means mirrored); rejects non-finite,
/// singular, or ill-conditioned matrices.
pub(super) fn checked_placement_determinant(transform: &[f64; 12]) -> Result<f64, RobustCsgError> {
    if transform.iter().any(|value| !value.is_finite()) {
        return Err(invalid_transform("matrix contains non-finite values"));
    }
    let matrix = DMat3::from_cols(
        DVec3::new(transform[0], transform[1], transform[2]),
        DVec3::new(transform[3], transform[4], transform[5]),
        DVec3::new(transform[6], transform[7], transform[8]),
    );
    let determinant = matrix.determinant();
    if !determinant.is_finite() || determinant == 0.0 {
        return Err(invalid_transform("linear transform is singular"));
    }
    let inverse = matrix.inverse();
    let max_axis = matrix
        .x_axis
        .length()
        .max(matrix.y_axis.length())
        .max(matrix.z_axis.length());
    let max_inverse_axis = inverse
        .x_axis
        .length()
        .max(inverse.y_axis.length())
        .max(inverse.z_axis.length());
    if !inverse.is_finite() || max_axis * max_inverse_axis >= 1.0e10 {
        return Err(invalid_transform("linear transform is too ill-conditioned"));
    }
    Ok(determinant)
}

fn invalid_transform(reason: &str) -> RobustCsgError {
    RobustCsgError::InvalidTransform {
        reason: reason.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn condition_estimate_below_the_limit_is_accepted() {
        let transform = [
            1.0, 0.0, 0.0, 0.0, 1.0e-9, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
        ];
        let determinant = checked_placement_determinant(&transform).expect("well-conditioned");
        assert!((determinant - 1.0e-9).abs() < 1.0e-15);
    }

    #[test]
    fn condition_estimate_above_the_limit_is_refused() {
        let transform = [
            1.0, 0.0, 0.0, 0.0, 1.0e-11, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
        ];
        assert!(matches!(
            checked_placement_determinant(&transform),
            Err(RobustCsgError::InvalidTransform { .. })
        ));
    }

    #[test]
    fn non_finite_transformed_position_is_refused() {
        let mesh = RobustMesh {
            positions: vec![[2.0, 0.0, 0.0]],
            indices: Vec::new(),
        };
        let transform = [
            f64::MAX,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
        ];
        assert!(matches!(
            transform_mesh(&mesh, &transform, false),
            Err(RobustCsgError::InvalidTransform { .. })
        ));
    }
}
