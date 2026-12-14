//! Shared manifold predicates, footprint edge selection, target sizing, live-group predicates and op budgets.

use super::*;
use crate::RemeshPolicy;

mod collapse;
mod flip;
mod local_surface;
mod spacing;
pub(in crate::sculpt_session) use spacing::input_spacing_mm;
pub(super) use local_surface::LocalSurface;

/// Directed edges that bound the given corner triples, sorted; `None` when an edge is used by more than two faces or twice in the same direction.
fn directed_boundary(raw: &[[u32; 3]]) -> Option<Vec<(u32, u32)>> {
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

/// Whether the local boundary is unchanged by replacing `before` with `after`.
fn replacement_preserves_boundary(before: &[[u32; 3]], after: &[[u32; 3]]) -> bool {
    matches!(
        (directed_boundary(before), directed_boundary(after)),
        (Some(old), Some(new)) if old == new
    )
}

/// Edge count up to which link_edges_are_one_fan uses fixed-size stack buffers.
const LINK_EDGES_INLINE_CAPACITY: usize = 32;

fn union_root(parent: &mut [usize], mut node: usize) -> usize {
    while parent[node] != node {
        parent[node] = parent[parent[node]];
        node = parent[node];
    }
    node
}

/// Whether `edges` form one connected path or cycle, so a vertex link is a single fan.
pub(in crate::sculpt_session::kernel) fn link_edges_are_one_fan(edges: &[(u32, u32)]) -> bool {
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
    // Sort the endpoint ids, then compact the unique ones into the same buffer;
    // each write index stays at or behind the read index.
    ends.sort_unstable();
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
    /// Largest distance in millimeters a new remesh sample may lie from the pre-edit local surface.
    pub(in crate::sculpt_session::kernel) fn tolerance_for_target_mm(target: f64) -> f64 {
        (0.25 * target).clamp(0.010, 0.100)
    }

    /// Target edge length for a dab: the smaller of the input spacing and the policy target,
    /// or the policy target alone when no finite positive input spacing is known.
    pub(in crate::sculpt_session::kernel) fn target_edge_mm(
        &self,
        radius: f64,
        policy: &RemeshPolicy,
    ) -> Option<f64> {
        let requested = policy.target_for_radius(radius)?;
        Some(
            if self.input_spacing_mm.is_finite() && self.input_spacing_mm > 0.0 {
                self.input_spacing_mm.min(requested)
            } else {
                requested
            },
        )
    }

    /// Sum of the two face normals at an interior edge; `None` if missing, degenerate or opposed.
    pub(super) fn edge_sheet_normal(&self, face0: u32, face1: u32) -> Option<DVec3> {
        let sum = self.triangle_normal(face0)? + self.triangle_normal(face1)?;
        (sum.length() > 1e-12).then(|| sum.normalize_or_zero())
    }

    /// Whether a group lies on an open mesh boundary: fewer incident faces than neighbors.
    pub(super) fn group_is_boundary(&self, group: u32) -> bool {
        self.topology.incident_triangles(group).len() < self.topology.neighbors(group).len()
    }

    pub(super) fn live_group_count(&self) -> u32 {
        (self.topology.group_count() as u32).saturating_sub(self.retired_groups)
    }

    pub(super) fn group_is_live(&self, group: u32) -> bool {
        !self
            .group_retired
            .get(group as usize)
            .copied()
            .unwrap_or(true)
    }

    /// Whether the live incident faces of `v` form one cycle or path.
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
        if edges.is_empty() {
            return true;
        }
        if !link_edges_are_one_fan(&edges) {
            return false;
        }
        true
    }

    /// Virtual result of collapsing `removed` into `survivor`; affected links must stay one cycle or path.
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

    /// The shortest edges incident to the region, up to `cap`, ties by group id.
    /// Edges from a region group to a group outside the region are included.
    fn footprint_edges(&mut self, region: &[SurfacePoint], cap: usize) -> Vec<(u32, u32)> {
        let inside_stamp = self.mark_region_groups(region);
        let mut edges: Vec<(f64, (u32, u32))> = Vec::new();
        for point in region {
            let group = point.group;
            let here = self.group_v(group);
            for &neighbor in self.topology.neighbors(group) {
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

    fn mark_region_groups(&mut self, region: &[SurfacePoint]) -> u32 {
        let inside_stamp = self.next_stamp();
        for point in region {
            self.group_stamp[point.group as usize] = inside_stamp;
        }
        inside_stamp
    }

    /// Whether another edit fits the per-dab operation budget, the stroke byte cap
    /// and the per-dab byte growth.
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

    /// Absolute operation ceiling; zero means the whole per-dab budget.
    pub(super) fn op_budget(&self, policy: &RemeshPolicy) -> usize {
        if self.op_stage_limit == 0 {
            policy.max_operations_per_dab
        } else {
            self.op_stage_base
                .saturating_add(self.op_stage_limit)
                .min(policy.max_operations_per_dab)
        }
    }

    /// Give the stage a share of the per-dab budget; the stage cap is at least one.
    pub(super) fn begin_op_stage(&mut self, share: usize) {
        self.op_stage_base = self.dab_topo_ops;
        self.op_stage_limit = share.max(1);
    }

    pub(super) fn end_op_stage(&mut self) {
        self.op_stage_base = 0;
        self.op_stage_limit = 0;
    }
}
