use std::sync::Arc;

use manifold_csg::Manifold;

use super::disc_split::split_prepared_with_separator_disc;
use super::native_mesh::{
    manifold_from_closed_shell, part_from_manifold, validate_indexed_triangles,
};
use super::placement::{checked_placement_determinant, transform_mesh};
use super::shell_recovery::{build_oriented_solids, recover_shells, shell_ordering};
use super::{
    invalid_input, kernel_error, position_bounds, RobustCsgError, RobustMesh, SeparatorDisc,
};

/// Opaque local-space solid prepared for repeated separator placements.
#[derive(Clone)]
pub struct PreparedRobustSolid {
    inner: Arc<PreparedSolidInner>,
}

/// Native solids plus the local meshes the mirrored path rebuilds them from.
struct PreparedSolidInner {
    solids: Vec<Manifold>,
    local_meshes: Vec<RobustMesh>,
}

impl std::fmt::Debug for PreparedRobustSolid {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PreparedRobustSolid")
            .field("local_volume", &self.local_volume())
            .finish_non_exhaustive()
    }
}

/// Build a reusable local-space solid from a closed mesh.
///
/// # Errors
/// Returns `Err` when the mesh is not a closed, consistently oriented solid, yields no usable triangles, or the kernel rejects it.
pub fn prepare_robust_solid(mesh: &RobustMesh) -> Result<PreparedRobustSolid, RobustCsgError> {
    PreparedRobustSolid::new(mesh)
}

impl PreparedRobustSolid {
    /// Prepare one raw indexed mesh; fails unless it is a closed, consistently oriented solid.
    ///
    /// # Errors
    /// Returns `Err` for bad indices, shell recovery or orientation failures, an empty or zero-volume cluster, or a kernel error.
    pub fn new(mesh: &RobustMesh) -> Result<Self, RobustCsgError> {
        validate_indexed_triangles(mesh)?;
        let mut shells = recover_shells(mesh)?;
        shells.sort_by(shell_ordering);
        let solids = match build_oriented_solids(&shells) {
            Ok(solids) => solids,
            Err(original_error) => {
                // Retry with reversed winding; the original error wins if that fails too.
                for shell in &mut shells {
                    shell.reverse_winding();
                }
                build_oriented_solids(&shells).map_err(|_| original_error)?
            }
        };
        let mut local_meshes = Vec::with_capacity(solids.len());
        for solid in &solids {
            solid.status().map_err(kernel_error)?;
            let volume = solid.volume();
            if solid.is_empty() || !volume.is_finite() || volume <= 0.0 {
                return Err(invalid_input("prepared solid cluster is empty"));
            }
            let local = part_from_manifold(solid.clone())?;
            if local.positions.is_empty() || local.indices.is_empty() {
                return Err(invalid_input(
                    "prepared solid cluster has no output triangles",
                ));
            }
            local_meshes.push(RobustMesh {
                positions: local.positions,
                indices: local.indices,
            });
        }

        Ok(Self {
            inner: Arc::new(PreparedSolidInner {
                solids,
                local_meshes,
            }),
        })
    }

    /// Total enclosed volume of the prepared solids in cubic millimeters of local space.
    #[must_use]
    pub fn local_volume(&self) -> f64 {
        self.inner.solids.iter().map(Manifold::volume).sum()
    }

    /// Split at a local-to-world column-major 4x3 transform; a negative determinant mirrors.
    ///
    /// # Errors
    /// Returns `Err` when the transform is invalid, the separator misses or cuts ambiguously, or components cannot be grouped.
    pub fn split_with_separator_disc(
        &self,
        transform: &[f64; 12],
        disc: SeparatorDisc,
    ) -> Result<super::RobustSplit, RobustCsgError> {
        split_prepared_with_separator_disc(self, transform, disc)
    }

    /// Native solids placed by `transform`; a mirrored placement rebuilds them
    /// from the local meshes with reversed winding.
    pub(super) fn transformed_manifolds(
        &self,
        transform: &[f64; 12],
    ) -> Result<Vec<Manifold>, RobustCsgError> {
        let determinant = checked_placement_determinant(transform)?;
        let transformed = if determinant < 0.0 {
            self.inner
                .local_meshes
                .iter()
                .map(|mesh| transform_mesh(mesh, transform, true))
                .map(|mesh| {
                    mesh.and_then(|mesh| {
                        let (minimum, maximum) = position_bounds(&mesh.positions);
                        manifold_from_closed_shell(&mesh, minimum, maximum)
                    })
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            self.inner
                .solids
                .iter()
                .map(|solid| solid.transform(transform))
                .collect()
        };
        for solid in &transformed {
            solid.status().map_err(kernel_error)?;
        }
        Ok(transformed)
    }
}

pub(super) struct DisjointSet {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl DisjointSet {
    pub(super) fn new(length: usize) -> Self {
        Self {
            parent: (0..length).collect(),
            rank: vec![0; length],
        }
    }

    pub(super) fn root(&mut self, value: usize) -> usize {
        let mut root = value;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        let mut current = value;
        while self.parent[current] != current {
            let next = self.parent[current];
            self.parent[current] = root;
            current = next;
        }
        root
    }

    pub(super) fn union(&mut self, left: usize, right: usize) {
        let left = self.root(left);
        let right = self.root(right);
        if left != right {
            match self.rank[left].cmp(&self.rank[right]) {
                std::cmp::Ordering::Less => self.parent[left] = right,
                std::cmp::Ordering::Greater => self.parent[right] = left,
                std::cmp::Ordering::Equal => {
                    self.parent[right] = left;
                    self.rank[left] = self.rank[left].saturating_add(1);
                }
            }
        }
    }
}
