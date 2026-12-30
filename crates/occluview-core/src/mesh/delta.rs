//! The rows that turn one mesh back into another, so an undo step costs what an edit changed
//! and not a copy of the mesh.

use std::mem::size_of;
use std::sync::{Arc, OnceLock};

use bytemuck::{Pod, bytes_of, cast_slice};
use rayon::prelude::*;

use super::principal_axis::PrincipalFrame;
use super::{Mesh, MeshKind, MeshTexture, SampleUnit, Vertex};
use crate::bbox::Aabb;

/// Rows compared at once; a block that matches costs one `memcmp`.
const BLOCK_ROWS: usize = 1 << 12;

/// Changed rows of one array.
#[derive(Clone, Debug)]
struct Rows<T> {
    /// Row count of the array this restores.
    len: usize,
    /// First row and row count of each changed run, in row order.
    runs: Vec<(u32, u32)>,
    /// The rows of all runs, back to back.
    values: Vec<T>,
}

impl<T: Pod + Send + Sync> Rows<T> {
    /// What turns `from` into `to`, compared bit for bit.
    fn between(from: &[T], to: &[T]) -> Self {
        let common = from.len().min(to.len());
        let blocks: Vec<Vec<(u32, u32)>> = from[..common]
            .par_chunks(BLOCK_ROWS)
            .zip(to[..common].par_chunks(BLOCK_ROWS))
            .enumerate()
            .map(|(block, (old, new))| {
                let mut runs: Vec<(u32, u32)> = Vec::new();
                if cast_slice::<T, u8>(old) == cast_slice::<T, u8>(new) {
                    return runs;
                }
                for (row, (old, new)) in old.iter().zip(new).enumerate() {
                    if bytes_of(old) != bytes_of(new) {
                        push_row(&mut runs, (block * BLOCK_ROWS + row) as u32);
                    }
                }
                runs
            })
            .collect();
        let mut runs = blocks.concat();
        if to.len() > common {
            runs.push((common as u32, (to.len() - common) as u32));
        }
        Self::take(to, runs)
    }

    /// The `runs` of `source`, which restore an array of its length.
    fn take(source: &[T], runs: Vec<(u32, u32)>) -> Self {
        let mut values = Vec::with_capacity(runs.iter().map(|&(_, count)| count as usize).sum());
        for &(first, count) in &runs {
            values.extend_from_slice(&source[first as usize..(first + count) as usize]);
        }
        Self {
            len: source.len(),
            runs,
            values,
        }
    }

    fn apply(&self, from: &[T]) -> Vec<T> {
        let mut out = Vec::with_capacity(self.len);
        out.par_extend(from[..from.len().min(self.len)].par_iter().copied());
        out.resize(self.len, T::zeroed());
        let mut values = self.values.as_slice();
        for &(first, count) in &self.runs {
            let (run, rest) = values.split_at(count as usize);
            out[first as usize..(first + count) as usize].copy_from_slice(run);
            values = rest;
        }
        out
    }

    /// What turns the array [`Self::apply`] makes out of `from` back into `from`.
    fn inverse(&self, from: &[T]) -> Self {
        let mut runs: Vec<(u32, u32)> = self
            .runs
            .iter()
            .filter_map(|&(first, count)| {
                let end = ((first + count) as usize).min(from.len()) as u32;
                (end > first).then(|| (first, end - first))
            })
            .collect();
        if from.len() > self.len {
            runs.push((self.len as u32, (from.len() - self.len) as u32));
        }
        Self::take(from, runs)
    }

    fn keeps(&self, from: &[T]) -> bool {
        self.runs.is_empty() && self.len == from.len()
    }

    fn bytes(&self) -> usize {
        self.runs.capacity() * size_of::<(u32, u32)>() + self.values.capacity() * size_of::<T>()
    }
}

fn push_row(runs: &mut Vec<(u32, u32)>, row: u32) {
    match runs.last_mut() {
        Some((first, count)) if *first + *count == row => *count += 1,
        _ => runs.push((row, 1)),
    }
}

/// Everything of a mesh besides its rows. The caches are shared with the mesh they came from.
#[derive(Clone, Debug)]
struct Header {
    name: Option<String>,
    has_vertex_colors: bool,
    has_uvs: bool,
    uvs_declared: bool,
    kind: MeshKind,
    mm_per_unit: f32,
    texture: Option<MeshTexture>,
    cached_bbox: Arc<OnceLock<Aabb>>,
    cached_principal_frame: Arc<OnceLock<Option<PrincipalFrame>>>,
    topology_id: u64,
    geometry_id: u64,
    sample_unit: SampleUnit,
}

impl Header {
    fn of(mesh: &Mesh) -> Self {
        Self {
            name: mesh.name.clone(),
            has_vertex_colors: mesh.has_vertex_colors,
            has_uvs: mesh.has_uvs,
            uvs_declared: mesh.uvs_declared,
            kind: mesh.kind,
            mm_per_unit: mesh.mm_per_unit,
            texture: mesh.texture.clone(),
            cached_bbox: Arc::clone(&mesh.cached_bbox),
            cached_principal_frame: Arc::clone(&mesh.cached_principal_frame),
            topology_id: mesh.topology_id,
            geometry_id: mesh.geometry_id,
            sample_unit: mesh.sample_unit,
        }
    }
}

/// The difference that restores one mesh from another.
#[derive(Clone, Debug)]
pub struct MeshDelta {
    /// Geometry the difference was taken against.
    from_geometry_id: u64,
    target: Header,
    vertices: Rows<Vertex>,
    indices: Rows<u32>,
}

impl MeshDelta {
    /// The difference which, applied to `from`, gives `to` back bit for bit.
    #[must_use]
    pub fn between(from: &Mesh, to: &Mesh) -> Self {
        Self {
            from_geometry_id: from.geometry_id,
            target: Header::of(to),
            vertices: Rows::between(&from.vertices, &to.vertices),
            indices: Rows::between(&from.indices, &to.indices),
        }
    }

    /// The restored mesh, under the ids it had, and the difference that goes back to `from`.
    /// `None` when `from` is not the geometry this difference was taken against.
    #[must_use]
    pub fn apply(&self, from: &Mesh) -> Option<(Mesh, Self)> {
        if from.geometry_id != self.from_geometry_id {
            return None;
        }
        let vertices = self.vertices.apply(&from.vertices);
        let indices = self.indices.apply(&from.indices);
        let bvh = Arc::new(OnceLock::new());
        // Unchanged triangles keep the tree; its boxes only have to follow the rows back.
        if self.indices.keeps(&from.indices)
            && let Some(previous) = from.bvh.get()
        {
            let mut refit = previous.clone();
            refit.refit(&vertices, &indices);
            drop(bvh.set(refit));
        }
        let target = self.target.clone();
        let mesh = Mesh {
            name: target.name,
            vertices,
            indices,
            has_vertex_colors: target.has_vertex_colors,
            has_uvs: target.has_uvs,
            uvs_declared: target.uvs_declared,
            kind: target.kind,
            mm_per_unit: target.mm_per_unit,
            texture: target.texture,
            cached_bbox: target.cached_bbox,
            cached_principal_frame: target.cached_principal_frame,
            topology_id: target.topology_id,
            geometry_id: target.geometry_id,
            sample_unit: target.sample_unit,
            bvh,
        };
        let inverse = Self {
            from_geometry_id: mesh.geometry_id,
            target: Header::of(from),
            vertices: self.vertices.inverse(&from.vertices),
            indices: self.indices.inverse(&from.indices),
        };
        Some((mesh, inverse))
    }

    /// Bytes of the changed rows. The texture is shared with the mesh and not counted.
    #[must_use]
    pub fn bytes(&self) -> usize {
        size_of::<Self>() + self.vertices.bytes() + self.indices.bytes()
    }

    /// The texture the restored mesh will hold, if any.
    #[must_use]
    pub fn texture(&self) -> Option<&MeshTexture> {
        self.target.texture.as_ref()
    }
}

#[cfg(test)]
mod tests;
