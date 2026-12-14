//! Recovery of closed cut rims from the clipper's cut edges.
//!
//! `build_cut_loops_with_provenance` requires one incoming and one outgoing
//! cut segment at every cut position and fails otherwise.
//! `build_closed_cut_loops_with_provenance` walks an undirected position graph
//! and keeps every simple cycle; a component that is not a simple cycle becomes
//! a bounds-only record, while a closed component with an ambiguous source
//! edge, an ambiguous position or an unresolved lineage becomes an uncapped ring.

use std::collections::{BTreeMap, BTreeSet};

use super::lineage::{ClipProvenance, LineageKey};
use crate::topology::canonical_position_key;
use crate::{BridgeSplitError, MeshEditBuffers, MeshEditError};

/// Exact position bits of a vertex, with `-0.0` folded to `+0.0`.
type PositionKey = [u32; 3];

/// Undirected cut segment between two positions.
type CutEdge = (PositionKey, PositionKey);

/// Neighbors of every position touched by a cut segment.
type CutAdjacency = BTreeMap<PositionKey, BTreeSet<PositionKey>>;

struct CutGraph {
    representative: BTreeMap<PositionKey, usize>,
    adjacency: CutAdjacency,
    edges: BTreeSet<CutEdge>,
    lineage_representatives: BTreeMap<PositionKey, BTreeMap<LineageKey, usize>>,
    ambiguous_positions: BTreeSet<PositionKey>,
    ambiguous_edges: BTreeSet<CutEdge>,
    has_lineage: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CutPolicy {
    /// Refuse a collapsed, opposing, branching or open rim.
    Strict,
    /// Skip a collapsed segment instead of failing.
    Lenient,
}

/// Read `cut_edges` against `mesh` once for both walkers.
struct CutScan {
    representative: BTreeMap<PositionKey, usize>,
    directed: BTreeSet<CutEdge>,
    lineage_representatives: BTreeMap<PositionKey, BTreeMap<LineageKey, usize>>,
    /// Positions where a cut-edge endpoint carries an ambiguous lineage.
    ambiguous_positions: BTreeSet<PositionKey>,
    /// Cut edges whose endpoint lineage is ambiguous or conflicts with another
    /// segment at the same position.
    ambiguous_edges: BTreeSet<CutEdge>,
    has_lineage: bool,
}

#[derive(Clone, Debug)]
pub(in crate::bridge_split) struct CutLoop {
    /// Ordered rim vertex indices, or unordered vertex indices of a bounds-only component.
    pub(in crate::bridge_split) vertices: Vec<usize>,
    /// Source lineage of each rim vertex in the same order as `vertices`; `None`
    /// where no lineage was resolved.
    pub(in crate::bridge_split) lineages: Vec<Option<LineageKey>>,
    /// False for a rim with an ambiguous source edge or lineage, and for any
    /// bounds-only component.
    pub(in crate::bridge_split) cap_eligible: bool,
    /// Vertices only constrain projected bounds; they are never a rim.
    pub(in crate::bridge_split) bounds_only: bool,
}

/// Index every cut edge by canonical position key.
///
/// Fails when `cut_edges` is empty, a vertex index is out of range, a provenance
/// lineage count differs from the edge count, or a segment collapses under
/// `Strict`.
fn collect_cut_scan(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: Option<&ClipProvenance>,
    policy: CutPolicy,
) -> Result<CutScan, BridgeSplitError> {
    if cut_edges.is_empty() {
        return Err(damaged("no cut edges were generated"));
    }

    let mut representative: BTreeMap<PositionKey, usize> = BTreeMap::new();
    let mut directed = BTreeSet::new();
    let mut lineage_representatives =
        BTreeMap::<PositionKey, BTreeMap<LineageKey, usize>>::new();
    let mut ambiguous_positions = BTreeSet::new();
    let mut ambiguous_edges = BTreeSet::new();
    let mut edge_lineages = BTreeMap::<CutEdge, (LineageKey, LineageKey)>::new();
    if provenance.is_some_and(|source| source.cut_edge_lineages.len() != cut_edges.len()) {
        return Err(MeshEditError::MalformedMesh {
            reason: "cut edge lineage count does not match generated cut edges".to_string(),
        }
        .into());
    }
    for (edge_index, &[from, to]) in cut_edges.iter().enumerate() {
        let from_vertex =
            mesh.vertices
                .get(from as usize)
                .ok_or_else(|| MeshEditError::MalformedMesh {
                    reason: "cut edge start is out of range".to_string(),
                })?;
        let to_vertex =
            mesh.vertices
                .get(to as usize)
                .ok_or_else(|| MeshEditError::MalformedMesh {
                    reason: "cut edge end is out of range".to_string(),
                })?;
        let from_key = canonical_position_key(from_vertex.position);
        let to_key = canonical_position_key(to_vertex.position);
        if from_key == to_key {
            if policy == CutPolicy::Strict {
                return Err(damaged("cut edge collapsed to one geometric point"));
            }
            continue;
        }
        representative
            .entry(from_key)
            .and_modify(|index| *index = (*index).min(from as usize))
            .or_insert(from as usize);
        representative
            .entry(to_key)
            .and_modify(|index| *index = (*index).min(to as usize))
            .or_insert(to as usize);
        directed.insert((from_key, to_key));
        if let Some(source) = provenance {
            let [from_lineage, to_lineage] = source.cut_edge_lineages[edge_index];
            for (position, vertex_index, lineage) in [
                (from_key, from as usize, from_lineage),
                (to_key, to as usize, to_lineage),
            ] {
                if lineage.ambiguous {
                    ambiguous_positions.insert(position);
                }
                lineage_representatives
                    .entry(position)
                    .or_insert_with(BTreeMap::new)
                    .entry(lineage.key)
                    .and_modify(|lowest| *lowest = (*lowest).min(vertex_index))
                    .or_insert(vertex_index);
            }
            let edge = ordered_edge(from_key, to_key);
            let lineage_pair = if from_key < to_key {
                (from_lineage.key, to_lineage.key)
            } else {
                (to_lineage.key, from_lineage.key)
            };
            if from_lineage.ambiguous
                || to_lineage.ambiguous
                || edge_lineages
                    .get(&edge)
                    .is_some_and(|existing| *existing != lineage_pair)
            {
                ambiguous_edges.insert(edge);
            }
            edge_lineages.entry(edge).or_insert(lineage_pair);
        }
    }

    Ok(CutScan {
        representative,
        directed,
        lineage_representatives,
        ambiguous_positions,
        ambiguous_edges,
        has_lineage: provenance.is_some(),
    })
}

#[cfg(test)]
pub(in crate::bridge_split) fn build_cut_loops(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
) -> Result<Vec<Vec<usize>>, BridgeSplitError> {
    build_cut_loops_internal(mesh, cut_edges, None)
        .map(|loops| loops.into_iter().map(|ring| ring.vertices).collect())
}

pub(in crate::bridge_split) fn build_cut_loops_with_provenance(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: &ClipProvenance,
) -> Result<Vec<CutLoop>, BridgeSplitError> {
    build_cut_loops_internal(mesh, cut_edges, Some(provenance))
}

/// Recover every directed cut rim as one closed cycle.
///
/// Rims are walked in position-key order, so the result does not depend on the
/// order of `cut_edges`. Fails on a collapsed, opposing, branching or open rim,
/// on an ambiguous source edge and on a ring shorter than three vertices.
fn build_cut_loops_internal(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: Option<&ClipProvenance>,
) -> Result<Vec<CutLoop>, BridgeSplitError> {
    let CutScan {
        representative,
        directed,
        lineage_representatives,
        ambiguous_positions,
        ambiguous_edges,
        has_lineage,
    } = collect_cut_scan(mesh, cut_edges, provenance, CutPolicy::Strict)?;

    if has_lineage && !ambiguous_edges.is_empty() {
        return Err(damaged("cut rim contains an ambiguous source edge"));
    }

    for &(from, to) in &directed {
        if directed.contains(&(to, from)) {
            return Err(damaged("cut rim contains opposing duplicate segments"));
        }
    }

    let mut outgoing = BTreeMap::new();
    let mut incoming = BTreeMap::new();
    for &(from, to) in &directed {
        if outgoing.insert(from, to).is_some() {
            return Err(damaged("cut rim has a branching outgoing junction"));
        }
        if incoming.insert(to, from).is_some() {
            return Err(damaged("cut rim has a branching incoming junction"));
        }
    }
    if outgoing.len() != representative.len() || incoming.len() != representative.len() {
        return Err(damaged("cut rim is open or has an incomplete junction"));
    }

    let mut visited = BTreeSet::new();
    let mut loops = Vec::new();
    for &start in outgoing.keys() {
        let first_successor = outgoing[&start];
        if visited.contains(&(start, first_successor)) {
            continue;
        }
        let mut ring = Vec::new();
        let mut ring_vertices = BTreeSet::new();
        let mut current = start;
        loop {
            if !ring_vertices.insert(current) {
                if current == start {
                    break;
                }
                return Err(damaged("cut rim revisits a vertex before closing"));
            }
            let &global = representative
                .get(&current)
                .ok_or_else(|| damaged("cut rim lost a vertex representative"))?;
            ring.push(global);
            let &next = outgoing
                .get(&current)
                .ok_or_else(|| damaged("cut rim terminates before closing"))?;
            if !visited.insert((current, next)) {
                return Err(damaged("cut rim reuses a directed segment"));
            }
            current = next;
            if current == start {
                break;
            }
            if ring.len() > representative.len() {
                return Err(damaged("cut rim walk exceeded its vertex budget"));
            }
        }
        if ring.len() < 3 {
            return Err(damaged("cut rim has fewer than three vertices"));
        }
        let ring = finish_lineage_loop(
            mesh,
            ring,
            has_lineage,
            &lineage_representatives,
            &ambiguous_positions,
            true,
        )?;
        loops.push(ring);
    }
    if visited.len() != directed.len() {
        return Err(damaged(
            "not every generated cut segment belongs to a closed loop",
        ));
    }
    Ok(loops)
}

/// Recover every closed cycle; bounds-only components are dropped.
#[cfg(test)]
pub(in crate::bridge_split) fn build_closed_cut_loops(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
) -> Result<Vec<Vec<usize>>, BridgeSplitError> {
    build_closed_cut_loops_internal(mesh, cut_edges, None)
        .map(|loops| {
            loops
                .into_iter()
                .filter(|component| !component.bounds_only)
                .map(|ring| ring.vertices)
                .collect()
        })
}

pub(in crate::bridge_split) fn build_closed_cut_loops_with_provenance(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: &ClipProvenance,
) -> Result<Vec<CutLoop>, BridgeSplitError> {
    build_closed_cut_loops_internal(mesh, cut_edges, Some(provenance))
}

fn build_closed_cut_loops_internal(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: Option<&ClipProvenance>,
) -> Result<Vec<CutLoop>, BridgeSplitError> {
    let graph = build_surface_cut_graph(mesh, cut_edges, provenance)?;
    let CutGraph {
        representative,
        adjacency,
        edges,
        lineage_representatives,
        ambiguous_positions,
        ambiguous_edges,
        has_lineage,
    } = graph;
    let mut remaining = edges;

    let mut loops = Vec::new();
    while let Some(&(seed_from, seed_to)) = remaining.iter().next() {
        let component_vertices = connected_component(seed_from, seed_to, &adjacency);
        let component_edges = component_edges(&component_vertices, &adjacency);
        for edge in &component_edges {
            remaining.remove(edge);
        }

        if !is_simple_cycle(&component_vertices, &component_edges, &adjacency) {
            let vertices = component_vertices
                .iter()
                .map(|position| {
                    representative
                        .get(position)
                        .copied()
                        .ok_or_else(|| damaged("cut component lost a vertex representative"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            loops.push(rejected_bounds_component(vertices));
            continue;
        }
        let ambiguous_edge = component_edges
            .iter()
            .any(|edge| ambiguous_edges.contains(edge));
        let vertices = walk_closed_component(
            &component_vertices,
            &adjacency,
            &representative,
        )?;
        if ambiguous_edge {
            loops.push(rejected_cut_loop(vertices));
            continue;
        }
        let ring = finish_lineage_loop(
            mesh,
            vertices,
            has_lineage,
            &lineage_representatives,
            &ambiguous_positions,
            false,
        )?;
        loops.push(ring);
    }

    if loops.iter().all(|component| component.bounds_only) {
        return Err(damaged("no complete closed cut rim could be recovered"));
    }
    Ok(loops)
}

fn build_surface_cut_graph(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: Option<&ClipProvenance>,
) -> Result<CutGraph, BridgeSplitError> {
    let CutScan {
        representative,
        directed,
        lineage_representatives,
        ambiguous_positions,
        ambiguous_edges,
        has_lineage,
    } = collect_cut_scan(mesh, cut_edges, provenance, CutPolicy::Lenient)?;
    let edges: BTreeSet<CutEdge> = directed
        .into_iter()
        .map(|(from, to)| ordered_edge(from, to))
        .collect();
    if edges.is_empty() {
        return Err(damaged(
            "every cut segment collapsed to one geometric point",
        ));
    }

    let mut adjacency = CutAdjacency::new();
    for &(from, to) in &edges {
        adjacency.entry(from).or_default().insert(to);
        adjacency.entry(to).or_default().insert(from);
    }
    Ok(CutGraph {
        representative,
        adjacency,
        edges,
        lineage_representatives,
        ambiguous_positions,
        ambiguous_edges,
        has_lineage,
    })
}

/// Resolve each ring position to one source-lineage vertex.
///
/// With `strict`, an unresolved lineage is a `DamagedCutRim`; otherwise the ring
/// comes back with `cap_eligible` false.
fn finish_lineage_loop(
    mesh: &MeshEditBuffers,
    vertices: Vec<usize>,
    has_lineage: bool,
    lineage_representatives: &BTreeMap<PositionKey, BTreeMap<LineageKey, usize>>,
    ambiguous_positions: &BTreeSet<PositionKey>,
    strict: bool,
) -> Result<CutLoop, BridgeSplitError> {
    if !has_lineage {
        return Ok(CutLoop {
            lineages: vec![None; vertices.len()],
            vertices,
            cap_eligible: true,
            bounds_only: false,
        });
    }

    let mut representative_vertices = Vec::with_capacity(vertices.len());
    let mut lineages = Vec::with_capacity(vertices.len());
    for &vertex in &vertices {
        let point = mesh
            .vertices
            .get(vertex)
            .ok_or_else(|| MeshEditError::MalformedMesh {
                reason: "cut rim vertex is out of range while reading lineage".to_string(),
            })?;
        let position = canonical_position_key(point.position);
        let Some(candidates) = lineage_representatives.get(&position) else {
            return reject_lineage_loop(
                &vertices,
                strict,
                "cut rim lost source lineage at a vertex",
            );
        };
        if ambiguous_positions.contains(&position) || candidates.len() != 1 {
            return reject_lineage_loop(
                &vertices,
                strict,
                "cut rim has ambiguous source lineage at a vertex",
            );
        }
        let Some((&lineage, &lowest)) = candidates.iter().next() else {
            return reject_lineage_loop(
                &vertices,
                strict,
                "cut rim has no source lineage at a vertex",
            );
        };
        representative_vertices.push(lowest);
        lineages.push(Some(lineage));
    }
    Ok(CutLoop {
        vertices: representative_vertices,
        lineages,
        cap_eligible: true,
        bounds_only: false,
    })
}

/// `strict` turns an unresolved lineage into `DamagedCutRim`; otherwise the loop
/// is returned with `cap_eligible` false.
fn reject_lineage_loop(
    vertices: &[usize],
    strict: bool,
    reason: &str,
) -> Result<CutLoop, BridgeSplitError> {
    if strict {
        return Err(damaged(reason));
    }
    Ok(rejected_cut_loop(vertices.to_vec()))
}

fn rejected_cut_loop(vertices: Vec<usize>) -> CutLoop {
    CutLoop {
        lineages: vec![None; vertices.len()],
        vertices,
        cap_eligible: false,
        bounds_only: false,
    }
}

fn rejected_bounds_component(vertices: Vec<usize>) -> CutLoop {
    CutLoop {
        lineages: vec![None; vertices.len()],
        vertices,
        cap_eligible: false,
        bounds_only: true,
    }
}

fn ordered_edge(first: PositionKey, second: PositionKey) -> CutEdge {
    if first < second {
        (first, second)
    } else {
        (second, first)
    }
}

fn connected_component(
    seed_from: PositionKey,
    seed_to: PositionKey,
    adjacency: &CutAdjacency,
) -> BTreeSet<PositionKey> {
    let mut component = BTreeSet::new();
    let mut stack = vec![seed_from, seed_to];
    while let Some(vertex) = stack.pop() {
        if !component.insert(vertex) {
            continue;
        }
        if let Some(neighbors) = adjacency.get(&vertex) {
            stack.extend(neighbors.iter().copied());
        }
    }
    component
}

fn component_edges(
    vertices: &BTreeSet<PositionKey>,
    adjacency: &CutAdjacency,
) -> BTreeSet<CutEdge> {
    vertices
        .iter()
        .filter_map(|vertex| adjacency.get(vertex).map(|neighbors| (*vertex, neighbors)))
        .flat_map(|(vertex, neighbors)| {
            neighbors
                .iter()
                .map(move |neighbor| ordered_edge(vertex, *neighbor))
        })
        .collect()
}

fn is_simple_cycle(
    vertices: &BTreeSet<PositionKey>,
    edges: &BTreeSet<CutEdge>,
    adjacency: &CutAdjacency,
) -> bool {
    vertices.len() >= 3
        && edges.len() == vertices.len()
        && vertices.iter().all(|vertex| {
            adjacency
                .get(vertex)
                .is_some_and(|neighbors| neighbors.len() == 2)
        })
}

fn walk_closed_component(
    vertices: &BTreeSet<PositionKey>,
    adjacency: &CutAdjacency,
    representative: &BTreeMap<PositionKey, usize>,
) -> Result<Vec<usize>, BridgeSplitError> {
    let start = *vertices
        .first()
        .ok_or_else(|| damaged("closed cut component has no start vertex"))?;
    let mut ring_keys = Vec::with_capacity(vertices.len());
    let mut previous = None;
    let mut current = start;
    loop {
        ring_keys.push(current);
        let neighbors = adjacency
            .get(&current)
            .ok_or_else(|| damaged("closed cut component lost adjacency"))?;
        let next = neighbors
            .iter()
            .copied()
            .find(|candidate| Some(*candidate) != previous)
            .ok_or_else(|| damaged("closed cut component has no successor"))?;
        if next == start {
            break;
        }
        previous = Some(current);
        current = next;
        if ring_keys.len() > vertices.len() {
            return Err(damaged(
                "closed cut component walk exceeded its vertex budget",
            ));
        }
    }
    ring_keys
        .into_iter()
        .map(|key| {
            representative
                .get(&key)
                .copied()
                .ok_or_else(|| damaged("closed cut component lost a vertex representative"))
        })
        .collect()
}

fn damaged(reason: &str) -> BridgeSplitError {
    BridgeSplitError::DamagedCutRim {
        reason: reason.to_string(),
    }
}
