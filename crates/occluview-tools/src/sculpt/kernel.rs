//! Adapter between the app's sculpt contract and `occluview-sculpt`.

use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DVec3, Vec2};

use occluview_core::Vertex;
use occluview_mesh_edit::{EditVertex, MeshEditBuffers, MeshEditError, MeshTopology};
use occluview_render::{SculptFaceUpdate, SculptTopologyDelta, SculptVertexUpdate};
use occluview_sculpt::{
    BrushMode as KernelMode, BrushStep, SculptRayConstraints, SculptSession, TipStamp,
};

use crate::sculpt::tool::SculptTip;
use crate::ui::palette::{RGBA_ALPHA_INDEX, RGBA_CHANNELS};

/// Number of components in a 3D vector.
const VECTOR3_COMPONENTS: usize = 3;

/// Number of vertex indices in one triangle.
const TRIANGLE_VERTICES: usize = 3;

/// Brush behavior applied by one sculpt dab.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BrushMode {
    /// Smooth the surface without adding or removing volume.
    Smooth,
    /// Deposit material along the brush normal.
    Add,
    /// Erode material along the brush normal.
    Remove,
    /// Relax vertices toward their neighbors.
    Relax,
}

/// One pointer sample in the sculpt layer's local millimeter space.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushRayStep {
    /// Ray origin in the layer's local millimeter space.
    pub origin: [f32; VECTOR3_COMPONENTS],
    /// Ray direction in local space.
    pub direction: [f32; VECTOR3_COMPONENTS],
    /// Start of the accepted ray range in millimeters.
    pub near_mm: f32,
    /// End of the accepted ray range in millimeters.
    pub far_mm: f32,
    /// Optional clip plane `[a, b, c, d]` that restricts the dab.
    pub clip_plane: Option<[f64; RGBA_CHANNELS]>,
    /// Brush radius in millimeters.
    pub radius_mm: f32,
    /// Brush strength passed to the kernel.
    pub strength: f32,
    /// Brush behavior for this sample.
    pub mode: BrushMode,
    /// Tip shape used for the dab.
    pub tip: SculptTip,
    /// Optional axis for directional tips.
    pub axis: Option<[f32; VECTOR3_COMPONENTS]>,
    /// Whether the pointer is held without travel.
    pub hold: bool,
    /// Whether boundary vertices are protected from the dab.
    pub preserve_skirt: bool,
    /// Time of the pointer input in milliseconds, on any clock that runs through a stroke.
    pub at_ms: f64,
}

/// A prepared freeform-sculpting session over one mesh.
pub struct BrushSession {
    kernel: SculptSession,
    vertices: Vec<EditVertex>,
    indices: Vec<u32>,
    stroke_open: bool,
}

struct KernelStep {
    touched: Vec<u32>,
    added: Vec<(u32, u32, u32)>,
    dirty: Vec<usize>,
    topology_changed: bool,
    base_vertex_count: usize,
    base_index_count: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::sculpt) struct BrushStrokeOutcome {
    pub(in crate::sculpt) touched_vertices: Vec<usize>,
    pub(in crate::sculpt) dirty_triangles: Vec<usize>,
    pub(in crate::sculpt) topology_delta: Option<SculptTopologyDelta>,
}

impl BrushStrokeOutcome {
    #[must_use]
    pub(in crate::sculpt) fn topology_changed(&self) -> bool {
        self.topology_delta.is_some()
    }
}

impl BrushSession {
    /// Prepare a session over `mesh`, rejecting invalid topology, indices, positions, or capacity.
    ///
    /// # Errors
    ///
    /// Returns [`MeshEditError::MalformedMesh`] when `mesh` is not a triangle mesh,
    /// contains incomplete triangles or out-of-range vertex indices, or the sculpt
    /// session rejects the input.
    pub fn prepare(mesh: &MeshEditBuffers) -> Result<Self, MeshEditError> {
        if mesh.topology != MeshTopology::TriangleMesh {
            return Err(MeshEditError::MalformedMesh {
                reason: "sculpt requires a triangle mesh, not a point cloud".to_string(),
            });
        }
        if mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(TRIANGLE_VERTICES) {
            return Err(MeshEditError::MalformedMesh {
                reason: format!(
                    "sculpt requires whole triangles, found {} indices",
                    mesh.indices.len()
                ),
            });
        }
        let vertex_count = mesh.vertices.len();
        if let Some(&index) = mesh
            .indices
            .iter()
            .find(|&&index| index as usize >= vertex_count)
        {
            return Err(MeshEditError::MalformedMesh {
                reason: format!(
                    "triangle index {index} addresses past the {vertex_count} vertices"
                ),
            });
        }
        let mut positions = Vec::with_capacity(vertex_count * VECTOR3_COMPONENTS);
        for vertex in &mesh.vertices {
            positions.extend_from_slice(&vertex.position);
        }
        let mut kernel = SculptSession::new(positions, mesh.indices.clone()).map_err(|error| {
            MeshEditError::MalformedMesh {
                reason: error.to_string(),
            }
        })?;
        kernel.prepare_wall_probe();
        kernel.keep_attribute_seams(|left, right| {
            let (left, right) = (
                &mesh.vertices[left as usize],
                &mesh.vertices[right as usize],
            );
            Vec2::from_array(left.uv) == Vec2::from_array(right.uv) && left.color == right.color
        });
        Ok(Self {
            kernel,
            vertices: mesh.vertices.clone(),
            indices: mesh.indices.clone(),
            stroke_open: false,
        })
    }

    /// Keep every existing edge for the whole session; see [`SculptSession::keep_edges`].
    pub(in crate::sculpt) fn keep_edges(&mut self) {
        self.kernel.keep_edges();
    }

    /// Break the swept pointer path, keeping the stroke and undo record open.
    pub(in crate::sculpt) fn break_ray_path(&mut self) {
        self.kernel.break_stroke_path();
    }

    /// Warm the local opposite-wall reserve around an idle hover point.
    pub(in crate::sculpt) fn prime_wall_region(
        &mut self,
        center: DVec3,
        radius_mm: f64,
        budget: usize,
    ) -> usize {
        self.kernel.prime_wall_region(center, radius_mm, budget)
    }

    /// Cancellable ray step; `None` means discard the session and publish no outcome.
    pub(in crate::sculpt) fn apply_ray_step_cancellable(
        &mut self,
        step: &BrushRayStep,
        elapsed_ms: f64,
        cancel: &AtomicBool,
    ) -> Option<BrushStrokeOutcome> {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let outcome = self.apply_ray(step, elapsed_ms, cancel)?;
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        Some(outcome)
    }

    pub(in crate::sculpt) fn vertices(&self) -> &[EditVertex] {
        &self.vertices
    }

    pub(in crate::sculpt) fn indices(&self) -> &[u32] {
        &self.indices
    }

    /// Seal the current stroke, so the next dab opens a new one.
    pub(in crate::sculpt) fn finish_stroke(&mut self) {
        if self.stroke_open {
            // App history keeps whole-scene snapshots, so no record is built.
            self.kernel.discard_stroke();
            self.stroke_open = false;
        }
    }

    fn apply_ray(
        &mut self,
        step: &BrushRayStep,
        elapsed_ms: f64,
        cancel: &AtomicBool,
    ) -> Option<BrushStrokeOutcome> {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if !self.stroke_open {
            self.kernel.start_stroke();
            self.stroke_open = true;
        }
        let base_vertex_count = self.vertices.len();
        let base_index_count = self.indices.len();
        let clips = step.clip_plane.iter().copied().collect::<Vec<_>>();
        self.kernel.set_brush_tip(kernel_tip(step.tip));
        self.kernel.set_dab_elapsed_ms(elapsed_ms);
        self.kernel.set_preserve_skirt(step.preserve_skirt);
        self.kernel.set_dab_axis(kernel_axis(step.axis));
        let origin = DVec3::new(
            f64::from(step.origin[0]),
            f64::from(step.origin[1]),
            f64::from(step.origin[2]),
        );
        let direction = DVec3::new(
            f64::from(step.direction[0]),
            f64::from(step.direction[1]),
            f64::from(step.direction[2]),
        );
        let constraints = SculptRayConstraints {
            near: f64::from(step.near_mm),
            far: f64::from(step.far_mm),
            clip_planes: &clips,
        };
        let result = self.kernel.dab_at_ray_visible_cancellable(
            BrushStep {
                origin,
                dir: direction,
                radius: f64::from(step.radius_mm),
                strength: f64::from(step.strength),
                mode: kernel_mode(step.mode),
                hold: step.hold,
            },
            constraints,
            cancel,
        )?;
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let applied = result.applied;
        let added = if applied {
            self.kernel.dab_added_parents().to_vec()
        } else {
            Vec::new()
        };
        let dirty = if applied {
            self.kernel
                .dab_dirty_triangles()
                .iter()
                .map(|&face| face as usize)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        Some(self.finish_kernel_step(KernelStep {
            touched: result.moved,
            added,
            dirty,
            topology_changed: applied && !result.topo.is_empty(),
            base_vertex_count,
            base_index_count,
        }))
    }

    fn finish_kernel_step(&mut self, rows: KernelStep) -> BrushStrokeOutcome {
        let KernelStep {
            touched,
            added,
            dirty,
            topology_changed,
            base_vertex_count,
            base_index_count,
        } = rows;
        self.sync_mirror(&touched, &added);
        let topology_delta = topology_changed.then(|| {
            let face_updates = self.sync_indices(base_index_count, &dirty);
            let mut updated_vertices = touched
                .iter()
                .copied()
                .filter(|&vertex| (vertex as usize) < base_vertex_count)
                .filter_map(|vertex| {
                    self.vertices
                        .get(vertex as usize)
                        .copied()
                        .map(|value| SculptVertexUpdate {
                            vertex,
                            value: vertex_from_edit_vertex(value),
                        })
                })
                .collect::<Vec<_>>();
            updated_vertices.sort_unstable_by_key(|update| update.vertex);
            updated_vertices.dedup_by_key(|update| update.vertex);
            SculptTopologyDelta {
                base_vertex_count,
                appended_vertices: self.vertices[base_vertex_count..]
                    .iter()
                    .copied()
                    .map(vertex_from_edit_vertex)
                    .collect(),
                updated_vertices,
                base_index_count,
                live_index_count: self.indices.len(),
                face_updates,
                dirty_triangles: dirty.clone(),
            }
        });
        BrushStrokeOutcome {
            touched_vertices: touched.iter().map(|&vertex| vertex as usize).collect(),
            dirty_triangles: dirty,
            topology_delta,
        }
    }

    fn sync_mirror(&mut self, touched: &[u32], added: &[(u32, u32, u32)]) {
        let live = &self.kernel.verts;
        let normals = self.kernel.normals();
        for &vertex in touched {
            let Some(row) = self.vertices.get_mut(vertex as usize) else {
                continue;
            };
            let offset = vertex as usize * VECTOR3_COMPONENTS;
            let (Some(position), Some(normal)) = (
                live.get(offset..offset + VECTOR3_COMPONENTS),
                normals.get(offset..offset + VECTOR3_COMPONENTS),
            ) else {
                continue;
            };
            row.position = [position[0], position[1], position[2]];
            row.normal = [normal[0], normal[1], normal[2]];
        }
        if added.is_empty() {
            return;
        }
        for &(child, parent_a, parent_b) in added {
            let mut row = blend_parents(
                self.vertices.get(parent_a as usize),
                self.vertices.get(parent_b as usize),
            );
            let offset = child as usize * VECTOR3_COMPONENTS;
            if let (Some(position), Some(normal)) = (
                live.get(offset..offset + VECTOR3_COMPONENTS),
                normals.get(offset..offset + VECTOR3_COMPONENTS),
            ) {
                row.position = [position[0], position[1], position[2]];
                row.normal = [normal[0], normal[1], normal[2]];
            }
            if child as usize == self.vertices.len() {
                self.vertices.push(row);
            } else if let Some(slot) = self.vertices.get_mut(child as usize) {
                *slot = row;
            }
        }
    }

    fn sync_indices(&mut self, base_index_count: usize, dirty: &[usize]) -> Vec<SculptFaceUpdate> {
        let faces = self.kernel.faces();
        let previous_triangles = base_index_count / TRIANGLE_VERTICES;
        let live_triangles = faces.len() / TRIANGLE_VERTICES;
        if self.indices.len() > faces.len() {
            self.indices.truncate(faces.len());
        } else if self.indices.len() < faces.len() {
            let start = self.indices.len();
            self.indices.extend_from_slice(&faces[start..]);
        }
        let mut changed: Vec<usize> = dirty
            .iter()
            .copied()
            .filter(|&triangle| triangle < live_triangles)
            .collect();
        changed.extend(previous_triangles.min(live_triangles)..live_triangles);
        changed.sort_unstable();
        changed.dedup();
        let mut updates = Vec::with_capacity(changed.len());
        for triangle in changed {
            let offset = triangle * TRIANGLE_VERTICES;
            let Some(corners) = faces.get(offset..offset + TRIANGLE_VERTICES) else {
                continue;
            };
            let current = &self.indices[offset..offset + TRIANGLE_VERTICES];
            if current != corners || triangle >= previous_triangles {
                self.indices[offset..offset + TRIANGLE_VERTICES].copy_from_slice(corners);
                let Ok(triangle) = u32::try_from(triangle) else {
                    continue;
                };
                updates.push(SculptFaceUpdate {
                    triangle,
                    indices: [corners[0], corners[1], corners[2]],
                });
            }
        }
        updates
    }
}

pub(in crate::sculpt) fn vertex_from_edit_vertex(vertex: EditVertex) -> Vertex {
    Vertex {
        position: vertex.position,
        normal: vertex.normal,
        color: vertex.color,
        uv: vertex.uv,
    }
}

impl occluview_mesh_edit::SculptSessionBuffers for BrushSession {
    fn sculpt_vertices(&self) -> &[EditVertex] {
        &self.vertices
    }

    fn sculpt_indices(&self) -> &[u32] {
        &self.indices
    }
}

fn kernel_mode(mode: BrushMode) -> KernelMode {
    match mode {
        BrushMode::Smooth => KernelMode::Smooth,
        BrushMode::Add => KernelMode::Deposit,
        BrushMode::Remove => KernelMode::Erode,
        BrushMode::Relax => KernelMode::Relax,
    }
}

fn kernel_tip(tip: SculptTip) -> TipStamp {
    TipStamp::from_u32(tip.kernel_stamp()).unwrap_or(TipStamp::Ball)
}

fn kernel_axis(axis: Option<[f32; VECTOR3_COMPONENTS]>) -> Option<DVec3> {
    axis.map(|axis| DVec3::new(f64::from(axis[0]), f64::from(axis[1]), f64::from(axis[2])))
}

fn blend_parents(a: Option<&EditVertex>, b: Option<&EditVertex>) -> EditVertex {
    let (Some(a), Some(b)) = (a, b) else {
        return a
            .or(b)
            .copied()
            .unwrap_or_else(|| EditVertex::at([0.0; VECTOR3_COMPONENTS]));
    };
    EditVertex {
        position: [
            f32::midpoint(a.position[0], b.position[0]),
            f32::midpoint(a.position[1], b.position[1]),
            f32::midpoint(a.position[2], b.position[2]),
        ],
        normal: [0.0; VECTOR3_COMPONENTS],
        color: [
            blend_channel(a.color[0], b.color[0]),
            blend_channel(a.color[1], b.color[1]),
            blend_channel(a.color[2], b.color[2]),
            blend_channel(a.color[RGBA_ALPHA_INDEX], b.color[RGBA_ALPHA_INDEX]),
        ],
        uv: [
            f32::midpoint(a.uv[0], b.uv[0]),
            f32::midpoint(a.uv[1], b.uv[1]),
        ],
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "The midpoint of two u8 values cannot exceed 255, so the narrowing is exact."
)]
fn blend_channel(a: u8, b: u8) -> u8 {
    u16::midpoint(u16::from(a), u16::from(b)) as u8
}

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

#[cfg(test)]
mod tests;
