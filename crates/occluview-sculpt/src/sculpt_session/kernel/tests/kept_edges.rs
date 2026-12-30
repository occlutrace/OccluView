//! A welded mesh that keeps its edges sculpts like the same surface as triangle soup.

use crate::sculpt_session::{BrushMode, Dab, SculptSession};
use glam::DVec3;
use occluview_geometry::closest_point_on_triangle;

/// A curved grid with a very short edge every fourth column, so that refinement has both
/// long edges to split and short ones to collapse.
fn grid() -> (Vec<f32>, Vec<u32>) {
    let side = 31_u32;
    let mut verts = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let squeeze = if x % 4 == 1 { -0.17 } else { 0.0 };
            let (px, py) = (x as f32 * 0.2 + squeeze - 3.0, y as f32 * 0.2 - 3.0);
            verts.extend_from_slice(&[px, py, 0.08 * (px * px + py * py)]);
        }
    }
    let mut tris = Vec::new();
    for y in 0..side - 1 {
        for x in 0..side - 1 {
            let a = y * side + x;
            tris.extend_from_slice(&[a, a + 1, a + side + 1, a, a + side + 1, a + side]);
        }
    }
    (verts, tris)
}

/// Stroke the middle with every brush and return the corners of every face, with the number
/// of opening positions (welded groups) that no face uses any more.
fn sculpted(mut session: SculptSession) -> (Vec<[DVec3; 3]>, usize) {
    let opening = session.topology.group_count();
    for mode in 0..5 {
        session.start_stroke();
        for step in 0..6 {
            session.dab(&Dab {
                center: DVec3::new(-0.9 + 0.3 * f64::from(step), 0.0, 0.0),
                radius: 1.5,
                strength: 0.6,
                view: DVec3::NEG_Z,
                mode: BrushMode::from_u32(mode).expect("brush mode"),
            });
        }
        session.end_stroke();
    }
    let corner = |index: u32| {
        let at = index as usize * 3;
        DVec3::new(
            f64::from(session.verts[at]),
            f64::from(session.verts[at + 1]),
            f64::from(session.verts[at + 2]),
        )
    };
    let mut used = vec![false; session.topology.group_count()];
    for &index in session.faces() {
        used[session.topology.group_of(index) as usize] = true;
    }
    let retired = used[..opening].iter().filter(|&&used| !used).count();
    let corners = session
        .faces()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|face| [corner(face[0]), corner(face[1]), corner(face[2])])
        .collect();
    (corners, retired)
}

/// Largest distance in millimeters from a corner of `from` to the surface `onto`.
fn farthest(from: &[[DVec3; 3]], onto: &[[DVec3; 3]]) -> f64 {
    let mut corners: Vec<DVec3> = from.iter().flatten().copied().collect();
    corners.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    corners.dedup();
    corners
        .iter()
        .map(|&point| {
            onto.iter()
                .map(|&[a, b, c]| closest_point_on_triangle(point, a, b, c).distance(point))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

fn apart(left: &[[DVec3; 3]], right: &[[DVec3; 3]]) -> f64 {
    farthest(left, right).max(farthest(right, left))
}

#[test]
fn a_welded_mesh_that_keeps_its_edges_stays_on_the_surface_its_soup_gives() {
    let (verts, tris) = grid();
    let soup_verts: Vec<f32> = tris
        .iter()
        .flat_map(|&index| verts[index as usize * 3..][..3].to_vec())
        .collect();
    let soup_tris: Vec<u32> = (0..u32::try_from(tris.len()).expect("small grid")).collect();
    let session = |v: &[f32], t: &[u32]| SculptSession::new(v.to_vec(), t.to_vec()).expect("grid");

    let (soup, soup_retired) = sculpted(session(&soup_verts, &soup_tris));
    let mut welded = session(&verts, &tris);
    welded.keep_edges();
    let (kept, kept_retired) = sculpted(welded);
    let (_, unrestricted_retired) = sculpted(session(&verts, &tris));

    assert!(
        unrestricted_retired > 0,
        "the fixture must make an unrestricted welded mesh collapse edges"
    );
    assert_eq!((soup_retired, kept_retired), (0, 0));
    // Splitting orders differ slightly, so the surfaces are compared, within 5 micrometers.
    let distance = apart(&kept, &soup);
    assert!(distance <= 0.005, "{distance} mm apart");
}
