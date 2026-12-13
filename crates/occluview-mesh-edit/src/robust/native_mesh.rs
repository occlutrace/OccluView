use glam::DVec3;
use manifold_csg::Manifold;

use super::{
    flatten_positions, invalid_input, kernel_error, RobustCsgError, RobustMesh, RobustMeshPart,
};

/// Checks triangle count, finiteness and index range.
///
/// Degenerate triangles, open shells and non-manifold edges are rejected later
/// by the prepared-solid path.
pub(crate) fn validate_indexed_triangles(mesh: &RobustMesh) -> Result<(), RobustCsgError> {
    if mesh.positions.is_empty() || mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(3)
    {
        return Err(invalid_input("mesh must contain indexed triangles"));
    }
    if mesh
        .positions
        .iter()
        .any(|&position| !DVec3::from_array(position).is_finite())
    {
        return Err(invalid_input("mesh positions must be finite"));
    }
    let vertex_count = u64::try_from(mesh.positions.len())
        .map_err(|_| invalid_input("vertex count exceeds u64::MAX"))?;
    if mesh.indices.iter().any(|&index| index >= vertex_count) {
        return Err(invalid_input("mesh index is out of range"));
    }
    Ok(())
}

/// Build a manifold from an indexed triangle mesh.
pub(crate) fn manifold_from_mesh(mesh: &RobustMesh) -> Result<Manifold, RobustCsgError> {
    validate_indexed_triangles(mesh)?;
    Manifold::from_mesh_f64(&flatten_positions(&mesh.positions), 3, &mesh.indices)
        .map_err(kernel_error)
}

/// Build a manifold from a closed shell, using caller-supplied bounds.
///
/// The bounds are taken on trust and are not checked against the positions.
pub(crate) fn manifold_from_closed_shell(
    mesh: &RobustMesh,
    bounds_min: [f64; 3],
    bounds_max: [f64; 3],
) -> Result<Manifold, RobustCsgError> {
    let extent = DVec3::from_array(bounds_max) - DVec3::from_array(bounds_min);
    let scale = extent.max_element();
    if !scale.is_finite() || scale <= 0.0 {
        return Err(invalid_input("closed shell has invalid bounds"));
    }
    // Shells whose largest extent is below 1e-6 mm are built at unit scale and
    // scaled back, because the kernel loses precision at that size; the result
    // is not bit-identical to a direct build.
    if scale >= 1.0e-6 {
        return manifold_from_mesh(mesh);
    }

    let center = (DVec3::from_array(bounds_min) + DVec3::from_array(bounds_max)) * 0.5;
    let normalized = RobustMesh {
        positions: mesh
            .positions
            .iter()
            .map(|&position| ((DVec3::from_array(position) - center) / scale).to_array())
            .collect(),
        indices: mesh.indices.clone(),
    };
    let manifold = manifold_from_mesh(&normalized)?.transform(&[
        scale, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, scale, center.x, center.y, center.z,
    ]);
    manifold.status().map_err(kernel_error)?;
    Ok(manifold)
}

/// Positions and indices from kernel output; extra vertex properties are ignored.
pub(crate) fn part_from_manifold(manifold: Manifold) -> Result<RobustMeshPart, RobustCsgError> {
    let (properties, property_count, indices) = manifold.to_mesh_f64();
    if property_count < 3 || properties.len() % property_count != 0 {
        return Err(RobustCsgError::Kernel {
            reason: "native CSG returned malformed vertex properties".to_string(),
        });
    }
    let mut positions = Vec::with_capacity(properties.len() / property_count);
    for properties in properties.chunks_exact(property_count) {
        let position = [properties[0], properties[1], properties[2]];
        if !DVec3::from_array(position).is_finite() {
            return Err(RobustCsgError::Kernel {
                reason: "native CSG returned non-finite geometry".to_string(),
            });
        }
        positions.push(position);
    }
    Ok(RobustMeshPart { positions, indices })
}
