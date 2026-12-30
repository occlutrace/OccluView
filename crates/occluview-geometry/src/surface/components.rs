//! Bounds of the connected components of the kept triangles.

use glam::DVec3;
use rayon::prelude::*;

use super::control::allocated_vec;
use super::topology::NOT_KEPT;
use super::union_find::{join_components, root_of};
use super::{GeometryControl, GeometryStop};

/// Triangles whose boxes one task gathers.
const TASK: usize = 1 << 14;

type Bounds = (DVec3, DVec3);

/// Triangles over welded vertices, as the component search reads them.
pub(super) struct Joined<'a> {
    /// Vertex index of every source corner.
    pub(super) indices: &'a [u32],
    pub(super) input_vertices: usize,
    /// Welded vertex of every source corner, [`super::NO_GROUP`] in a skipped triangle.
    pub(super) vertex_of: &'a [u32],
    /// First corner of every welded vertex.
    pub(super) first_corner: &'a [u32],
    pub(super) slot_of: &'a [u32],
    pub(super) sources: &'a [u32],
    pub(super) facet_bounds: &'a [Bounds],
}

fn merged(left: Bounds, right: Bounds) -> Bounds {
    (left.0.min(right.0), left.1.max(right.1))
}

impl Joined<'_> {
    /// Root of every welded vertex. A root is the welded vertex that would stay the root if every
    /// input vertex were joined to the first one at its position, corner by corner: a larger
    /// component keeps its root, and the left one does on a tie. A new input vertex is alone
    /// when it comes to its position, so it only adds one to the size there.
    fn roots(&self, control: &GeometryControl) -> Result<Vec<usize>, GeometryStop> {
        let welded = self.first_corner.len();
        let mut parent: Vec<usize> = allocated_vec(welded, control)?;
        parent.extend(0..welded);
        let mut sizes = allocated_vec(welded, control)?;
        sizes.resize(welded, 1usize);
        let mut met = allocated_vec(self.input_vertices, control)?;
        met.resize(self.input_vertices, false);
        let triangles = self.vertex_of.as_chunks::<3>().0;
        for (source, vertices) in triangles.iter().enumerate() {
            if source.is_multiple_of(TASK)
                && let Some(stop) = control.checkpoint()
            {
                return Err(stop);
            }
            if vertices[0] == super::NO_GROUP {
                continue;
            }
            let vertices = vertices.map(|vertex| vertex as usize);
            for (corner, &vertex) in (source * 3..).zip(&vertices) {
                let input = self.indices[corner] as usize;
                let first = self.indices[self.first_corner[vertex] as usize] as usize;
                if input != first && !met[input] {
                    met[input] = true;
                    sizes[root_of(&mut parent, vertex)] += 1;
                }
            }
            if self.slot_of[source] != NOT_KEPT {
                join_components(&mut parent, &mut sizes, vertices[0], vertices[1]);
                join_components(&mut parent, &mut sizes, vertices[1], vertices[2]);
            }
        }
        for vertex in 0..welded {
            root_of(&mut parent, vertex);
        }
        Ok(parent)
    }

    /// One box per component, listed in the order of the root's input vertex.
    pub(super) fn bounds(&self, control: &GeometryControl) -> Result<Vec<Bounds>, GeometryStop> {
        let roots = self.roots(control)?;
        let root = |slot: usize| roots[self.vertex_of[self.sources[slot] as usize * 3] as usize];
        // Neighbouring triangles mostly share a component: merge stretches, then the stretches.
        let stretches: Vec<(usize, Bounds)> = self
            .facet_bounds
            .par_chunks(TASK)
            .enumerate()
            .flat_map_iter(|(task, bounds)| {
                let mut stretches: Vec<(usize, Bounds)> = Vec::new();
                for (slot, &bounds) in (task * TASK..).zip(bounds) {
                    let root = root(slot);
                    match stretches.last_mut() {
                        Some(last) if last.0 == root => last.1 = merged(last.1, bounds),
                        _ => stretches.push((root, bounds)),
                    }
                }
                stretches
            })
            .collect();
        let mut place = allocated_vec(roots.len(), control)?;
        place.resize(roots.len(), usize::MAX);
        let mut components: Vec<(u32, Bounds)> = Vec::new();
        for (root, bounds) in stretches {
            if place[root] == usize::MAX {
                place[root] = components.len();
                let input = self.indices[self.first_corner[root] as usize];
                components.push((input, bounds));
            } else {
                let found = &mut components[place[root]].1;
                *found = merged(*found, bounds);
            }
        }
        components.sort_unstable_by_key(|&(input, _)| input);
        control.charge_operations(self.sources.len() as u64)?;
        let mut bounds = allocated_vec(components.len(), control)?;
        bounds.extend(components.into_iter().map(|(_, bounds)| bounds));
        Ok(bounds)
    }
}

#[cfg(test)]
mod tests;
