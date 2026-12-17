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
            soup: Soup {
                positions: &positions,
                indices: &indices,
                mask: None,
            },
            world_from_local: DAffine3::from_scale(scale),
            revision: 0,
        };
        let admission = SearchControl::default().surface_control(&SearchSettings::default());
        let side = ReadScan::read(mesh, &layout(), admission);
        let exact = side.exact.as_ref().expect("indexed triangle");
        assert!(!side.fine.points.is_empty());
        for cloud in [&side.fine, &side.coarse] {
            for point in &cloud.points {
                let hit = exact
                    .nearest(point.anchor, 1.)
                    .expect("sample lies on triangle");
                assert!(point.normal.dot(hit.normal) > 1. - 1e-12);
                assert!(point.normal.dot(DVec3::Z) > 1. - 1e-12);
            }
        }
    }
}

#[test]
fn a_scan_is_read_in_the_work_frame_without_its_excluded_part() {
    let positions = [
        0., 0., 0., 1., 0., 0., 0., 1., 0., 5., 5., 5., 6., 5., 5., 5., 6., 5.,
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
    let (area, centre, omitted) = area_and_centre(mesh);
    assert!((area - 0.5).abs() < 1e-12);
    assert!(centre.distance(DVec3::new(10. + 1. / 3., 1. / 3., 0.)) < 1e-12);
    assert_eq!(omitted, 1);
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
    assert_eq!(probes(&cloud, 0).len(), 1, "a zero budget keeps one probe");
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
