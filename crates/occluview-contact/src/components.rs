//! Connected components over 3D points: patches, marks, and contacts.
//!
//! Points join when a chain of hops, each at most the radius, links them. The
//! grouping is distance-based, not mesh-topological: a coarse scan still forms
//! one patch, while two cusps that touch at a single vertex stay separate marks.
//!
//! Points are bucketed by spatial bounds and neighbouring buckets are joined only
//! after an exact distance test. Coordinates stay f64 in source space, so no
//! integer grid can saturate and fuse distant marks.

use std::collections::HashMap;

use glam::DVec3;

pub(crate) use crate::flatten::flatten_penetration_patches;

/// Connected components of `points` under `radius_mm`, one label per point.
///
/// Labels follow point order with the lowest cell index as root, so equal input
/// gives equal labels and count. A non-finite or non-positive radius, or any
/// non-finite point, makes every point its own component.
pub(crate) fn connected_components(points: &[DVec3], radius_mm: f64) -> (Vec<usize>, usize) {
    let count = points.len();
    if count == 0 {
        return (Vec::new(), 0);
    }
    if !radius_mm.is_finite() || radius_mm <= 0.0 || points.iter().any(|point| !point.is_finite()) {
        return ((0..count).collect(), count);
    }
    let mut indices: Vec<usize> = (0..count).collect();
    let mut cells = Vec::new();
    let mut cell_of_point = vec![0; count];
    let tree = ComponentTree::build(
        points,
        &mut indices,
        radius_mm,
        &mut cells,
        &mut cell_of_point,
    );
    let mut parent: Vec<usize> = (0..cells.len()).collect();
    // Self-join over the tree: each unordered pair of leaf cells is tested once.
    tree.join_neighbors(
        &tree,
        &mut ComponentLinks {
            points,
            cells: &cells,
            radius: radius_mm,
            parent: &mut parent,
        },
    );

    let mut label_of_root: HashMap<usize, usize> = HashMap::new();
    let mut labels = vec![0_usize; count];
    for (point, cell) in cell_of_point.iter().enumerate() {
        let root = find(&mut parent, *cell);
        let next = label_of_root.len();
        let label = *label_of_root.entry(root).or_insert(next);
        if let Some(slot) = labels.get_mut(point) {
            *slot = label;
        }
    }
    let total = label_of_root.len();
    (labels, total)
}

/// Distance comparison that cannot overflow or underflow when squared.
fn within_radius(delta: DVec3, radius: f64) -> bool {
    delta.abs().max_element() <= radius && (delta / radius).length_squared() <= 1.0
}

/// Shared inputs and union state for one spatial join traversal.
struct ComponentLinks<'a> {
    points: &'a [DVec3],
    cells: &'a [Vec<usize>],
    radius: f64,
    parent: &'a mut [usize],
}

/// Spatial partitions with a diameter no larger than the chaining radius.
/// Bounds remain in source coordinates, so integer saturation cannot alias cells.
struct ComponentTree {
    low: DVec3,
    high: DVec3,
    cell: usize,
    children: Option<Box<(Self, Self)>>,
}

impl ComponentTree {
    fn build(
        points: &[DVec3],
        indices: &mut [usize],
        radius: f64,
        cells: &mut Vec<Vec<usize>>,
        cell_of_point: &mut [usize],
    ) -> Self {
        let mut low = points[indices[0]];
        let mut high = low;
        for &member in indices.iter().skip(1) {
            low = low.min(points[member]);
            high = high.max(points[member]);
        }
        let extent = high - low;
        if indices.len() == 1 || within_radius(extent, radius) {
            let cell = cells.len();
            for &member in indices.iter() {
                cell_of_point[member] = cell;
            }
            cells.push(indices.to_vec());
            return Self {
                low,
                high,
                cell,
                children: None,
            };
        }
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let middle = indices.len() / 2;
        indices.select_nth_unstable_by(middle, |left, right| {
            points[*left][axis]
                .total_cmp(&points[*right][axis])
                .then(left.cmp(right))
        });
        let (left, right) = indices.split_at_mut(middle);
        let children = Box::new((
            Self::build(points, left, radius, cells, cell_of_point),
            Self::build(points, right, radius, cells, cell_of_point),
        ));
        Self {
            low,
            high,
            cell: usize::MAX,
            children: Some(children),
        }
    }

    fn join_neighbors(&self, other: &Self, links: &mut ComponentLinks<'_>) {
        let gap = (self.low - other.high)
            .max(other.low - self.high)
            .max(DVec3::ZERO);
        if !within_radius(gap, links.radius) {
            return;
        }
        match (&self.children, &other.children) {
            (Some(children), _) => {
                children.0.join_neighbors(other, links);
                children.1.join_neighbors(other, links);
            }
            (None, Some(children)) => {
                self.join_neighbors(&children.0, links);
                self.join_neighbors(&children.1, links);
            }
            (None, None)
                if self.cell < other.cell
                    && find(links.parent, self.cell) != find(links.parent, other.cell) =>
            {
                if cells_touch(
                    links.points,
                    &links.cells[self.cell],
                    &links.cells[other.cell],
                    links.radius,
                ) {
                    union(links.parent, self.cell, other.cell);
                }
            }
            (None, None) => {}
        }
    }
}

/// Whether any pair across two spatial partitions falls inside the radius.
fn cells_touch(points: &[DVec3], left: &[usize], right: &[usize], radius: f64) -> bool {
    left.iter().any(|first| {
        right
            .iter()
            .any(|second| within_radius(points[*first] - points[*second], radius))
    })
}

/// The root of `node`, halving the path on the way up.
fn find(parent: &mut [usize], mut node: usize) -> usize {
    while parent.get(node).copied().unwrap_or(node) != node {
        let Some(grandparent) = parent
            .get(node)
            .and_then(|parent_of| parent.get(*parent_of))
            .copied()
        else {
            return node;
        };
        let Some(slot) = parent.get_mut(node) else {
            return node;
        };
        *slot = grandparent;
        node = grandparent;
    }
    node
}

/// Join two cells' components, keeping the lower root.
fn union(parent: &mut [usize], a: usize, b: usize) {
    let root_a = find(parent, a);
    let root_b = find(parent, b);
    if root_a != root_b {
        let (low, high) = if root_a < root_b {
            (root_a, root_b)
        } else {
            (root_b, root_a)
        };
        if let Some(slot) = parent.get_mut(high) {
            *slot = low;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spatial_partition_labels_match_the_distance_graph() {
        // Deterministic scatter from fixed primes, so the points avoid a lattice.
        let points: Vec<_> = (0..96u32)
            .map(|n| {
                DVec3::new(
                    f64::from(n * 37 % 101) / 20.0,
                    f64::from(n * 17 % 97) / 20.0,
                    f64::from(n * 23 % 89) / 20.0,
                )
            })
            .collect();
        for radius in [0.2, 0.75, 3.0] {
            let mut labels = vec![usize::MAX; points.len()];
            let mut count = 0;
            for seed in 0..points.len() {
                if labels[seed] != usize::MAX {
                    continue;
                }
                let mut pending = vec![seed];
                labels[seed] = count;
                while let Some(point) = pending.pop() {
                    for other in 0..points.len() {
                        if labels[other] == usize::MAX
                            && points[point].distance(points[other]) <= radius
                        {
                            labels[other] = count;
                            pending.push(other);
                        }
                    }
                }
                count += 1;
            }
            assert_eq!(connected_components(&points, radius), (labels, count));
        }
        for scale in [1.0e-200, 1.0e200] {
            let points = [DVec3::ZERO, DVec3::X * scale, DVec3::X * (scale * 10.0)];
            assert_eq!(
                connected_components(&points, scale * 2.0),
                (vec![0, 0, 1], 2)
            );
        }
        assert_eq!(connected_components(&[], 1.0), (vec![], 0));
        assert_eq!(connected_components(&[DVec3::ZERO], 1.0), (vec![0], 1));
    }

    #[test]
    fn component_labels_are_translation_invariant_at_large_coordinates() {
        let points = [
            DVec3::ZERO,
            DVec3::new(0.5, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(10.5, 0.0, 0.0),
        ];
        let expected = connected_components(&points, 0.75);
        assert_eq!(expected, (vec![0, 0, 1, 1], 2));
        for offset in [
            DVec3::splat(1.0e10),
            DVec3::splat(-1.0e10),
            DVec3::splat(1.0e14),
        ] {
            let translated = points.map(|point| point + offset);
            assert_eq!(
                connected_components(&translated, 0.75),
                expected,
                "{offset}"
            );
        }
    }

    #[test]
    fn extreme_coordinate_patches_are_never_merged_by_grid_saturation() {
        let points = [
            DVec3::splat(f64::from(f32::MAX)),
            DVec3::splat(f64::from(f32::MAX) / 2.0),
            DVec3::splat(-f64::from(f32::MAX)),
        ];
        assert_eq!(connected_components(&points, 3.0), (vec![0, 1, 2], 3));
    }
}
