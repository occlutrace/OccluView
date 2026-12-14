use glam::{DVec3, Vec3};
use occluview_geometry::{average_duplicate_normal_group, coincident_position_key};

/// Defined in `occluview-geometry` and shared with the loader.
pub use occluview_geometry::DEGENERATE_AREA_SIN;
use std::collections::HashMap;

use super::{validate_triangle_mesh_data, EditVertex, MeshEditError};

pub use occluview_geometry::MAX_PAIRWISE_DUPLICATE_GROUP;

/// Recompute every vertex normal from triangle winding, overwriting stored
/// normals.
///
/// # Errors
/// [`MeshEditError::MalformedMesh`] if indices are invalid.
pub fn recompute_all_normals(
    vertices: &mut [EditVertex],
    indices: &[u32],
) -> Result<(), MeshEditError> {
    validate_triangle_mesh_data(vertices, indices)?;

    if indices.is_empty() {
        for vertex in vertices.iter_mut() {
            vertex.normal = [0.0; 3];
        }
        return Ok(());
    }

    let mut normals = vec![DVec3::ZERO; vertices.len()];
    for triangle in indices.as_chunks::<3>().0 {
        let ia = triangle[0] as usize;
        let ib = triangle[1] as usize;
        let ic = triangle[2] as usize;

        let a = Vec3::from_array(vertices[ia].position).as_dvec3();
        let b = Vec3::from_array(vertices[ib].position).as_dvec3();
        let c = Vec3::from_array(vertices[ic].position).as_dvec3();
        let face_normal = (b - a).cross(c - a);
        // Relative to the facet's own edges, not an absolute epsilon.
        let longest_edge_sq = (b - a)
            .length_squared()
            .max((c - b).length_squared())
            .max((a - c).length_squared());
        if face_normal.is_finite()
            && face_normal.length_squared()
                > longest_edge_sq * longest_edge_sq * f64::from(DEGENERATE_AREA_SIN)
        {
            normals[ia] += face_normal;
            normals[ib] += face_normal;
            normals[ic] += face_normal;
        }
    }

    for (vertex, normal) in vertices.iter_mut().zip(normals) {
        vertex.normal = if normal.length_squared() > 0.0 && normal.is_finite() {
            normal.normalize().as_vec3().to_array()
        } else {
            Vec3::Z.to_array()
        };
    }

    smooth_duplicate_position_normals(vertices);
    Ok(())
}

#[cfg(test)]
pub(crate) fn smooth_duplicate_position_normals_for_tests(vertices: &mut [EditVertex]) {
    smooth_duplicate_position_normals(vertices);
}

fn smooth_duplicate_position_normals(vertices: &mut [EditVertex]) {
    let mut groups: HashMap<[i32; 3], Vec<usize>> = HashMap::with_capacity(vertices.len());
    for (index, vertex) in vertices.iter().enumerate() {
        groups
            .entry(coincident_position_key(vertex.position))
            .or_default()
            .push(index);
    }

    let source_normals: Vec<Vec3> = vertices
        .iter()
        .map(|vertex| {
            let normal = Vec3::from_array(vertex.normal);
            if normal.is_finite() && normal.length_squared() > f32::EPSILON {
                normal.normalize()
            } else {
                Vec3::ZERO
            }
        })
        .collect();
    let mut smoothed = source_normals.clone();

    let mut source = Vec::new();
    let mut out = Vec::new();
    for indices in groups.values().filter(|indices| indices.len() > 1) {
        source.clear();
        source.extend(indices.iter().map(|&index| source_normals[index]));
        out.clear();
        out.extend_from_slice(&source);
        average_duplicate_normal_group(indices.len(), |slot| source[slot], &mut out);
        for (slot, &index) in indices.iter().enumerate() {
            smoothed[index] = out[slot];
        }
    }

    for (vertex, normal) in vertices.iter_mut().zip(smoothed) {
        if normal.length_squared() > f32::EPSILON {
            vertex.normal = normal.to_array();
        }
    }
}

#[cfg(test)]
mod shared_tolerance_tests {
    use super::coincident_position_key;
    use occluview_geometry::COINCIDENT_POSITION_EPS_MM;

    #[test]
    fn scaled_triangle_normals_contract_regression() {
        for scale in [1.0e-15_f32, 1.0, 1.0e20] {
            let mut vertices = [
                super::EditVertex::at([0.0, 0.0, 0.0]),
                super::EditVertex::at([0.0, scale, 0.0]),
                super::EditVertex::at([0.0, 0.0, scale]),
            ];
            super::recompute_all_normals(&mut vertices, &[0, 1, 2]).unwrap();
            for vertex in vertices {
                assert!(
                    (glam::Vec3::from_array(vertex.normal) - glam::Vec3::X).length() < 1.0e-6,
                    "healthy facets must keep their direction at scale {scale}"
                );
            }
        }
    }

    #[test]
    fn one_tolerance_decides_which_vertices_share_a_normal() {
        let origin = [0.0_f32, 0.0, 0.0];
        let inside = [COINCIDENT_POSITION_EPS_MM * 0.4, 0.0, 0.0];
        let outside = [COINCIDENT_POSITION_EPS_MM * 4.0, 0.0, 0.0];

        assert_eq!(
            coincident_position_key(origin),
            coincident_position_key(inside),
            "positions inside the tolerance must be one point"
        );
        assert_ne!(
            coincident_position_key(origin),
            coincident_position_key(outside),
            "positions well outside it must not be"
        );
        assert_eq!(
            coincident_position_key([f32::NAN, f32::INFINITY, 0.0]),
            [0, 0, 0]
        );
    }
}
