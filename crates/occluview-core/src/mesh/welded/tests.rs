//! The welded form must give every corner what the unwelded soup gives it.

use std::collections::HashMap;

use super::*;

/// A folded, bumpy sheet as soup: a crease, a doubled facet, a sliver, two positions that
/// differ only below the join distance, and file normals that are good, zero, huge or flipped.
fn soup(cells: u16, dirt: impl Fn(usize) -> Option<[f32; 3]>) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let at = |i: u16, j: u16| {
        let (x, y) = (f32::from(i) * 0.3, f32::from(j) * 0.3);
        let fold = if i > cells / 2 {
            f32::from(i - cells / 2) * 0.9
        } else {
            0.0
        };
        [x, y, (x * 2.0).sin() * (y * 3.0).cos() * 0.2 + fold]
    };
    let mut corners = Vec::new();
    for i in 0..cells {
        for j in 0..cells {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            corners.extend([a, b, c, a, c, d]);
        }
    }
    let first = corners[..3].to_vec();
    corners.extend(&first);
    corners.extend([first[0], first[0], first[1]]);
    let mut near = first.clone();
    near[0][2] += 1.0e-7;
    corners.extend(&near);
    let normals = corners
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .map(|(facet, t)| {
            let v = |k: usize| Vec3::from_array(t[k]);
            let good = (v(1) - v(0))
                .cross(v(2) - v(0))
                .normalize_or_zero()
                .to_array();
            dirt(facet).unwrap_or(good)
        })
        .collect();
    (corners, normals)
}

fn assert_same_as_soup(corners: &[[f32; 3]], normals: &[[f32; 3]]) {
    let vertices: Vec<Vertex> = corners
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            Vertex::at(Vec3::from_array(p)).with_normal(Vec3::from_array(normals[i / 3]))
        })
        .collect();
    let count = u32::try_from(vertices.len()).expect("small soup");
    let soup = Mesh::new(None, vertices, (0..count).collect()).expect("soup");

    let mut ids = HashMap::new();
    let mut facets = WeldedFacets {
        normals: normals.to_vec(),
        ..WeldedFacets::default()
    };
    for &position in corners {
        let next = u32::try_from(ids.len()).expect("small soup");
        let id = *ids.entry(position.map(f32::to_bits)).or_insert_with(|| {
            facets.positions.push(position);
            next
        });
        facets.corners.push(id);
    }
    let welded = Mesh::from_welded_facets(None, facets).expect("welded");

    assert!(welded.vertices().len() < soup.vertices().len());
    // Vertices are numbered as their first corners come.
    let mut seen = 0;
    for &index in welded.indices() {
        assert!(index <= seen, "vertex {index} before {seen}");
        seen += u32::from(index == seen);
    }
    assert!(welded.corners_are_samples() && !soup.corners_are_samples());
    assert_eq!(welded.indices().len(), soup.indices().len());
    for (corner, (&w, &s)) in welded.indices().iter().zip(soup.indices()).enumerate() {
        let (w, s) = (welded.vertices()[w as usize], soup.vertices()[s as usize]);
        assert_eq!(
            (w.position.map(f32::to_bits), w.normal.map(f32::to_bits)),
            (s.position.map(f32::to_bits), s.normal.map(f32::to_bits)),
            "corner {corner}"
        );
    }
    assert_eq!(welded.bbox(), soup.bbox());
    assert_eq!(
        format!("{:?}", welded.principal_frame_cached()),
        format!("{:?}", soup.principal_frame_cached())
    );
}

#[test]
fn good_file_normals_give_the_soup_corners() {
    let (corners, normals) = soup(20, |_| None);
    assert_same_as_soup(&corners, &normals);
}

#[test]
fn mixed_bad_file_normals_give_the_soup_corners() {
    let (corners, normals) = soup(20, |facet| match facet % 11 {
        0 => Some([0.0; 3]),
        1 => Some([1.0e30; 3]),
        2 => Some([0.0, 0.0, -5.0]),
        _ => None,
    });
    assert_same_as_soup(&corners, &normals);
}

#[test]
fn absent_and_disagreeing_file_normals_give_the_soup_corners() {
    let (corners, normals) = soup(12, |_| Some([0.0; 3]));
    assert_same_as_soup(&corners, &normals);
    let (corners, normals) = soup(12, |_| Some([1.0, 0.0, 0.0]));
    assert_same_as_soup(&corners, &normals);
}

#[test]
fn a_corner_past_the_positions_is_refused() {
    let facets = WeldedFacets {
        positions: vec![[0.0; 3]],
        corners: vec![0, 0, 1],
        normals: vec![[0.0, 0.0, 1.0]],
    };
    assert!(Mesh::from_welded_facets(None, facets).is_err());
}
