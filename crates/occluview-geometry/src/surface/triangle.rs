//! Triangle input helpers for index construction: welded position bits, validated
//! corner reads and longest-edge measurement.

use glam::DVec3;

/// Canonicalize signed zero so repeated STL coordinates weld; all other bits stay exact.
pub(super) fn canonical_bits(value: f64) -> u64 {
    if value == 0.0 {
        0
    } else {
        value.to_bits()
    }
}

/// Read one triangle's three vertices, rejecting a slice that is not exactly three
/// indices, an index or position outside its slice, or non-finite input.
pub(super) fn read_triangle(
    positions: &[f32],
    vertex_count: usize,
    ids: &[u32],
) -> Option<[DVec3; 3]> {
    if ids.len() != 3 {
        return None;
    }
    let mut corners = [DVec3::ZERO; 3];
    for (slot, &raw) in ids.iter().enumerate() {
        let vertex = usize::try_from(raw).ok()?;
        if vertex >= vertex_count {
            return None;
        }
        let xyz = positions.get(vertex * 3..vertex * 3 + 3)?;
        let point = DVec3::new(f64::from(xyz[0]), f64::from(xyz[1]), f64::from(xyz[2]));
        if !point.is_finite() {
            return None;
        }
        corners[slot] = point;
    }
    Some(corners)
}

/// Longest of the three triangle edge lengths.
pub(super) fn longest_edge(corners: &[DVec3; 3]) -> f64 {
    let a = (corners[1] - corners[0]).length();
    let b = (corners[2] - corners[1]).length();
    let c = (corners[0] - corners[2]).length();
    a.max(b).max(c)
}

#[cfg(test)]
mod tests {
    use super::read_triangle;

    #[test]
    fn corner_lists_that_are_not_three_indices_are_rejected() {
        let positions = [0.0; 9];
        assert!(read_triangle(&positions, 3, &[0, 1]).is_none());
        assert!(read_triangle(&positions, 3, &[0, 1, 2, 0]).is_none());
        assert!(read_triangle(&positions, 3, &[0, 1, 2]).is_some());
    }
}
