use glam::{DAffine3, DVec3, Vec3};

use super::super::SurfaceIndex;
use super::support::{plane, soup};

#[test]
fn cached_facet_bounds_fit_resident_admission() {
    use super::super::super::BuildOutcome;
    use super::super::GeometryControl;
    let (positions, indices) = plane(32, 0.5);
    let control = GeometryControl::unlimited();
    let BuildOutcome::Complete(index) = SurfaceIndex::build_controlled(
        soup(&positions, &indices),
        DAffine3::IDENTITY,
        &control,
    ) else {
        panic!("finite synthetic grid must build");
    };
    assert_eq!(index.facet_bounds.len(), index.corners.len());
    let capacity_bytes = |capacity, size| capacity * size;
    let arrays = [
        capacity_bytes(index.corners.capacity(), size_of::<[DVec3; 3]>()),
        capacity_bytes(index.facet_bounds.capacity(), size_of::<(DVec3, DVec3)>()),
        capacity_bytes(index.normals.capacity(), size_of::<DVec3>()),
        capacity_bytes(index.sources.capacity(), size_of::<u32>()),
        capacity_bytes(index.starts.capacity(), size_of::<u32>()),
        capacity_bytes(index.items.capacity(), size_of::<u32>()),
        index.gaps.capacity(),
        capacity_bytes(index.components.capacity(), size_of::<(DVec3, DVec3)>()),
        capacity_bytes(index.triangle_components.capacity(), size_of::<usize>()),
        capacity_bytes(index.topology.triangle_vertices.capacity(), size_of::<[u32; 3]>()),
        capacity_bytes(
            index.topology.edge_normals.capacity(),
            size_of::<[Vec3; 3]>(),
        ),
        index.topology.edge_border.capacity(),
        capacity_bytes(
            index.topology.vertex_normals.capacity(),
            size_of::<Vec3>(),
        ),
        capacity_bytes(index.topology.vertex_border.capacity(), size_of::<bool>()),
    ];
    assert!(index.resident_size_bytes() >= arrays.into_iter().sum::<usize>() as u64);
    assert_eq!(control.counters().memory_bytes, index.resident_size_bytes());
    drop(index);
    assert_eq!(control.counters().memory_bytes, 0);
}
