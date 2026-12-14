//! Two-dimensional predicates for cut rims projected onto the separator plane, in millimeters.

/// Point in the projected separator plane, in millimeters.
pub(super) type Point2 = [f64; 2];

/// Shoelace area in square millimeters of the projected rim; positive for a counter-clockwise rim.
pub(super) fn signed_polygon_area(points: &[Point2]) -> f64 {
    points
        .iter()
        .enumerate()
        .map(|(index, &point)| {
            let next = points[(index + 1) % points.len()];
            point[0] * next[1] - next[0] * point[1]
        })
        .sum::<f64>()
        * 0.5
}

/// Whether `point` lies inside the closed polygon `polygon` or on one of its edges,
/// by ray casting.
pub(super) fn point_in_or_on_polygon(point: Point2, polygon: &[Point2]) -> bool {
    let mut inside = false;
    for index in 0..polygon.len() {
        let a = polygon[index];
        let b = polygon[(index + 1) % polygon.len()];
        if point_on_segment(point, a, b) {
            return true;
        }
        if (a[1] > point[1]) != (b[1] > point[1]) {
            let crossing = (b[0] - a[0]) * (point[1] - a[1]) / (b[1] - a[1]) + a[0];
            if point[0] < crossing {
                inside = !inside;
            }
        }
    }
    inside
}

fn point_on_segment(point: Point2, a: Point2, b: Point2) -> bool {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [point[0] - a[0], point[1] - a[1]];
    let cross = ab[0] * ap[1] - ab[1] * ap[0];
    let scale = ab[0].abs().max(ab[1].abs()).max(1.0);
    cross.abs() <= 1.0e-10 * scale * scale
        && ap[0] * (point[0] - b[0]) + ap[1] * (point[1] - b[1]) <= 1.0e-10 * scale * scale
}

/// Whether two closed rims touch or cross; budget exhaustion counts as a crossing.
pub(super) fn loops_cross(left: &[Point2], right: &[Point2]) -> bool {
    let (left_len, right_len) = (left.len(), right.len());
    let mut pairs_left = SEGMENT_PAIR_BUDGET;
    for left_index in 0..left_len {
        let left_start = left[left_index];
        let left_end = left[(left_index + 1) % left_len];
        for right_index in 0..right_len {
            if pairs_left == 0 {
                return true;
            }
            pairs_left -= 1;
            let right_start = right[right_index];
            let right_end = right[(right_index + 1) % right_len];
            if segments_intersect(left_start, left_end, right_start, right_end) {
                return true;
            }
        }
    }
    false
}

/// Maximum segment-pair tests per crossing query; exhaustion counts as a crossing.
const SEGMENT_PAIR_BUDGET: u64 = 5_000_000;

/// Whether a closed rim crosses itself; adjacent edges are skipped and exhaustion returns true.
pub(super) fn loop_self_intersects(points: &[Point2]) -> bool {
    let len = points.len();
    let mut pairs_left = SEGMENT_PAIR_BUDGET;
    for left_index in 0..len {
        let left_start = points[left_index];
        let left_end = points[(left_index + 1) % len];
        for right_index in (left_index + 1)..len {
            if pairs_left == 0 {
                return true;
            }
            pairs_left -= 1;
            let right_start = points[right_index];
            let right_end = points[(right_index + 1) % len];
            let shares_endpoint =
                (left_index + 1) % len == right_index || (right_index + 1) % len == left_index;
            if !shares_endpoint && segments_intersect(left_start, left_end, right_start, right_end)
            {
                return true;
            }
        }
    }
    false
}

fn segments_intersect(a: Point2, b: Point2, c: Point2, d: Point2) -> bool {
    let ab = orientation(a, b, c);
    let ab_d = orientation(a, b, d);
    let cd_a = orientation(c, d, a);
    let cd_b = orientation(c, d, b);
    (ab.signum() != ab_d.signum() && cd_a.signum() != cd_b.signum())
        || (ab.abs() <= 1.0e-10 && point_on_segment(c, a, b))
        || (ab_d.abs() <= 1.0e-10 && point_on_segment(d, a, b))
        || (cd_a.abs() <= 1.0e-10 && point_on_segment(a, c, d))
        || (cd_b.abs() <= 1.0e-10 && point_on_segment(b, c, d))
}

fn orientation(a: Point2, b: Point2, c: Point2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

#[cfg(test)]
mod tests {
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
}
