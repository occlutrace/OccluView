//! Module root for the local topology operators: the shared manifold
//! predicates, the footprint edge selector, and the operation and journal
//! budgets used by split, collapse and flip. Every edit is validated on a
//! virtual result before commit, only the affected adjacency rows change, and
//! split and collapse share one target spacing.

use super::*;
use crate::RemeshPolicy;

mod collapse;
mod flip;
mod local_surface;
mod spacing;
pub(in crate::sculpt_session) use spacing::input_spacing_mm;
pub(super) use local_surface::LocalSurface;
/// Tolerance for the flip gates: a valence count or a triangle-quality ratio
/// must move by more than this to count as a change.
const FLIP_GATE_EPSILON: f64 = 1e-6;

/// Directed boundary edges of a small face set, sorted. Opposite interior
/// edges cancel; the remaining edges still meet untouched faces. `None` when
/// an edge is shared by more than two faces or twice in one direction.
fn directed_raw_boundary(raw: &[[u32; 3]]) -> Option<Vec<(u32, u32)>> {
    let mut edges: Vec<((u32, u32), (u32, u32))> = Vec::with_capacity(raw.len() * 3);
    for &[a, b, c] in raw {
        for (x, y) in [(a, b), (b, c), (c, a)] {
            edges.push(((x.min(y), x.max(y)), (x, y)));
        }
    }
    edges.sort_unstable();
    let mut boundary = Vec::with_capacity(edges.len());
    let mut run = 0;
    while run < edges.len() {
        let key = edges[run].0;
        let mut end = run + 1;
        while end < edges.len() && edges[end].0 == key {
            end += 1;
        }
        match end - run {
            1 => boundary.push(edges[run].1),
            2 => {
                let ((a, b), (c, d)) = (edges[run].1, edges[run + 1].1);
                if a != d || b != c {
                    return None;
                }
            }
            _ => return None,
        }
        run = end;
    }
    boundary.sort_unstable();
    Some(boundary)
}

/// A local remesh must keep the directed boundary exactly.
fn replacement_preserves_raw_boundary(before: &[[u32; 3]], after: &[[u32; 3]]) -> bool {
    matches!(
        (directed_raw_boundary(before), directed_raw_boundary(after)),
        (Some(old), Some(new)) if old == new
    )
}

/// Link edges a vertex star holds without leaving the stack.
const LINK_EDGES_INLINE_CAPACITY: usize = 32;

/// Path-halving union-find root.
fn union_root(parent: &mut [usize], mut node: usize) -> usize {
    while parent[node] != node {
        parent[node] = parent[parent[node]];
        node = parent[node];
    }
    node
}

/// True when the link edges form one connected 1-manifold fan: no duplicate
/// edge, vertex degree at most 2, and 0 or 2 endpoints. Uses stack arrays up
/// to `LINK_INLINE` edges.
fn link_edges_are_one_fan(edges: &[(u32, u32)]) -> bool {
    let count = edges.len();
    if count == 0 {
        return true;
    }
    let mut inline_edges = [(0u32, 0u32); LINK_EDGES_INLINE_CAPACITY];
    let mut inline_ends = [0u32; LINK_EDGES_INLINE_CAPACITY * 2];
    let mut inline_parent = [0usize; LINK_EDGES_INLINE_CAPACITY * 2];
    let mut heap_edges: Vec<(u32, u32)>;
    let mut heap_ends: Vec<u32>;
    let mut heap_parent: Vec<usize>;
    let (canonical, ends, parent): (&mut [(u32, u32)], &mut [u32], &mut [usize]) =
        if count <= LINK_EDGES_INLINE_CAPACITY {
            (
                &mut inline_edges[..count],
                &mut inline_ends[..count * 2],
                &mut inline_parent[..count * 2],
            )
        } else {
            heap_edges = vec![(0, 0); count];
            heap_ends = vec![0; count * 2];
            heap_parent = vec![0; count * 2];
            (&mut heap_edges, &mut heap_ends, &mut heap_parent)
        };
    for (slot, &(a, b)) in canonical.iter_mut().zip(edges) {
        *slot = if a < b { (a, b) } else { (b, a) };
    }
    canonical.sort_unstable();
    if canonical.windows(2).any(|pair| pair[0] == pair[1]) {
        return false;
    }
    for (index, &(a, b)) in canonical.iter().enumerate() {
        ends[index * 2] = a;
        ends[index * 2 + 1] = b;
    }
    ends.sort_unstable();
    // Degree is the run length of a vertex in the sorted endpoint list.
    let mut vertices = 0;
    let mut endpoints = 0;
    let mut run = 0;
    while run < ends.len() {
        let mut end = run + 1;
        while end < ends.len() && ends[end] == ends[run] {
            end += 1;
        }
        match end - run {
            1 => endpoints += 1,
            2 => {}
            _ => return false,
        }
        ends[vertices] = ends[run];
        vertices += 1;
        run = end;
    }
    if endpoints != 0 && endpoints != 2 {
        return false;
    }
    // One component: union the ends of every edge over the distinct vertices.
    let unique = &ends[..vertices];
    let parent = &mut parent[..vertices];
    for (index, slot) in parent.iter_mut().enumerate() {
        *slot = index;
    }
    for &(a, b) in canonical.iter() {
        let (Ok(x), Ok(y)) = (unique.binary_search(&a), unique.binary_search(&b)) else {
            return false;
        };
        let (x, y) = (union_root(parent, x), union_root(parent, y));
        if x != y {
            parent[x] = y;
        }
    }
    let first = union_root(parent, 0);
    (1..vertices).all(|node| union_root(parent, node) == first)
}

impl SculptSession {
    /// Largest distance, in millimetres, a live remesh edit may put between
    /// the surface before and after it. A quarter of the target edge length,
    /// kept between ten microns and a tenth of a millimetre.
    pub(in crate::sculpt_session::kernel) fn tolerance_for_target_mm(target: f64) -> f64 {
        (0.25 * target).clamp(0.010, 0.100)
    }

    /// The surface direction at an interior edge, the sum of its two face normals.
    /// `None` when either face is missing, degenerate or opposed.
    pub(super) fn edge_sheet_normal(&self, face0: u32, face1: u32) -> Option<DVec3> {
        let sum = self.triangle_normal(face0)? + self.triangle_normal(face1)?;
        (sum.length() > 1e-12).then(|| sum.normalize_or_zero())
    }

    /// An open fan has fewer incident faces than neighbors.
    pub(super) fn group_is_boundary(&self, group: u32) -> bool {
        self.topology.incident_triangles(group).len() < self.topology.neighbors(group).len()
    }

    /// Groups that still hold faces: every slot minted so far, less the ones
    /// a merge retired.
    pub(super) fn live_group_count(&self) -> u32 {
        (self.topology.group_count() as u32).saturating_sub(self.retired_groups)
    }

    /// Whether a group still holds faces after this session's edits. Out-of-range
    /// groups read as retired. Smooth must not use a retired group as a Dirichlet
    /// anchor.
    pub(super) fn group_is_live(&self, group: u32) -> bool {
        !self
            .group_retired
            .get(group as usize)
            .copied()
            .unwrap_or(true)
    }

    /// The exact vertex-link law: the live incident faces of `v` must form a
    /// single cycle (interior) or a single path (boundary). `slots` is the
    /// candidate face set, `dying` faces are removed, and `substitute` maps a
    /// group to its post-operation identity. This is the predicate Apply
    /// enforces, evaluated on a virtual result before any commit.
    fn link_is_manifold_after(
        &self,
        v: u32,
        slots: &[u32],
        dying: &[u32],
        substitute: &[(u32, u32)],
    ) -> bool {
        let mut edges: Vec<(u32, u32)> = Vec::new();
        for &slot in slots {
            if dying.contains(&slot) {
                continue;
            }
            let Some(corners) = self.topology.triangle(slot) else {
                continue;
            };
            let mapped: [u32; 3] = std::array::from_fn(|i| {
                let mut group = corners[i];
                for &(from, to) in substitute {
                    if group == from {
                        group = to;
                    }
                }
                group
            });
            if !mapped.contains(&v) {
                continue;
            }
            let others: Vec<u32> = mapped.iter().copied().filter(|&g| g != v).collect();
            if others.len() != 2 || others[0] == others[1] {
                return false;
            }
            edges.push((others[0], others[1]));
        }
        // An unreferenced vertex has an empty star, which is not a pinch, so
        // an empty link is acceptable here.
        if edges.is_empty() {
            return true;
        }
        if !link_edges_are_one_fan(&edges) {
            return false;
        }
        true
    }

    /// Virtual result of collapsing `removed` into `survivor`: every affected
    /// vertex's link must stay one cycle/path. Rejects shared link edges, a
    /// tunnel, a boundary pinch and a disconnected fan that the vertex-only
    /// common-neighbour test misses.
    fn collapse_result_is_manifold(&self, a: u32, b: u32) -> bool {
        let mut incident = self.topology.edge_triangles(a, b).to_vec();
        incident.extend_from_slice(&self.topology.edge_triangles(b, a));
        incident.sort_unstable();
        incident.dedup();
        if incident.len() != 2 {
            return false;
        }
        let (survivor, removed) = if a < b { (a, b) } else { (b, a) };
        let mut vertices: Vec<u32> = vec![survivor];
        for &group in &[a, b] {
            for &neighbor in self.topology.neighbors(group) {
                if neighbor != removed {
                    vertices.push(neighbor);
                }
            }
        }
        vertices.sort_unstable();
        vertices.dedup();
        let substitute = [(removed, survivor)];
        for &v in &vertices {
            // A vertex's link is defined by all its live faces: its own
            // incident set, extended with the removed star only for the survivor.
            let mut slots: Vec<u32> = self.topology.incident_triangles(v).to_vec();
            if v == survivor {
                slots.extend_from_slice(self.topology.incident_triangles(removed));
            }
            slots.sort_unstable();
            slots.dedup();
            if !self.link_is_manifold_after(v, &slots, &incident, &substitute) {
                return false;
            }
        }
        true
    }

    /// The shortest footprint edges, up to `cap`, lowest length first with ties
    /// by group id.
    fn footprint_edges(&mut self, region: &[SurfacePoint], cap: usize) -> Vec<(u32, u32)> {
        let inside_stamp = self.mark_region_groups(region);
        let mut edges: Vec<(f64, (u32, u32))> = Vec::new();
        for point in region {
            let group = point.group;
            let here = self.group_v(group);
            for &neighbor in self.topology.neighbors(group) {
                // Each edge once: from its lower end inside the footprint, or
                // from its only end inside it.
                if neighbor < group && self.group_stamp[neighbor as usize] == inside_stamp {
                    continue;
                }
                let edge = if group < neighbor {
                    (group, neighbor)
                } else {
                    (neighbor, group)
                };
                edges.push(((self.group_v(neighbor) - here).length(), edge));
            }
        }
        // Shortest first; `total_cmp` keeps a NaN from making the order
        // depend on the sort implementation.
        let order = |left: &(f64, (u32, u32)), right: &(f64, (u32, u32))| {
            left.0
                .total_cmp(&right.0)
                .then_with(|| left.1.cmp(&right.1))
        };
        if edges.len() > cap {
            edges.select_nth_unstable_by(cap, order);
            edges.truncate(cap);
        }
        edges.sort_unstable_by(order);
        edges.into_iter().map(|(_, edge)| edge).collect()
    }

    /// Stamp every footprint group and return the stamp, so an edge walk can
    /// visit each edge once without a set.
    pub(super) fn mark_region_groups(&mut self, region: &[SurfacePoint]) -> u32 {
        let inside_stamp = self.next_stamp();
        for point in region {
            self.group_stamp[point.group as usize] = inside_stamp;
        }
        inside_stamp
    }

    /// Whether the current stage may still edit: the operation ceiling and both
    /// journal byte budgets allow it.
    pub(super) fn topology_operation_open(
        &self,
        policy: &RemeshPolicy,
        journal: &TopoJournal,
    ) -> bool {
        let bytes = journal.encoded_size_words() as u64 * 4;
        self.dab_topo_ops < self.op_budget(policy)
            && bytes < policy.max_journal_bytes_per_stroke as u64
            && bytes.saturating_sub(self.stroke_topo_bytes)
                < policy.max_journal_bytes_per_dab as u64
    }

    /// The current stage's absolute operation ceiling; zero means the policy's
    /// whole per-dab budget.
    pub(super) fn op_budget(&self, policy: &RemeshPolicy) -> usize {
        if self.op_stage_limit == 0 {
            policy.max_operations_per_dab
        } else {
            self.op_stage_base
                .saturating_add(self.op_stage_limit)
                .min(policy.max_operations_per_dab)
        }
    }

    /// Give each stage a share of the per-dab budget, counted from the work
    /// already spent. Splitting, flipping and collapsing share one counter, and
    /// the per-stage floor leaves each operation a chance to run.
    pub(super) fn begin_op_stage(&mut self, share: usize) {
        self.op_stage_base = self.dab_topo_ops;
        self.op_stage_limit = share.max(1);
    }

    /// Restore the whole-dab operation budget.
    pub(super) fn end_op_stage(&mut self) {
        self.op_stage_base = 0;
        self.op_stage_limit = 0;
    }
}
