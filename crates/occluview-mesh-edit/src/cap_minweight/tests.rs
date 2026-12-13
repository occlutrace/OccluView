use super::*;

#[test]
fn rim_simplicity_is_scale_independent() {
    let crossed = [
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(-1.0, 1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
    ];
    let square = [crossed[0], crossed[3], crossed[1], crossed[2]];
    for scale in [1.0e-20_f32, 1.0e-10, 1.0e-4, 1.0, 1.0e20] {
        assert!(rim_is_simple_3d(&square.map(|point| point * scale)));
        assert!(
            !rim_is_simple_3d(&crossed.map(|point| point * scale)),
            "a crossing remains damage at scale {scale}"
        );
    }
}

#[test]
fn minimum_weight_cap_refuses_a_zero_area_rim() {
    let points = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0, Vec3::X * 3.0];
    assert!(min_weight_triangulation_hierarchical(&points, &[], &TakenTriangles::new()).is_none());
}

fn contains_triangle(triangles: &[[usize; 3]], wanted: [usize; 3]) -> bool {
    triangles.iter().any(|triangle| {
        let mut triple = *triangle;
        triple.sort_unstable();
        triple == wanted
    })
}

/// A long hole in the plane `z = 0`, in the order the scan around it has
/// its rim, with a corner of the scan standing up into it at vertex 1.
const SPIKED_RIM: [Vec3; 5] = [
    Vec3::new(0.0, 0.0, 0.0),
    Vec3::new(1.0, 0.2, 1.0),
    Vec3::new(2.0, 0.0, 0.0),
    Vec3::new(2.0, 10.0, 0.0),
    Vec3::new(0.0, 10.0, 0.0),
];

/// The scan around [`SPIKED_RIM`]: the two faces of the spike, which meet
/// behind its tip, and the sheet beyond the other edges.
fn spiked_rim_support() -> Vec<RimSupport> {
    let rim = SPIKED_RIM;
    let behind = Vec3::new(1.0, -1.0, 0.0);
    vec![
        RimSupport::across(rim[0], rim[1], behind),
        RimSupport::across(rim[1], rim[2], behind),
        RimSupport::across(rim[2], rim[3], Vec3::new(3.0, 5.0, 0.0)),
        RimSupport::across(rim[3], rim[4], Vec3::new(1.0, 11.0, 0.0)),
        RimSupport::across(rim[4], rim[0], Vec3::new(-1.0, 5.0, 0.0)),
    ]
}

/// The smallest cover of a rim with a spike lays a triangle back over the
/// spike; the cover has to go round the tip instead.
#[test]
fn the_cover_does_not_lie_back_over_a_spike_of_the_scan() {
    let area = |triangles: &[[usize; 3]]| -> f32 {
        triangles
            .iter()
            .map(|&[a, b, c]| {
                (SPIKED_RIM[b] - SPIKED_RIM[a])
                    .cross(SPIKED_RIM[c] - SPIKED_RIM[a])
                    .length()
                    * 0.5
            })
            .sum()
    };
    let cover = min_weight_triangulation_hierarchical(
        &SPIKED_RIM,
        &spiked_rim_support(),
        &TakenTriangles::new(),
    )
    .expect("a cover exists");
    assert_eq!(cover.len(), SPIKED_RIM.len() - 2);
    assert!(
        !contains_triangle(&cover, [0, 1, 2]),
        "the cover lies on the spike: {cover:?}"
    );
    let over_the_spike = [[0, 2, 1], [0, 3, 2], [0, 4, 3]];
    assert!(
        area(&over_the_spike) < area(&cover),
        "the fixture is one where lying on the spike is the smaller cover"
    );
}

/// Three rim vertices in a row that the scan already joins: the cover
/// leaves that triangle alone whatever it weighs.
#[test]
fn the_cover_goes_round_a_triangle_the_surface_already_has() {
    let free =
        min_weight_triangulation_hierarchical(&SPIKED_RIM, &[], &TakenTriangles::new()).expect("cover");
    let mut wanted = free[0];
    wanted.sort_unstable();

    let taken = TakenTriangles::from([wanted]);
    let round = min_weight_triangulation_hierarchical(&SPIKED_RIM, &[], &taken).expect("a cover exists");
    assert_eq!(round.len(), SPIKED_RIM.len() - 2);
    assert!(
        !contains_triangle(&round, wanted),
        "the cover reuses a taken triangle: {round:?}"
    );

    // A rim that is nothing but a taken triangle has no cover at all.
    let taken = TakenTriangles::from([[0, 1, 2]]);
    assert!(min_weight_triangulation_hierarchical(&SPIKED_RIM[..3], &[], &taken).is_none());
}
