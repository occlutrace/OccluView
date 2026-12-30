//! Triangulation of polygon faces: a fan where it covers the face, ear clipping otherwise.

use glam::{DVec3, Vec3};

use occluview_core::MeshBuilder;

use crate::error::FormatError;

/// Triangulates `points` into `out`, keeping the face outline and winding.
///
/// # Errors
/// [`FormatError::Malformed`], naming `format` and `offset`, when the face has no
/// triangulation.
pub fn triangulate(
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
    if n == 3 {
        out.push([0, 1, 2]);
        return Ok(());
    }
    let at = |i: usize| points[i].as_dvec3();
    let normal = (0..n).fold(DVec3::ZERO, |sum, i| sum + at(i).cross(at((i + 1) % n)));
    let fan_covers = (1..n - 1).all(|i| {
        let (first, second) = (at(i) - at(0), at(i + 1) - at(0));
        let slack = 1e-12 * first.length() * second.length() * normal.length();
        first.cross(second).dot(normal) >= -slack
    });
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
    for &[a, b, c] in ears.as_chunks::<3>().0 {
        let mut tri = [a, b, c];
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

/// Reusable buffers for triangulating faces whose corners index vertices already in a builder.
#[derive(Default)]
pub(crate) struct FaceTriangulator {
    points: Vec<Vec3>,
    triangles: Vec<[usize; 3]>,
}

impl FaceTriangulator {
    /// Pushes the triangles of the face with corner indices `corners` into `builder`.
    pub(crate) fn push_face(
        &mut self,
        builder: &mut MeshBuilder,
        corners: &[u32],
        format: &'static str,
        offset: usize,
    ) -> Result<(), FormatError> {
        self.triangles.clear();
        if corners.len() < 3 {
            return Ok(());
        }
        self.points.clear();
        self.points.extend(
            corners
                .iter()
                .map(|&corner| builder.vertex_position(corner).unwrap_or(Vec3::ZERO)),
        );
        triangulate(&self.points, &mut self.triangles, format, offset)?;
        for &[a, b, c] in &self.triangles {
            builder.push_triangle(corners[a], corners[b], corners[c]);
        }
        Ok(())
    }

    /// Triangles of the last face, as indices into its corners.
    pub(crate) fn triangles(&self) -> &[[usize; 3]] {
        &self.triangles
    }
}

#[cfg(test)]
mod tests;
