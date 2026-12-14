use glam::DVec3;

use super::disjoint_set::DisjointSet;
use super::{invalid_input, RobustCsgError};

/// Absolute tolerance on the total pairing cost; two pairings this close are ambiguous.
const FAN_PAIRING_TIE_TOLERANCE: f64 = 1.0e-10;
/// Caps the permutation search at 8! pairings per fan edge.
const MAX_EDGE_FAN_PAIRS: usize = 8;

/// One triangle's use of a directed edge.
#[derive(Clone, Copy)]
pub(super) struct EdgeUse {
    /// Triangle index in the recovered mesh.
    pub(super) triangle: usize,
    /// Start vertex of the directed edge.
    pub(super) from: u64,
    /// End vertex of the directed edge.
    pub(super) to: u64,
    /// Vertex of this triangle opposite the edge.
    pub(super) opposite: u64,
}

/// Joins two triangles that share an edge in opposite directions.
pub(super) fn pair_edge(
    components: &mut DisjointSet,
    left: EdgeUse,
    right: EdgeUse,
) -> Result<(), RobustCsgError> {
    if left.from != right.to || left.to != right.from {
        return Err(invalid_input(
            "shell winding is inconsistent across an edge",
        ));
    }
    components.union(left.triangle, right.triangle);
    Ok(())
}

/// Unions the triangle pairs chosen for a fan edge.
fn union_pairs(components: &mut DisjointSet, pairs: &[(EdgeUse, EdgeUse)]) {
    for (left, right) in pairs {
        components.union(left.triangle, right.triangle);
    }
}

/// Pairs a non-manifold edge fan, preferring uses that already share a recovered
/// component and otherwise minimizing radial cost; a tie in cost is an error.
/// Unions each chosen pair.
pub(super) fn pair_edge_fan(
    edge: (u64, u64),
    uses: &[EdgeUse],
    positions: &[[f64; 3]],
    components: &mut DisjointSet,
) -> Result<(), RobustCsgError> {
    let (forward, reverse): (Vec<_>, Vec<_>) = uses
        .iter()
        .copied()
        .partition(|edge_use| edge_use.from == edge.0 && edge_use.to == edge.1);
    if forward.len() != reverse.len()
        || forward.is_empty()
        || forward.len() > MAX_EDGE_FAN_PAIRS
        || reverse
            .iter()
            .any(|edge_use| edge_use.from != edge.1 || edge_use.to != edge.0)
    {
        return Err(invalid_input("non-manifold edge fan is too ambiguous"));
    }
    if let Some(pairs) = pair_fan_by_existing_components(&forward, &reverse, components) {
        union_pairs(components, &pairs);
        return Ok(());
    }
    let edge_start = indexed_position(positions, edge.0)?;
    let edge_end = indexed_position(positions, edge.1)?;
    let direction = edge_end - edge_start;
    if direction.length_squared() <= f64::EPSILON {
        return Err(invalid_input("edge fan has a zero-length edge"));
    }
    let forward_radials = forward
        .iter()
        .map(|edge_use| edge_radial(*edge_use, edge_start, direction, positions))
        .collect::<Result<Vec<_>, _>>()?;
    let reverse_radials = reverse
        .iter()
        .map(|edge_use| edge_radial(*edge_use, edge_start, direction, positions))
        .collect::<Result<Vec<_>, _>>()?;
    let costs = forward_radials
        .iter()
        .map(|left| {
            reverse_radials
                .iter()
                .map(|right| 1.0 - left.dot(*right))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut search = FanPairSearch::new(&costs);
    search.visit(0, 0.0);
    if search.ambiguous || search.best_selection.is_empty() {
        return Err(invalid_input("non-manifold edge fan pairing is ambiguous"));
    }
    let pairs = search
        .best_selection
        .iter()
        .enumerate()
        .map(|(index, &reverse_index)| (forward[index], reverse[reverse_index]))
        .collect::<Vec<_>>();
    union_pairs(components, &pairs);
    Ok(())
}

/// Pairs forward and reverse uses that already share a recovered component.
/// Returns `None` when a forward use has no unused reverse use in its component
/// or more than one.
fn pair_fan_by_existing_components(
    forward: &[EdgeUse],
    reverse: &[EdgeUse],
    components: &mut DisjointSet,
) -> Option<Vec<(EdgeUse, EdgeUse)>> {
    let reverse_roots = reverse
        .iter()
        .map(|edge_use| components.root(edge_use.triangle))
        .collect::<Vec<_>>();
    let mut used = vec![false; reverse.len()];
    let mut pairs = Vec::with_capacity(forward.len());
    for &forward_use in forward {
        let root = components.root(forward_use.triangle);
        let mut matches = reverse_roots
            .iter()
            .enumerate()
            .filter(|(index, reverse_root)| !used[*index] && **reverse_root == root);
        let (reverse_index, _) = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        used[reverse_index] = true;
        pairs.push((forward_use, reverse[reverse_index]));
    }
    used.iter().all(|is_used| *is_used).then_some(pairs)
}

fn edge_radial(
    edge_use: EdgeUse,
    edge_start: DVec3,
    edge_direction: DVec3,
    positions: &[[f64; 3]],
) -> Result<DVec3, RobustCsgError> {
    let opposite = indexed_position(positions, edge_use.opposite)?;
    let unit_edge = edge_direction.normalize();
    let radial = opposite - (edge_start + edge_direction * 0.5);
    let radial = radial - unit_edge * radial.dot(unit_edge);
    if radial.length_squared() <= f64::EPSILON {
        return Err(invalid_input("edge fan has a degenerate adjacent face"));
    }
    Ok(radial.normalize())
}

fn indexed_position(positions: &[[f64; 3]], index: u64) -> Result<DVec3, RobustCsgError> {
    positions
        .get(
            usize::try_from(index)
                .map_err(|_| invalid_input("vertex index exceeds platform address space"))?,
        )
        .copied()
        .map(DVec3::from_array)
        .ok_or_else(|| invalid_input("vertex index is out of range"))
}

/// Exhaustive permutation search for the minimum-cost fan pairing; a second
/// pairing within `FAN_PAIRING_TIE_TOLERANCE` of the best sets `ambiguous`.
struct FanPairSearch<'a> {
    costs: &'a [Vec<f64>],
    used: Vec<bool>,
    selection: Vec<usize>,
    best_selection: Vec<usize>,
    best_cost: f64,
    ambiguous: bool,
}

impl<'a> FanPairSearch<'a> {
    fn new(costs: &'a [Vec<f64>]) -> Self {
        Self {
            costs,
            used: vec![false; costs.len()],
            selection: Vec::with_capacity(costs.len()),
            best_selection: Vec::new(),
            best_cost: f64::INFINITY,
            ambiguous: false,
        }
    }

    fn visit(&mut self, position: usize, cost: f64) {
        if cost > self.best_cost + FAN_PAIRING_TIE_TOLERANCE {
            return;
        }
        if position == self.costs.len() {
            if cost < self.best_cost - FAN_PAIRING_TIE_TOLERANCE {
                self.best_cost = cost;
                self.best_selection.clone_from(&self.selection);
                self.ambiguous = false;
            } else if (cost - self.best_cost).abs() <= FAN_PAIRING_TIE_TOLERANCE {
                self.ambiguous = true;
            }
            return;
        }
        for reverse in 0..self.costs.len() {
            if self.used[reverse] {
                continue;
            }
            self.used[reverse] = true;
            self.selection.push(reverse);
            self.visit(position + 1, cost + self.costs[position][reverse]);
            self.selection.pop();
            self.used[reverse] = false;
        }
    }
}
