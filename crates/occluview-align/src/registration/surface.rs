//! One scan as the search reads it: clouds of eligible surface, plus triangles when memory allows.

use glam::{DAffine3, DMat3, DVec3};

use occluview_geometry::surface::{BuildOutcome, GeometryControl, SurfaceIndex, mapped_normal};

use super::cloud::{Cloud, CloudBuilder};
use super::seat::{Exact, Probe};
use super::solve::WeightedCentroid;
use crate::MeshInput;
use crate::sample::vertex_at;

/// World origin and cloud spacings for one search; lengths are in millimeters.
#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    pub origin: DVec3,
    pub fine_mm: f64,
    pub coarse_mm: f64,
}

/// Eligible triangles in world with `origin` subtracted; an out-of-range id bumps `omitted`.
fn world_triangles<'a>(
    mesh: MeshInput<'a>,
    origin: DVec3,
    omitted: &'a mut usize,
    normal_matrix: Option<DMat3>,
) -> impl Iterator<Item = ([DVec3; 3], Option<DVec3>)> + 'a {
    mesh.soup
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(move |ids| {
            if ids
                .iter()
                .any(|&id| id as usize >= mesh.soup.vertex_count())
            {
                *omitted += 1;
                return None;
            }
            if ids.iter().any(|&id| mesh.soup.is_excluded(id as usize)) {
                return None;
            }
            let local = [
                vertex_at(mesh.soup.positions, ids[0] as usize)?,
                vertex_at(mesh.soup.positions, ids[1] as usize)?,
                vertex_at(mesh.soup.positions, ids[2] as usize)?,
            ];
            let corners = local.map(|point| mesh.world_from_local.transform_point3(point) - origin);
            if corners.iter().any(|point| !point.is_finite()) {
                return None;
            }
            let normal = normal_matrix.and_then(|matrix| {
                mapped_normal(matrix, (local[1] - local[0]).cross(local[2] - local[0]))
            });
            Some((corners, normal))
        })
}

fn authored_normal_matrix(matrix: DMat3) -> Option<DMat3> {
    let determinant = matrix.determinant();
    if !determinant.is_finite() || determinant == 0. {
        return None;
    }
    let inverse = matrix.inverse().transpose();
    inverse.is_finite().then_some(inverse)
}

/// Eligible triangle area, area-weighted centroid in the world frame, and out-of-range ids.
pub(super) fn area_and_centre(mesh: MeshInput<'_>) -> (f64, DVec3, usize) {
    let (mut centroid, mut omitted) = (WeightedCentroid::default(), 0);
    for ([first, second, third], _) in world_triangles(mesh, DVec3::ZERO, &mut omitted, None) {
        let piece = (second - first).cross(third - first).length() * 0.5;
        if piece.is_finite() && piece > 0. {
            centroid.add(piece, (first + second + third) / 3.);
        }
    }
    (centroid.total, centroid.point, omitted)
}

pub(super) struct ReadScan {
    pub fine: Cloud,
    pub coarse: Cloud,
    pub area: f64,
    pub omitted: usize,
    exact: Option<SurfaceIndex>,
    admission: GeometryControl,
}

impl ReadScan {
    pub(super) fn read(mesh: MeshInput<'_>, layout: &Layout, admission: GeometryControl) -> Self {
        let mut omitted = 0;
        let mut gather = CloudBuilder::new(layout.fine_mm);
        let normal_matrix = authored_normal_matrix(mesh.world_from_local.matrix3);
        for (ordinal, (corners, normal)) in
            world_triangles(mesh, layout.origin, &mut omitted, normal_matrix).enumerate()
        {
            if ordinal % 1024 == 0 && admission.checkpoint().is_some() {
                break;
            }
            gather.add_triangle_with_normal(corners, normal);
        }
        let area = gather.area();
        let fine = gather.finish();
        let coarse = fine.coarser(layout.coarse_mm);
        let frame = DAffine3 {
            matrix3: mesh.world_from_local.matrix3,
            translation: mesh.world_from_local.translation - layout.origin,
        };
        let exact = match SurfaceIndex::build_controlled(mesh.soup, frame, &admission) {
            BuildOutcome::Complete(index) => Some(index),
            BuildOutcome::Partial { .. } | BuildOutcome::Empty => None,
        };
        Self {
            fine,
            coarse,
            area,
            omitted,
            exact,
            admission,
        }
    }

    pub(super) fn indexed(&self) -> Option<Exact<'_>> {
        self.exact.as_ref().map(|index| Exact {
            index,
            control: &self.admission,
        })
    }

    pub(super) fn coherent(&self) -> Option<bool> {
        self.exact.as_ref().map(SurfaceIndex::orientation_coherent)
    }
}

/// One probe for every `stride`-th cloud point, carrying its anchor and `stride` times its area.
pub(super) fn probes(cloud: &Cloud, most: usize) -> Vec<Probe> {
    let stride = stride(cloud, most);
    #[allow(
        clippy::cast_precision_loss,
        reason = "stride is bounded by the cloud point count"
    )]
    let scale = stride as f64;
    cloud
        .points
        .iter()
        .step_by(stride)
        .map(|point| Probe {
            position: point.anchor,
            normal: point.normal,
            area: point.area * scale,
        })
        .collect()
}

pub(super) fn stride(cloud: &Cloud, most: usize) -> usize {
    cloud.points.len().div_ceil(most.max(1)).max(1)
}

#[cfg(test)]
mod tests;
