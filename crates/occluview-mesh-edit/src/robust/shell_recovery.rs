use std::collections::BTreeMap;

use glam::DVec3;
use manifold_csg::Manifold;

use super::disjoint_set::DisjointSet;
use super::fan_pairing::{pair_edge, pair_edge_fan, EdgeUse};
use super::native_mesh::manifold_from_closed_shell;
use super::solid_compose::{subtract_contained_voids, union_overlapping_clusters};
use super::{invalid_input, position_bounds, RobustCsgError, RobustMesh};

/// Positions after merging coincident vertices, with remapped triangles.
type CanonicalMesh = (Vec<[f64; 3]>, Vec<[u64; 3]>);

#[derive(Clone)]
pub(super) struct Shell {
    positions: Vec<[f64; 3]>,
    indices: Vec<u64>,
    signed_volume: f64,
    minimum: [f64; 3],
    maximum: [f64; 3],
}

impl Shell {
    pub(super) fn reverse_winding(&mut self) {
        for triangle in self.indices.as_chunks_mut::<3>().0 {
            triangle.swap(1, 2);
        }
        self.signed_volume = -self.signed_volume;
    }

    fn reversed(&self) -> Self {
        let mut shell = self.clone();
        shell.reverse_winding();
        shell
    }

    fn manifold(&self) -> Result<Manifold, RobustCsgError> {
        manifold_from_closed_shell(
            &RobustMesh {
                positions: self.positions.clone(),
                indices: self.indices.clone(),
            },
            self.minimum,
            self.maximum,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PositionKey([u64; 3]);

/// Precondition: `validate_indexed_triangles` accepted `mesh`. If the raw index
/// graph does not close, merges bit-identical positions and retries with
/// even-count edge fan pairing. Returned shells are ordered by `shell_ordering`.
pub(super) fn recover_shells(mesh: &RobustMesh) -> Result<Vec<Shell>, RobustCsgError> {
    reject_geometrically_collapsed_faces(mesh)?;
    let raw_triangles = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|face| [face[0], face[1], face[2]])
        .collect::<Vec<_>>();
    // Duplicate positions leave the raw index graph open or non-manifold;
    // retry after merging them and allowing even-count edge fans.
    if let Ok(shells) = recover_from_topology(&mesh.positions, &raw_triangles, false) {
        return Ok(shells);
    }

    let (positions, triangles) = canonicalize_mesh(mesh)?;
    recover_from_topology(&positions, &triangles, true)
}

fn reject_geometrically_collapsed_faces(mesh: &RobustMesh) -> Result<(), RobustCsgError> {
    for face in mesh.indices.as_chunks::<3>().0 {
        let keys = face
            .iter()
            .map(|&index| {
                let position = mesh.positions[usize::try_from(index)
                    .map_err(|_| invalid_input("mesh index exceeds platform address space"))?];
                Ok(PositionKey(position.map(canonical_zero).map(f64::to_bits)))
            })
            .collect::<Result<Vec<_>, RobustCsgError>>()?;
        if keys[0] == keys[1] || keys[1] == keys[2] || keys[2] == keys[0] {
            return Err(invalid_input(
                "mesh contains a geometrically degenerate triangle",
            ));
        }
    }
    Ok(())
}

/// Group triangles into shells by pairing edge uses. Open edges, edges with
/// inconsistent winding, odd fans, and fans above MAX_EDGE_FAN_PAIRS per
/// direction are refused; even fans are paired only when allow_edge_fans is set.
fn recover_from_topology(
    positions: &[[f64; 3]],
    triangles: &[[u64; 3]],
    allow_edge_fans: bool,
) -> Result<Vec<Shell>, RobustCsgError> {
    let mut edges: BTreeMap<(u64, u64), Vec<EdgeUse>> = BTreeMap::new();
    for (triangle, &[a, b, c]) in triangles.iter().enumerate() {
        for (from, to, opposite) in [(a, b, c), (b, c, a), (c, a, b)] {
            let key = ordered_edge(from, to);
            edges.entry(key).or_default().push(EdgeUse {
                triangle,
                from,
                to,
                opposite,
            });
        }
    }

    let mut components = DisjointSet::new(triangles.len());
    // Pair two-face edges first so fan pairing can reuse the recovered shell identity.
    for uses in edges.values() {
        if let [left, right] = uses.as_slice() {
            pair_edge(&mut components, *left, *right)?;
        }
    }
    for (edge, uses) in &edges {
        match uses.as_slice() {
            [_, _] => {}
            _ if allow_edge_fans && uses.len() >= 4 && uses.len() % 2 == 0 => {
                pair_edge_fan(*edge, uses, positions, &mut components)?;
            }
            _ => return Err(invalid_input("recovered shell is open or non-manifold")),
        }
    }

    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for triangle in 0..triangles.len() {
        let root = components.root(triangle);
        groups.entry(root).or_default().push(triangle);
    }
    let mut shells = groups
        .values()
        .map(|members| extract_shell(positions, triangles, members))
        .collect::<Result<Vec<_>, _>>()?;
    if shells.is_empty() {
        return Err(invalid_input("mesh contains no closed shell"));
    }
    shells.sort_by(shell_ordering);
    Ok(shells)
}

fn extract_shell(
    positions: &[[f64; 3]],
    triangles: &[[u64; 3]],
    members: &[usize],
) -> Result<Shell, RobustCsgError> {
    let mut remap = BTreeMap::new();
    let mut shell_positions = Vec::new();
    let mut shell_indices = Vec::with_capacity(members.len() * 3);
    for &triangle_id in members {
        for &global_index in &triangles[triangle_id] {
            let local_index = if let Some(&local_index) = remap.get(&global_index) {
                local_index
            } else {
                let local_index = u64::try_from(shell_positions.len())
                    .map_err(|_| invalid_input("shell vertex count exceeds u64::MAX"))?;
                let position = positions
                    .get(usize::try_from(global_index).map_err(|_| {
                        invalid_input("shell vertex index exceeds platform address space")
                    })?)
                    .copied()
                    .ok_or_else(|| invalid_input("shell vertex index is out of range"))?;
                remap.insert(global_index, local_index);
                shell_positions.push(position);
                local_index
            };
            shell_indices.push(local_index);
        }
    }
    validate_shell_topology(&shell_indices)?;
    let signed_volume = signed_volume(&shell_positions, &shell_indices)?;
    if !signed_volume.is_finite() || signed_volume == 0.0 {
        return Err(invalid_input("shell has no finite signed volume"));
    }
    let (minimum, maximum) = position_bounds(&shell_positions);
    Ok(Shell {
        positions: shell_positions,
        indices: shell_indices,
        signed_volume,
        minimum,
        maximum,
    })
}

/// Merges bit-identical positions, folding `-0.0` into `+0.0`.
fn canonicalize_mesh(mesh: &RobustMesh) -> Result<CanonicalMesh, RobustCsgError> {
    let mut positions = Vec::new();
    let mut position_ids = BTreeMap::new();
    let mut source_to_canonical = Vec::with_capacity(mesh.positions.len());
    for &position in &mesh.positions {
        let position = position.map(canonical_zero);
        let key = PositionKey(position.map(f64::to_bits));
        let canonical = if let Some(&existing) = position_ids.get(&key) {
            existing
        } else {
            let index = u64::try_from(positions.len())
                .map_err(|_| invalid_input("vertex count exceeds u64::MAX"))?;
            positions.push(position);
            position_ids.insert(key, index);
            index
        };
        source_to_canonical.push(canonical);
    }
    let canonical_indices = mesh
        .indices
        .iter()
        .map(|&index| {
            source_to_canonical
                .get(
                    usize::try_from(index)
                        .map_err(|_| invalid_input("mesh index exceeds platform address space"))?,
                )
                .copied()
                .ok_or_else(|| invalid_input("mesh index is out of range"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((
        positions,
        canonical_indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|face| [face[0], face[1], face[2]])
            .collect(),
    ))
}

/// Union outward shells and subtract contained voids.
pub(super) fn build_oriented_solids(shells: &[Shell]) -> Result<Vec<Manifold>, RobustCsgError> {
    let mut additives = Vec::new();
    let mut voids = Vec::new();
    for (shell_index, shell) in shells.iter().enumerate() {
        if shell.signed_volume > 0.0 {
            additives.push(shell);
        } else if shell.signed_volume < 0.0 {
            voids.push((shell_index, shell));
        } else {
            return Err(RobustCsgError::AmbiguousShellWinding {
                shell: shell_index,
                reason: "shell has zero signed volume".to_string(),
            });
        }
    }
    if additives.is_empty() {
        return Err(invalid_input("mesh contains no outward additive shell"));
    }

    let additive_manifolds = additives
        .iter()
        .map(|shell| shell.manifold())
        .collect::<Result<Vec<_>, _>>()?;
    let additive_bounds = additives
        .iter()
        .map(|shell| (shell.minimum, shell.maximum))
        .collect::<Vec<_>>();
    let additive_solids = union_overlapping_clusters(&additive_manifolds, &additive_bounds)?;
    let voids = voids
        .into_iter()
        .map(|(shell_index, shell)| Ok((shell_index, shell.reversed().manifold()?)))
        .collect::<Result<Vec<_>, RobustCsgError>>()?;
    subtract_contained_voids(additive_solids, voids)
}

/// Each edge must be used exactly twice, once in each direction.
fn validate_shell_topology(indices: &[u64]) -> Result<(), RobustCsgError> {
    let mut edges: BTreeMap<(u64, u64), Vec<(u64, u64)>> = BTreeMap::new();
    for triangle in indices.as_chunks::<3>().0 {
        for (from, to) in [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ] {
            edges
                .entry(ordered_edge(from, to))
                .or_default()
                .push((from, to));
        }
    }
    if edges
        .values()
        .any(|uses| uses.len() != 2 || uses[0].0 != uses[1].1 || uses[0].1 != uses[1].0)
    {
        return Err(invalid_input("recovered shell is open or non-manifold"));
    }
    Ok(())
}

/// Signed volume as the tetrahedron sum over triangles.
///
/// Precondition: `indices` is non-empty and a multiple of three; the first
/// vertex anchors the tetrahedron fan.
fn signed_volume(positions: &[[f64; 3]], indices: &[u64]) -> Result<f64, RobustCsgError> {
    let position = |index: u64| {
        positions
            .get(
                usize::try_from(index)
                    .map_err(|_| invalid_input("shell index exceeds platform address space"))?,
            )
            .copied()
            .map(DVec3::from_array)
            .ok_or_else(|| invalid_input("shell index is out of range"))
    };
    let origin = position(indices[0])?;
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .try_fold(0.0, |volume, triangle| {
            let a = position(triangle[0])? - origin;
            let b = position(triangle[1])? - origin;
            let c = position(triangle[2])? - origin;
            Ok(volume + a.dot(b.cross(c)) / 6.0)
        })
}

/// Orders shells by minimum corner, then maximum corner, then index count.
fn shell_ordering(left: &Shell, right: &Shell) -> std::cmp::Ordering {
    left.minimum
        .iter()
        .chain(left.maximum.iter())
        .zip(right.minimum.iter().chain(right.maximum.iter()))
        .map(|(left, right)| left.total_cmp(right))
        .find(|ordering| *ordering != std::cmp::Ordering::Equal)
        .unwrap_or_else(|| left.indices.len().cmp(&right.indices.len()))
}

fn ordered_edge(from: u64, to: u64) -> (u64, u64) {
    if from < to {
        (from, to)
    } else {
        (to, from)
    }
}

/// Fold `-0.0` into `+0.0` so bit keys agree.
fn canonical_zero(value: f64) -> f64 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_zero_positions_share_one_canonical_vertex() {
        let mesh = RobustMesh {
            positions: vec![
                [-0.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            indices: vec![0, 2, 3, 1, 3, 2],
        };

        let (positions, triangles) = canonicalize_mesh(&mesh).expect("canonical mesh");

        assert_eq!(positions.len(), 3);
        assert!(positions
            .iter()
            .all(|position| position.iter().all(|coordinate| !coordinate.is_sign_negative())));
        assert_eq!(triangles, vec![[0, 1, 2], [0, 2, 1]]);
    }
}
