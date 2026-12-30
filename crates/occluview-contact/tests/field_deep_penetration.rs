//! Penetration deeper than the search radius: hand-derived depths, and the sides on which
//! nothing may be painted.

mod support;

use occluview_contact::{NO_CONTACT_MM, SEARCH_RADIUS_MM};
use support::{Mesh, combine, field, plate, quad};

/// Six outward faces of the box `low..=high`; `open_top` leaves out the +Z one.
fn cuboid(low: [f64; 3], high: [f64; 3], open_top: bool) -> Mesh {
    let point = |corner: usize| {
        let axis = |axis: usize| {
            if corner >> axis & 1 == 0 {
                low[axis]
            } else {
                high[axis]
            }
        };
        [axis(0), axis(1), axis(2)]
    };
    // Corner bits are x, y, z. Each quad is counter-clockwise seen from outside.
    let mut quads = vec![
        [0, 2, 3, 1],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    if !open_top {
        quads.push([4, 5, 7, 6]);
    }
    let indices: Vec<u32> = quads
        .iter()
        .flat_map(|&[a, b, c, d]| [a, b, c, a, c, d])
        .collect();
    Mesh::new(&(0..8).map(point).collect::<Vec<_>>(), &indices)
}

fn inside_out(mesh: &Mesh) -> Mesh {
    let mut turned = mesh.clone();
    for triangle in turned.indices.as_chunks_mut::<3>().0 {
        triangle.swap(1, 2);
    }
    turned
}

/// The reading at the subject vertex at `(x, y)`.
fn at(subject: &Mesh, values: &[f32], x: f64, y: f64) -> f32 {
    (0..subject.vertex_count())
        .find(|&vertex| {
            let [px, py, _] = subject.vertex(vertex);
            (px - x).abs() < 1e-6 && (py - y).abs() < 1e-6
        })
        .map_or(f32::NAN, |vertex| values[vertex])
}

fn is_unmeasured(value: f32) -> bool {
    value.to_bits() == NO_CONTACT_MM.to_bits()
}

#[test]
fn a_plate_through_a_solid_reads_the_distance_to_the_nearest_wall() {
    // 10 mm cube around the origin: at (x, y, 0) the nearest wall is 5 - max(|x|, |y|) away.
    let cube = cuboid([-5.0; 3], [5.0; 3], false);
    let subject = plate((4.8, 4.8, 24, 24, 0.0, false));
    let measured = field(&subject, &cube);
    for (vertex, value) in measured.subject_signed_mm.iter().enumerate() {
        let [x, y, _] = subject.vertex(vertex);
        let wanted = x.abs().max(y.abs()) - 5.0;
        assert!(
            (f64::from(*value) - wanted).abs() < 1e-4,
            "({x}, {y}) is {wanted} mm from the wall and reads {value}"
        );
    }
    assert!((measured.stats.deepest_mm - 5.0).abs() < 1e-4);
    assert_eq!(
        measured.diagnostics.subject_penetrating as usize,
        subject.vertex_count()
    );
}

#[test]
fn a_cusp_with_an_open_base_reads_its_full_depth() {
    // A 4 x 4 mm cusp reaches 1.5 mm below the plate; the scan has no surface at its base.
    let cusp = cuboid([-2.0, -2.0, -1.5], [2.0, 2.0, 1.5], true);
    let subject = plate((3.0, 3.0, 12, 12, 0.0, false));
    let measured = field(&subject, &cusp);
    let read = |x, y| f64::from(at(&subject, &measured.subject_signed_mm, x, y));
    assert!(
        (read(0.0, 0.0) + 1.5).abs() < 1e-4,
        "tip: {}",
        read(0.0, 0.0)
    );
    assert!(
        (read(1.0, 0.0) + 1.0).abs() < 1e-4,
        "wall: {}",
        read(1.0, 0.0)
    );
    assert!((read(-1.5, 1.0) + 0.5).abs() < 1e-4, "{}", read(-1.5, 1.0));
    assert!(
        is_unmeasured(at(&subject, &measured.subject_signed_mm, 3.0, 0.0)),
        "1 mm outside the wall is an open gap"
    );
    assert!((measured.stats.deepest_mm - 1.5).abs() < 1e-4);
}

#[test]
fn nothing_is_painted_outside_the_opposing_solids() {
    // The plate passes 2 mm from each of two cubes, inside their common bounds.
    let pair = combine(&[
        cuboid([-6.0, -5.0, -5.0], [-2.0, 5.0, 5.0], false),
        cuboid([2.0, -5.0, -5.0], [6.0, 5.0, 5.0], false),
    ]);
    let subject = plate((1.0, 4.0, 8, 8, 0.0, false));
    for antagonist in [&pair, &inside_out(&pair)] {
        let measured = field(&subject, antagonist);
        assert!(
            measured
                .subject_signed_mm
                .iter()
                .copied()
                .all(is_unmeasured),
            "a point between the cubes is outside both: {:?}",
            measured.subject_signed_mm
        );
    }
}

#[test]
fn a_solid_turned_inside_out_gives_no_deep_reading_inside() {
    let cube = inside_out(&cuboid([-5.0; 3], [5.0; 3], false));
    let subject = plate((4.0, 4.0, 8, 8, 0.0, false));
    let measured = field(&subject, &cube);
    assert!(
        measured
            .subject_signed_mm
            .iter()
            .copied()
            .all(is_unmeasured)
    );
}

#[test]
fn a_stray_fragment_does_not_turn_the_far_side_into_contact() {
    // Both fragments face away from the plate, so the plate is behind their planes.
    let fragments = combine(&[
        quad((-0.2, 0.2, -0.2, 0.2, 5.0, false)),
        quad((-0.2, 0.2, -0.2, 0.2, -5.0, true)),
    ]);
    let subject = plate((2.0, 2.0, 8, 8, 0.0, false));
    let measured = field(&subject, &fragments);
    assert!(
        measured
            .subject_signed_mm
            .iter()
            .copied()
            .all(is_unmeasured)
    );
}

#[test]
fn deep_contact_stops_at_an_open_rim() {
    // An open 10 x 10 mm sheet 2 mm above the plate, and a far fragment that widens its bounds.
    let sheet = combine(&[
        plate((5.0, 5.0, 10, 10, 2.0, false)),
        quad((19.0, 20.0, 0.0, 1.0, -3.0, false)),
    ]);
    let subject = plate((8.0, 8.0, 32, 32, 0.0, false));
    let measured = field(&subject, &sheet);
    let read = |x, y| at(&subject, &measured.subject_signed_mm, x, y);
    assert!((read(0.0, 0.0) + 2.0).abs() < 1e-4, "{}", read(0.0, 0.0));
    assert!((read(3.0, 0.0) + 2.0).abs() < 1e-4, "{}", read(3.0, 0.0));
    for x in [5.5, 6.0, 8.0] {
        assert!(is_unmeasured(read(x, 0.0)), "{x}: {}", read(x, 0.0));
        assert!(is_unmeasured(read(0.0, -x)), "-{x}: {}", read(0.0, -x));
    }
}

#[test]
fn a_gap_wider_than_the_radius_stays_unmeasured() {
    // The two sheets face each other across the gap.
    let subject = plate((2.0, 2.0, 4, 4, 0.0, true));
    let below = plate((5.0, 5.0, 10, 10, -(SEARCH_RADIUS_MM + 0.1), false));
    let measured = field(&subject, &below);
    assert!(
        measured
            .subject_signed_mm
            .iter()
            .copied()
            .all(is_unmeasured)
    );
    assert!(
        measured
            .antagonist_signed_mm
            .iter()
            .copied()
            .all(is_unmeasured)
    );
}
