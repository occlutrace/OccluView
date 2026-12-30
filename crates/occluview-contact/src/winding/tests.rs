use super::*;

/// Outward facets of the cube `[-half, half]` cut into `cells` x `cells` quads per side.
fn cube(half: f64, cells: u32) -> Vec<Facet> {
    let step = 2.0 * half / f64::from(cells);
    let mut facets = Vec::new();
    for (u, v) in [(0, 1), (1, 2), (2, 0)] {
        let normal_axis = 3 - u - v;
        for (column, row) in (0..cells * cells).map(|cell| (cell % cells, cell / cells)) {
            for side in [half, -half] {
                let corner = |du: u32, dv: u32| {
                    let mut point = DVec3::ZERO;
                    point[u] = f64::from(column + du) * step - half;
                    point[v] = f64::from(row + dv) * step - half;
                    point[normal_axis] = side;
                    point
                };
                let [low, right, far, up] =
                    [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
                // (u, v, normal) is right-handed, so low-right-far turns around +normal.
                facets.extend(if side > 0.0 {
                    [[low, right, far], [low, far, up]]
                } else {
                    [[low, far, right], [low, up, far]]
                });
            }
        }
    }
    facets
}

fn exact(facets: &[Facet], point: DVec3) -> f64 {
    let sum: f64 = facets
        .iter()
        .map(|facet| facet_solid_angle(facet, point))
        .sum();
    sum / (4.0 * std::f64::consts::PI)
}

#[test]
fn one_octant_sees_an_eighth_of_the_sphere_from_behind() {
    // The facet through the unit points of the axes fills one octant seen from the origin.
    let facet = [DVec3::X, DVec3::Y, DVec3::Z];
    let octant = 4.0 * std::f64::consts::PI / 8.0;
    assert!((facet_solid_angle(&facet, DVec3::ZERO) - octant).abs() < 1e-12);
    let turned = [DVec3::X, DVec3::Z, DVec3::Y];
    assert!((facet_solid_angle(&turned, DVec3::ZERO) + octant).abs() < 1e-12);
}

#[test]
fn a_solid_winds_once_around_the_inside_and_never_around_the_outside() {
    let facets = cube(5.0, 24);
    let winding = Winding::build(facets.clone());
    for (point, wanted) in [
        (DVec3::ZERO, 1.0),
        (DVec3::new(4.9, -4.9, 4.9), 1.0),
        (DVec3::new(5.1, 0.0, 0.0), 0.0),
        (DVec3::new(5.5, 5.5, 5.5), 0.0),
        (DVec3::new(0.0, -9.0, 3.0), 0.0),
    ] {
        assert!((exact(&facets, point) - wanted).abs() < 1e-9, "{point}");
        let read = winding.at(point);
        assert!((read - wanted).abs() < 0.03, "{point}: {read}");
    }
}

#[test]
fn an_open_sheet_winds_half_behind_a_quarter_under_its_rim_and_less_beyond() {
    // The top side of the cube alone: +Z facets at z = 5, |x| and |y| up to 5.
    let sheet: Vec<Facet> = cube(5.0, 24)
        .into_iter()
        .filter(|facet| facet.iter().all(|corner| corner.z > 4.99))
        .collect();
    assert_eq!(sheet.len(), 24 * 24 * 2);
    let winding = Winding::build(sheet);
    for (point, wanted) in [
        (DVec3::new(0.0, 0.0, 4.99), 0.5),
        (DVec3::new(0.0, 0.0, 5.01), -0.5),
        (DVec3::new(5.0, 0.0, 4.99), 0.25),
        (DVec3::new(5.5, 0.0, 4.99), 0.0),
        // Hand-computed with the closed form for a rectangle: atan(xy / (z r)) / pi.
        (DVec3::new(0.0, 0.0, 3.0), 0.330_831_6),
    ] {
        let read = winding.at(point);
        assert!((read - wanted).abs() < 0.01, "{point}: {read}");
    }
}
