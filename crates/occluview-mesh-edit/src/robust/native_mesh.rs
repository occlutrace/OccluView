use glam::DVec3;
use manifold_csg::Manifold;

use super::{invalid_input, kernel_error, RobustCsgError, RobustMesh, RobustMeshPart};

/// Checks triangle count, finiteness and index range.
pub(super) fn validate_indexed_triangles(mesh: &RobustMesh) -> Result<(), RobustCsgError> {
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

/// Flattens positions to the interleaved `x, y, z` layout the kernel takes.
fn flatten_positions(positions: &[[f64; 3]]) -> Vec<f64> {
    positions
        .iter()
        .flat_map(|position| position.iter().copied())
        .collect()
}

/// Build a kernel manifold from an indexed mesh; validates the mesh first.
pub(super) fn manifold_from_mesh(mesh: &RobustMesh) -> Result<Manifold, RobustCsgError> {
    validate_indexed_triangles(mesh)?;
    Manifold::from_mesh_f64(&flatten_positions(&mesh.positions), 3, &mesh.indices)
        .map_err(kernel_error)
}

/// Build a manifold from the closed shell and its axis-aligned bounds; shells
/// with a maximum extent below 1e-6 mm are built at unit scale and mapped back
/// because the kernel loses precision on tiny coordinates.
pub(super) fn manifold_from_closed_shell(
    mesh: &RobustMesh,
    bounds_min: [f64; 3],
    bounds_max: [f64; 3],
) -> Result<Manifold, RobustCsgError> {
    let extent = DVec3::from_array(bounds_max) - DVec3::from_array(bounds_min);
    let scale = extent.max_element();
    if !scale.is_finite() || scale <= 0.0 {
        return Err(invalid_input("closed shell has invalid bounds"));
    }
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

/// Positions and indices from kernel output; extra vertex properties are
/// ignored. Fails on a malformed property block or a non-finite position.
pub(super) fn part_from_manifold(manifold: Manifold) -> Result<RobustMeshPart, RobustCsgError> {
    let (properties, property_count, indices) = manifold.to_mesh_f64();
    if property_count < 3 || properties.len() % property_count != 0 {
        return Err(kernel_error("native CSG returned malformed vertex properties"));
    }
    let mut positions = Vec::with_capacity(properties.len() / property_count);
    for properties in properties.chunks_exact(property_count) {
        let position = [properties[0], properties[1], properties[2]];
        if !DVec3::from_array(position).is_finite() {
            return Err(kernel_error("native CSG returned non-finite geometry"));
        }
        positions.push(position);
    }
    Ok(RobustMeshPart { positions, indices })
}
