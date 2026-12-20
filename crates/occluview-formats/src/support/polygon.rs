//! Triangulation of polygon faces: a fan where it covers the face, ear clipping otherwise.

use glam::{DVec3, Vec3};

use crate::error::FormatError;

/// Triangulates `points` into `out`, keeping the face outline and winding.
pub(crate) fn triangulate(
    points: &[Vec3],
    out: &mut Vec<[usize; 3]>,
    format: &'static str,
    offset: usize,
) -> Result<(), FormatError> {
    out.clear();
    let n = points.len();
    if n < 3 {
        return Ok(());
    }
    let at = |i: usize| points[i].as_dvec3();
    let normal = (0..n).fold(DVec3::ZERO, |sum, i| sum + at(i).cross(at((i + 1) % n)));
    let slack = 1e-12 * normal.length_squared();
    let fan_covers =
        (1..n - 1).all(|i| (at(i) - at(0)).cross(at(i + 1) - at(0)).dot(normal) >= -slack);
    if fan_covers {
        out.extend((1..n - 1).map(|i| [0, i, i + 1]));
        return Ok(());
    }
    let axis = if normal.x.abs() >= normal.y.abs() && normal.x.abs() >= normal.z.abs() {
        0
    } else if normal.y.abs() >= normal.z.abs() {
        1
    } else {
        2
    };
    let (u, v) = match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    let flat: Vec<f64> = (0..n).flat_map(|i| [at(i)[u], at(i)[v]]).collect();
    let ears = earcutr::earcut::<f64>(&flat, &[], 2).map_err(|_| FormatError::Malformed {
        format,
        offset,
        reason: "polygon face cannot be triangulated".to_string(),
    })?;
    for ear in ears.chunks_exact(3) {
        let mut tri = [ear[0], ear[1], ear[2]];
        if (at(tri[1]) - at(tri[0]))
            .cross(at(tri[2]) - at(tri[0]))
            .dot(normal)
            < 0.0
        {
            tri.swap(1, 2);
        }
        out.push(tri);
    }
    Ok(())
}
