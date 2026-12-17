use super::{loop_self_intersects, loops_cross, point_in_or_on_polygon, signed_polygon_area};

const SQUARE: [[f64; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

#[test]
fn counter_clockwise_loop_has_positive_area() {
    assert_eq!(signed_polygon_area(&SQUARE), 1.0);
}

#[test]
fn point_on_an_edge_counts_as_inside() {
    assert!(point_in_or_on_polygon([0.5, 0.0], &SQUARE));
}

#[test]
fn adjacent_edges_are_not_a_self_intersection() {
    assert!(!loop_self_intersects(&SQUARE));
}

#[test]
fn a_shared_vertex_counts_as_a_crossing() {
    let right = [[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]];
    assert!(loops_cross(&SQUARE, &right));
}

#[test]
fn separated_loops_do_not_cross() {
    let right = [[3.0, 0.0], [4.0, 0.0], [4.0, 1.0], [3.0, 1.0]];
    assert!(!loops_cross(&SQUARE, &right));
}

#[test]
fn pair_budget_exhaustion_reports_a_crossing() {
    const VERTEX_COUNT: usize = 3_200;
    let dense: Vec<[f64; 2]> = (0..VERTEX_COUNT)
        .map(|index| {
            let turn = std::f64::consts::TAU * index as f64 / VERTEX_COUNT as f64;
            [turn.cos(), turn.sin()]
        })
        .collect();

    assert!(loop_self_intersects(&dense));
}

#[test]
fn non_adjacent_edges_crossing_without_a_shared_vertex_are_detected() {
    let right = [[0.5, 0.5], [1.5, 0.5], [1.5, 1.5], [0.5, 1.5]];
    assert!(loops_cross(&SQUARE, &right));
}

#[test]
fn self_crossing_bowtie_loop_is_detected() {
    let bowtie = [[0.0, 0.0], [1.0, 1.0], [1.0, 0.0], [0.0, 1.0]];
    assert!(loop_self_intersects(&bowtie));
}

#[test]
fn clockwise_loop_has_negative_area() {
    let clockwise: Vec<[f64; 2]> = SQUARE.iter().rev().copied().collect();
    assert_eq!(signed_polygon_area(&clockwise), -1.0);
}

#[test]
fn outside_point_is_not_inside() {
    assert!(!point_in_or_on_polygon([1.5, 0.5], &SQUARE));
}
