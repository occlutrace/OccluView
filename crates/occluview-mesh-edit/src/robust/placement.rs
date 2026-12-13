use glam::{DMat3, DVec3};

use super::{RobustCsgError, RobustMesh};

/// Apply a column-major affine transform and optionally reverse winding.
///
/// Each coordinate is summed in the written order; changing the order reassociates the sum.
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
                .ok_or_else(|| RobustCsgError::InvalidTransform {
                    reason: "transformed position is non-finite".to_string(),
                })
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

/// Returns the linear determinant; a negative value marks a mirrored placement.
///
/// Transforms whose condition estimate reaches `1.0e10` are refused.
pub(super) fn placement_handedness(transform: &[f64; 12]) -> Result<f64, RobustCsgError> {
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
    // Dimensionless product of the operator norms; this is a conditioning ceiling.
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
