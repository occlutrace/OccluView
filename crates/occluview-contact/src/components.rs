//! Connected components over 3D points: penetration patches and contact clusters,
//! ignoring mesh topology.

use std::collections::HashMap;

use glam::DVec3;

/// Component labels `(label per point, component count)`. A non-finite point, or a
/// non-finite or non-positive radius, makes every point its own component.
/// Empty input gives none. Labels start at zero in first-point order. Distance is
/// 3D Euclidean within `radius_mm`, ignoring mesh topology.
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

fn within_radius(delta: DVec3, radius: f64) -> bool {
    if delta.abs().max_element() > radius {
        return false;
    }
    let squared = delta.length_squared();
    // The length keeps a pair at exactly the radius in; dividing first rounds it past. Where
    // the square under- or overflows, only the ratio still compares.
    if squared.is_normal() {
        squared.sqrt() <= radius
    } else {
        (delta / radius).length_squared() <= 1.0
    }
}

struct ComponentLinks<'a> {
    points: &'a [DVec3],
    cells: &'a [Vec<usize>],
    radius: f64,
    parent: &'a mut [usize],
}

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

fn cells_touch(points: &[DVec3], left: &[usize], right: &[usize], radius: f64) -> bool {
    left.iter().any(|first| {
        right
            .iter()
            .any(|second| within_radius(points[*first] - points[*second], radius))
    })
}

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
mod tests;
