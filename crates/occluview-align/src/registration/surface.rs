//! One scan as the search reads it: even clouds of eligible surface, plus triangles when memory allows.

use glam::{DAffine3, DMat3, DVec3};

use occluview_geometry::surface::{BuildOutcome, GeometryControl, Soup, SurfaceIndex};

use super::cloud::{Cloud, CloudBuilder};
use super::seat::{Exact, Probe};
use crate::sample::vertex_at;
use crate::MeshInput;

/// World origin and cloud spacings for one search; lengths are in millimeters.
#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    /// World-frame origin subtracted from every position, in millimeters.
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

fn mapped_normal(matrix: DMat3, normal: DVec3) -> Option<DVec3> {
    let transformed = matrix * normal;
    let scale = transformed.abs().max_element();
    if !transformed.is_finite() || scale <= 0. {
        return None;
    }
    let normalized = (transformed / scale).normalize_or_zero();
    (normalized.is_finite() && normalized.length_squared() > 0.).then_some(normalized)
}

/// Eligible triangle area in square millimeters and its area-weighted centroid in the world frame.
pub(super) fn area_and_centre(mesh: MeshInput<'_>) -> (f64, DVec3) {
    let (mut area, mut centre, mut omitted) = (0., DVec3::ZERO, 0);
    for ([first, second, third], _) in world_triangles(mesh, DVec3::ZERO, &mut omitted, None) {
        let piece = (second - first).cross(third - first).length() * 0.5;
        if piece.is_finite() && piece > 0. {
            area += piece;
            centre += ((first + second + third) / 3. - centre) * (piece / area);
        }
    }
    (area, centre)
}

/// One scan read into work-frame clouds, with its triangle index when built.
pub(super) struct ReadScan {
    pub fine: Cloud,
    pub coarse: Cloud,
    /// Eligible triangle area added to the fine cloud, in square millimeters.
    pub area: f64,
    /// Triangles skipped for naming a vertex outside the mesh.
    pub omitted: usize,
    exact: Option<SurfaceIndex>,
    admission: GeometryControl,
}

impl ReadScan {
    /// Read `mesh` into work-frame clouds and index its triangles when `admission` allows; a partial or empty build leaves `exact` unset.
    pub(super) fn read(mesh: MeshInput<'_>, layout: &Layout, admission: GeometryControl) -> Self {
        let mut omitted = 0;
        let mut gather = CloudBuilder::new(layout.fine_mm);
        let normal_matrix = authored_normal_matrix(mesh.world_from_local.matrix3);
        for (corners, normal) in
            world_triangles(mesh, layout.origin, &mut omitted, normal_matrix)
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

    pub(super) fn indexed(&self) -> Option<Exact<'_>> {
        self.exact.as_ref().map(|index| Exact {
            index,
            control: &self.admission,
        })
    }

    /// Winding and normal-frame coherence of the complete index, or `None` when no complete index was built.
    pub(super) fn coherent(&self) -> Option<bool> {
        self.exact.as_ref().map(SurfaceIndex::orientation_coherent)
    }
}

/// One probe for every `stride`-th cloud point, carrying its anchor and `stride` times its area;
/// a `most` budget of zero keeps one probe from a non-empty cloud.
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

/// Cloud-point step that keeps the probe count at most `most`, treating zero as one.
pub(super) fn stride(cloud: &Cloud, most: usize) -> usize {
    cloud.points.len().div_ceil(most.max(1)).max(1)
}

#[cfg(test)]
mod tests {
    use occluview_geometry::surface::Soup;

    use super::*;
    use crate::{SearchControl, SearchSettings};

    fn layout() -> Layout {
        Layout {
            origin: DVec3::new(1., 2., 3.),
            fine_mm: 0.3,
            coarse_mm: 1.,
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
        let positions = [
            0., 0., 0., 1., 0., 0., 0., 1., 0.,
            5., 5., 5., 6., 5., 5., 5., 6., 5.,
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
        let (area, centre) = area_and_centre(mesh);
        assert!((area - 0.5).abs() < 1e-12);
        assert!(centre.distance(DVec3::new(10. + 1. / 3., 1. / 3., 0.)) < 1e-12);
        let admission = SearchControl::default().surface_control(&SearchSettings::default());
        let side = ReadScan::read(mesh, &layout(), admission);
        assert!((side.area - 0.5).abs() < 1e-9);
        assert_eq!(side.omitted, 1);
        assert!(side.indexed().is_some());
        for point in &side.fine.points {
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

    #[test]
    fn a_zero_probe_budget_returns_one_probe() {
        let mut gather = CloudBuilder::new(0.5);
        gather.add_triangle([
            DVec3::new(0., 0., 0.),
            DVec3::new(0.5, 0., 0.),
            DVec3::new(0., 0.5, 0.),
        ]);
        let cloud = gather.finish();
        assert_eq!(
            probes(&cloud, 0).len(),
            1,
            "a zero budget keeps one probe"
        );
    }

    #[test]
    fn a_zero_probe_budget_keeps_one_probe_from_many_points() {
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
        let kept = probes(&cloud, 0);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].position, cloud.points[0].anchor);
    }

    #[test]
    fn an_empty_cloud_yields_no_probes() {
        let empty = CloudBuilder::new(0.5).finish();
        assert!(probes(&empty, 0).is_empty());
        assert!(probes(&empty, 10).is_empty());
    }
}
