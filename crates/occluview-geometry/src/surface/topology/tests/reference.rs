//! The topology as one pass in triangle order gives it: the oracle for the parallel one.

use std::collections::BTreeMap;

use glam::{DVec3, Vec3};

use super::super::{Facets, NOT_KEPT, Topology};

/// Kept triangle or [`NOT_KEPT`], edge slot, and whether the edge runs from the lower vertex.
type Use = (u32, usize, bool);

pub(super) fn serial_topology(facets: &Facets<'_>) -> Topology {
    let mut sums = vec![DVec3::ZERO; facets.vertices];
    let mut kept_uses: BTreeMap<[u32; 2], Vec<Use>> = BTreeMap::new();
    let mut connector_uses: BTreeMap<[u32; 2], Vec<Use>> = BTreeMap::new();
    let mut triangle_vertices = Vec::new();
    for (ids, &slot) in facets
        .vertex_of
        .as_chunks::<3>()
        .0
        .iter()
        .zip(facets.slot_of)
    {
        let uses = if slot == NOT_KEPT {
            &mut connector_uses
        } else {
            &mut kept_uses
        };
        for edge in 0..3 {
            let (a, b) = (ids[edge], ids[(edge + 1) % 3]);
            uses.entry([a.min(b), a.max(b)])
                .or_default()
                .push((slot, edge, a < b));
        }
        if slot == NOT_KEPT {
            continue;
        }
        let points = &facets.points[slot as usize];
        for corner in 0..3 {
            let to_next = points[(corner + 1) % 3] - points[corner];
            let to_previous = points[(corner + 2) % 3] - points[corner];
            let angle = to_next.angle_between(to_previous);
            if angle.is_finite() {
                sums[ids[corner] as usize] += facets.normals[slot as usize] * angle;
            }
        }
        triangle_vertices.push(*ids);
    }
    let mut topology = Topology {
        edge_normals: vec![[Vec3::ZERO; 3]; triangle_vertices.len()],
        edge_border: vec![0; triangle_vertices.len()],
        vertex_normals: sums
            .iter()
            .map(|sum| sum.normalize_or_zero().as_vec3())
            .collect(),
        vertex_border: vec![false; facets.vertices],
        orientation_coherent: true,
        triangle_vertices,
    };
    for (ends, uses) in &kept_uses {
        let count = uses.len() + connector_uses.get(ends).map_or(0, Vec::len);
        let mut sum = DVec3::ZERO;
        let mut direction = 0;
        for &(slot, _, forward) in uses {
            sum += facets.normals[slot as usize];
            direction += if forward { 1 } else { -1 };
        }
        topology.orientation_coherent &= count <= 2 && (count != 2 || direction == 0);
        for &(slot, edge, _) in uses {
            topology.edge_normals[slot as usize][edge] = sum.normalize_or_zero().as_vec3();
            if count == 1 {
                topology.edge_border[slot as usize] |= 1 << edge;
            }
        }
        if count == 1 {
            for &end in ends {
                topology.vertex_border[end as usize] = true;
            }
        }
    }
    topology
}
