//! One scan as the search reads it: even clouds of its eligible surface at
//! two spacings and, when they fit in memory, its triangles themselves.

use super::cloud::{Cloud, CloudBuilder};
use super::seat::{Exact, Probe};
use crate::sample::vertex_at;
use crate::{MeshInput, RegionPolicy, SurfaceIndex};
use glam::{DAffine3, DMat3, DVec3};
use occluview_geometry::surface::{BuildOutcome, GeometryControl};

/// Where and how finely the scans of one search are read.
#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    /// Work-frame origin: the area-weighted centre of the fixed scan.
    pub origin: DVec3,
    /// Spacing of the fine cloud, in millimetres.
    pub fine_mm: f64,
    /// Spacing of the coarse cloud, in millimetres.
    pub coarse_mm: f64,
    pub regions: RegionPolicy,
}

/// Eligible triangles of a mesh in world coordinates with `origin` taken off.
/// `omitted` counts triangles that name a vertex the mesh does not have.
/// Triangles dropped for an unreadable vertex or a trailing partial index
/// group are not counted.
fn world_triangles<'a>(
    mesh: MeshInput<'a>,
    regions: RegionPolicy,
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
            crate::mask::eligible_region(mesh.soup, *ids, regions)?;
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

/// Match the authored-normal convention and numerical fallback of SurfaceIndex.
fn mapped_normal(matrix: DMat3, normal: DVec3) -> Option<DVec3> {
    let transformed = matrix * normal;
    let scale = transformed.abs().max_element();
    if !transformed.is_finite() || scale <= 0. {
        return None;
    }
    let normalized = (transformed / scale).normalize_or_zero();
    (normalized.is_finite() && normalized.length_squared() > 0.).then_some(normalized)
}

/// Area and area-weighted centre of the eligible surface, in world.
pub(super) fn area_and_centre(mesh: MeshInput<'_>, regions: RegionPolicy) -> (f64, DVec3) {
    let (mut area, mut centre, mut omitted) = (0., DVec3::ZERO, 0);
    for ([first, second, third], _) in world_triangles(mesh, regions, DVec3::ZERO, &mut omitted, None) {
        let piece = (second - first).cross(third - first).length() * 0.5;
        if piece.is_finite() && piece > 0. {
            area += piece;
            centre += ((first + second + third) / 3. - centre) * (piece / area);
        }
    }
    (area, centre)
}

/// One scan, read.
pub(super) struct ReadScan {
    pub fine: Cloud,
    pub coarse: Cloud,
    pub area: f64,
    /// Triangles left out for naming a vertex the mesh does not have.
    /// Out-of-range ids only; other malformed triangles are dropped uncounted.
    pub omitted: usize,
    exact: Option<SurfaceIndex>,
    /// Lifetime and memory admission of `exact` and of queries on it.
    admission: GeometryControl,
}

impl ReadScan {
    /// Read `mesh`. Its triangles are indexed when `admission` has room for
    /// them and the clock allows; otherwise the clouds stand for them.
    pub(super) fn read(mesh: MeshInput<'_>, layout: &Layout, admission: GeometryControl) -> Self {
        let mut omitted = 0;
        let mut gather = CloudBuilder::new(layout.fine_mm);
        let normal_matrix = authored_normal_matrix(mesh.world_from_local.matrix3);
        for (corners, normal) in
            world_triangles(mesh, layout.regions, layout.origin, &mut omitted, normal_matrix)
        {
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

    /// The triangles themselves, when they were indexed.
    pub(super) fn indexed(&self) -> Option<Exact<'_>> {
        self.exact.as_ref().map(|index| Exact {
            index,
            control: &self.admission,
        })
    }

    /// Whether the triangles face one way across shared edges; unknown when
    /// they were not indexed.
    pub(super) fn coherent(&self) -> Option<bool> {
        self.exact.as_ref().map(SurfaceIndex::orientation_coherent)
    }
}

/// At most `most` probes of a cloud at an even stride (one when `most` is zero),
/// each standing on the source surface and carrying the area of `stride` points.
pub(super) fn probes(cloud: &Cloud, most: usize) -> Vec<Probe> {
    let stride = stride(cloud, most);
    #[allow(clippy::cast_precision_loss)]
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

/// The stride at which [`probes`] samples a cloud: at most `most` points,
/// and one point when `most` is zero.
pub(super) fn stride(cloud: &Cloud, most: usize) -> usize {
    cloud.points.len().div_ceil(most.max(1)).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SearchControl, SearchSettings, Soup};

    fn layout() -> Layout {
        Layout {
            origin: DVec3::new(1., 2., 3.),
            fine_mm: 0.3,
            coarse_mm: 1.,
            regions: RegionPolicy::AllEligible,
        }
    }

    #[test]
    fn clouds_and_exact_queries_share_authored_normals_after_reflection() {
        let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
        let indices = [0, 1, 2];
        for scale in [DVec3::new(-1., 1., 1.), DVec3::new(1., 1., 0.)] {
            let mesh = MeshInput {
                soup: Soup { positions: &positions, indices: &indices, mask: None },
                world_from_local: DAffine3::from_scale(scale),
                revision: 0,
            };
            let admission = SearchControl::default().surface_control(&SearchSettings::default());
            let side = ReadScan::read(mesh, &layout(), admission);
            let exact = side.exact.as_ref().expect("indexed triangle");
            assert!(!side.fine.points.is_empty());
            for cloud in [&side.fine, &side.coarse] {
                for point in &cloud.points {
                    let hit = exact.nearest(point.anchor, 1.).expect("sample lies on triangle");
                    assert!(point.normal.dot(hit.normal) > 1. - 1e-12);
                    assert!(point.normal.dot(DVec3::Z) > 1. - 1e-12);
                }
            }
        }
    }

    #[test]
    fn a_scan_is_read_in_the_work_frame_without_its_excluded_part() {
        // Two unit right triangles; the second is excluded by its own vertex.
        let positions = [
            0., 0., 0., 1., 0., 0., 0., 1., 0., //
            5., 5., 5., 6., 5., 5., 5., 6., 5., //
        ];
        let indices = [0, 1, 2, 3, 4, 5, 0, 1, 99];
        let mask = [0, 0, 0, 1, 0, 0];
        let mesh = MeshInput {
            soup: Soup {
                positions: &positions,
                indices: &indices,
                mask: Some(&mask),
            },
            world_from_local: DAffine3::from_translation(DVec3::new(10., 0., 0.)),
            revision: 0,
        };
        let (area, centre) = area_and_centre(mesh, RegionPolicy::AllEligible);
        assert!((area - 0.5).abs() < 1e-12);
        assert!(centre.distance(DVec3::new(10. + 1. / 3., 1. / 3., 0.)) < 1e-12);
        let admission = SearchControl::default().surface_control(&SearchSettings::default());
        let side = ReadScan::read(mesh, &layout(), admission);
        assert!((side.area - 0.5).abs() < 1e-9);
        assert_eq!(side.omitted, 1);
        assert!(side.indexed().is_some());
        for point in &side.fine.points {
            // World x 10..11 less the origin's 1, world y 0..1 less 2.
            assert!((9.0..=10.0).contains(&point.position.x));
            assert!((-2.0..=-1.0).contains(&point.position.y));
            assert!((point.position.z + 3.).abs() < 1e-12);
        }
    }

    #[test]
    fn probes_keep_the_area_of_the_points_they_pass_over() {
        let mut gather = CloudBuilder::new(0.5);
        for i in 0..40u32 {
            let x = f64::from(i) * 0.5;
            gather.add_triangle([
                DVec3::new(x, 0., 0.),
                DVec3::new(x + 0.5, 0., 0.),
                DVec3::new(x, 0.5, 0.),
            ]);
        }
        let cloud = gather.finish();
        let all = probes(&cloud, usize::MAX);
        let some = probes(&cloud, 10);
        assert_eq!(all.len(), cloud.points.len());
        assert!(some.len() <= 10);
        let total = |set: &[Probe]| set.iter().map(|probe| probe.area).sum::<f64>();
        assert!((total(&all) - total(&some)).abs() < 1e-9);
    }
}
