use std::sync::Arc;

use manifold_csg::Manifold;

use super::disc_split::split_prepared_with_separator_disc;
use super::native_mesh::{
    manifold_from_closed_shell, part_from_manifold, validate_indexed_triangles,
};
use super::placement::{checked_placement_determinant, transform_mesh};
use super::shell_recovery::{build_oriented_solids, recover_shells};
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
/// Preparation validates the mesh and computes the shell union once; the
/// resulting solid can be split at many placements.
///
/// # Errors
/// Returns `Err` when positions are non-finite, an index is out of range, a
/// shell does not close or cannot be classified, a cluster is empty or has no
/// usable volume, or the kernel rejects the mesh.
pub fn prepare_robust_solid(mesh: &RobustMesh) -> Result<PreparedRobustSolid, RobustCsgError> {
    PreparedRobustSolid::new(mesh)
}

impl PreparedRobustSolid {
    /// Prepare one indexed mesh; equivalent to [`prepare_robust_solid`].
    ///
    /// # Errors
    /// Returns the same errors as [`prepare_robust_solid`].
    pub fn new(mesh: &RobustMesh) -> Result<Self, RobustCsgError> {
        validate_indexed_triangles(mesh)?;
        let mut shells = recover_shells(mesh)?;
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
