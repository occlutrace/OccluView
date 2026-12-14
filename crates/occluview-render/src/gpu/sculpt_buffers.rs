//! Sculpt buffer writes: incremental application of a [`SculptTopologyDelta`] and
//! full vertex, index and wireframe replacement, with growth of the device
//! buffers behind them.
//!
//! A delta carries appended and moved vertices, rewired faces and the live index
//! count. `GpuMesh` validates it against the live buffer counts before any bytes
//! move, and a stale, unsorted or out-of-range delta is rejected. The delta types
//! are the input contract and are re-exported by `gpu` beside `GpuMesh`.

use std::mem::size_of;

use occluview_core::Vertex;

use super::{wireframe_indices_for_triangle_mesh, GpuMesh};

/// Rewired index triple for one face in a sculpt delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SculptFaceUpdate {
    /// Dense triangle slot in the live index prefix.
    pub triangle: u32,
    /// Vertex indices for the face, in triangle order.
    pub indices: [u32; 3],
}

/// Moved position for one existing vertex in a sculpt delta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptVertexUpdate {
    /// Index into the pre-delta vertex array.
    pub vertex: u32,
    /// New vertex attributes, in mesh coordinates.
    pub value: Vertex,
}

/// Local geometry changes for one sculpt topology publication.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SculptTopologyDelta {
    /// Vertex count the GPU buffer held before the delta; a mismatch with the
    /// live count rejects the delta.
    pub base_vertex_count: usize,
    /// Vertices appended directly after the base range.
    pub appended_vertices: Vec<Vertex>,
    /// Moved vertices already present in the base range, strictly ascending by
    /// index; unsorted or out-of-range indices reject the delta.
    pub updated_vertices: Vec<SculptVertexUpdate>,
    /// Index count the GPU buffer held before the delta; must equal the buffer's
    /// live index count and be a multiple of three.
    pub base_index_count: usize,
    /// Index count after the delta; must be a multiple of three or the delta is
    /// rejected.
    pub live_index_count: usize,
    /// Changed faces, strictly ascending by triangle slot. Every triangle slot
    /// in `base_index_count / 3 .. live_index_count / 3` must be present.
    pub face_updates: Vec<SculptFaceUpdate>,
    /// Faces whose bounds may have moved, for pick-tree refresh.
    pub dirty_triangles: Vec<usize>,
}

/// Counters describing GPU buffer writes for one sculpt update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SculptBufferUpdateStats {
    /// Bytes uploaded to GPU buffers.
    pub bytes_written: u64,
    /// Bytes copied from old buffers when they were reallocated.
    pub bytes_copied: u64,
    /// Number of buffers reallocated during the update.
    pub buffers_grown: u8,
    /// Triangle rows written, including rows collapsed to zero indices.
    pub faces_written: u32,
}

/// Full vertex and index arrays for one triangle mesh plus the wireframe flag.
pub(crate) struct SculptGeometry<'a> {
    pub(crate) vertices: &'a [Vertex],
    pub(crate) indices: &'a [u32],
    pub(crate) draw_wireframe: bool,
}

/// Counts and byte sizes validated against one `SculptTopologyDelta`.
struct SculptDeltaLayout {
    vertex_count: u32,
    live_index_count: u32,
    base_triangles: usize,
    live_triangles: usize,
    draw_index_count: u32,
    vertex_bytes: u64,
    index_bytes: u64,
    wireframe_bytes: u64,
    vertex_copy_bytes: u64,
    index_copy_bytes: u64,
    wireframe_copy_bytes: u64,
    wireframe_index_count: u32,
    has_wireframe_buffer: bool,
}

impl GpuMesh {
    /// Apply `delta` to the current vertex, index and wireframe buffers.
    ///
    /// Returns `None` when `delta` is stale for the live counts, an update is
    /// out of order or out of range, or a buffer cannot grow within the device limit.
    /// `draw_wireframe` requires the entry's wireframe index buffer to exist; when
    /// the buffer exists, every wireframe row touched by the delta is refreshed; a
    /// zero wireframe index count stays zero until a wireframe rebuild.
    pub(crate) fn write_sculpt_delta(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        delta: &SculptTopologyDelta,
        draw_wireframe: bool,
    ) -> Option<SculptBufferUpdateStats> {
        let layout = self.sculpt_delta_layout(delta, draw_wireframe)?;
        let mut stats = self.ensure_sculpt_delta_capacity(device, queue, &layout)?;
        self.upload_sculpt_delta(queue, delta, &layout, &mut stats);
        self.vertex_count = layout.vertex_count;
        self.live_index_count = layout.live_index_count;
        self.index_count = layout.draw_index_count;
        Some(stats)
    }

    /// Validate `delta` and derive buffer sizes; `None` when it cannot be applied.
    fn sculpt_delta_layout(
        &self,
        delta: &SculptTopologyDelta,
        draw_wireframe: bool,
    ) -> Option<SculptDeltaLayout> {
        let base_vertex_count = usize::try_from(self.vertex_count).ok()?;
        let base_index_count = usize::try_from(self.live_index_count).ok()?;
        if delta.base_vertex_count != base_vertex_count
            || delta.base_index_count != base_index_count
            || !delta.live_index_count.is_multiple_of(3)
            || !delta.base_index_count.is_multiple_of(3)
            || (draw_wireframe && self.wireframe_index_buffer.is_none())
        {
            return None;
        }
        let vertex_count = delta
            .base_vertex_count
            .checked_add(delta.appended_vertices.len())?;
        let vertex_count_u32 = u32::try_from(vertex_count).ok()?;
        let live_index_count = u32::try_from(delta.live_index_count).ok()?;
        let base_triangles = delta.base_index_count / 3;
        let live_triangles = delta.live_index_count / 3;
        if !delta_updates_are_ordered_and_in_range(delta, vertex_count, live_triangles)
            || !every_new_triangle_has_an_update(delta, base_triangles, live_triangles)
        {
            return None;
        }
        let draw_indices = usize::try_from(self.index_count)
            .ok()?
            .max(delta.live_index_count);
        let draw_index_count = u32::try_from(draw_indices).ok()?;
        let draw_triangles = draw_indices / 3;
        let vertex_bytes = vertex_count.checked_mul(size_of::<Vertex>())? as u64;
        let index_bytes = draw_indices.checked_mul(size_of::<u32>())? as u64;
        let wireframe_bytes = draw_triangles
            .checked_mul(6)?
            .checked_mul(size_of::<u32>())? as u64;

        Some(SculptDeltaLayout {
            vertex_count: vertex_count_u32,
            live_index_count,
            base_triangles,
            live_triangles,
            draw_index_count,
            vertex_bytes,
            index_bytes,
            wireframe_bytes,
            vertex_copy_bytes: base_vertex_count.checked_mul(size_of::<Vertex>())? as u64,
            index_copy_bytes: usize::try_from(self.index_count).ok()?.checked_mul(4)? as u64,
            wireframe_copy_bytes: usize::try_from(self.wireframe_index_count)
                .ok()?
                .checked_mul(4)? as u64,
            wireframe_index_count: u32::try_from(draw_triangles.checked_mul(6)?).ok()?,
            has_wireframe_buffer: self.wireframe_index_buffer.is_some(),
        })
    }

    /// Grow the vertex, index and wireframe buffers to `layout`, copying the live bytes.
    fn ensure_sculpt_delta_capacity(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &SculptDeltaLayout,
    ) -> Option<SculptBufferUpdateStats> {
        let mut stats = SculptBufferUpdateStats::default();
        let (grown, copied) = self.ensure_vertex_capacity(
            device,
            queue,
            layout.vertex_bytes,
            layout.vertex_copy_bytes,
        )?;
        stats.buffers_grown += grown;
        stats.bytes_copied += copied;
        let (grown, copied) =
            self.ensure_index_capacity(device, queue, layout.index_bytes, layout.index_copy_bytes)?;
        stats.buffers_grown += grown;
        stats.bytes_copied += copied;
        if layout.has_wireframe_buffer {
            let (grown, copied) = self.ensure_wireframe_capacity(
                device,
                queue,
                layout.wireframe_bytes,
                layout.wireframe_copy_bytes,
            )?;
            stats.buffers_grown += grown;
            stats.bytes_copied += copied;
        }
        Some(stats)
    }

    /// Write appended vertices, moved vertices, changed faces, their wireframe rows and,
    /// when shrinking, the degenerate tail.
    fn upload_sculpt_delta(
        &mut self,
        queue: &wgpu::Queue,
        delta: &SculptTopologyDelta,
        layout: &SculptDeltaLayout,
        stats: &mut SculptBufferUpdateStats,
    ) {
        if !delta.appended_vertices.is_empty() {
            queue.write_buffer(
                &self.vertex_buffer,
                layout.vertex_copy_bytes,
                bytemuck::cast_slice(&delta.appended_vertices),
            );
            stats.bytes_written += layout.vertex_bytes - layout.vertex_copy_bytes;
        }
        stats.bytes_written +=
            write_vertex_updates(queue, &self.vertex_buffer, &delta.updated_vertices);
        stats.bytes_written += write_face_updates(queue, &self.index_buffer, &delta.face_updates);
        if layout.live_triangles < layout.base_triangles {
            stats.bytes_written += write_degenerate_faces(
                queue,
                &self.index_buffer,
                layout.live_triangles,
                layout.base_triangles - layout.live_triangles,
            );
        }
        stats.faces_written = u32::try_from(delta.face_updates.len())
            .unwrap_or(u32::MAX)
            .saturating_add(
                u32::try_from(layout.base_triangles.saturating_sub(layout.live_triangles))
                    .unwrap_or(u32::MAX),
            );
        let wireframe_tracked = self.wireframe_index_count > 0;
        if let Some(buffer) = self.wireframe_index_buffer.as_ref() {
            stats.bytes_written += write_wireframe_updates(queue, buffer, &delta.face_updates);
            if layout.live_triangles < layout.base_triangles {
                stats.bytes_written += write_degenerate_wireframe_faces(
                    queue,
                    buffer,
                    layout.live_triangles,
                    layout.base_triangles - layout.live_triangles,
                );
            }
            if wireframe_tracked {
                self.wireframe_index_count = layout.wireframe_index_count;
            }
        }
    }

    /// Replace the full vertex and index buffers from a published sculpt pose and,
    /// when `draw_wireframe` is set, rebuild the wireframe indices.
    ///
    /// Without `draw_wireframe` the wireframe index count is reset to 0 while the
    /// buffer is kept, so the entry reports no wireframe indices until a rebuild.
    ///
    /// Returns `None` without modifying the existing buffers or counts when
    /// `draw_wireframe` is set without a wireframe index buffer, when the indices
    /// are empty, not a multiple of three or out of range, or when a buffer cannot
    /// grow within the device limit.
    pub(crate) fn write_sculpt_geometry(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        geometry: SculptGeometry<'_>,
    ) -> Option<SculptBufferUpdateStats> {
        let SculptGeometry {
            vertices,
            indices,
            draw_wireframe,
        } = geometry;
        if indices.is_empty()
            || !indices.len().is_multiple_of(3)
            || indices
                .iter()
                .any(|&index| index as usize >= vertices.len())
        {
            return None;
        }
        if draw_wireframe && self.wireframe_index_buffer.is_none() {
            return None;
        }
        let vertex_count = u32::try_from(vertices.len()).ok()?;
        let index_count = u32::try_from(indices.len()).ok()?;
        let vertex_bytes = vertices.len().checked_mul(size_of::<Vertex>())? as u64;
        let index_bytes = indices.len().checked_mul(4)? as u64;
        let wireframe_indices =
            draw_wireframe.then(|| wireframe_indices_for_triangle_mesh(indices));
        let wireframe_bytes = match wireframe_indices.as_ref() {
            Some(wire) => u64::try_from(wire.len().checked_mul(4)?).ok()?,
            None => 0,
        };
        let wireframe_index_count = match wireframe_indices.as_ref() {
            Some(wire) => u32::try_from(wire.len()).ok()?,
            None => 0,
        };
        let max_buffer_size = device.limits().max_buffer_size;
        for (current, required) in [
            (self.vertex_capacity_bytes, vertex_bytes),
            (self.index_capacity_bytes, index_bytes),
            (self.wireframe_index_capacity_bytes, wireframe_bytes),
        ] {
            if required > current && grown_capacity(current, required)? > max_buffer_size {
                return None;
            }
        }
        let mut stats = SculptBufferUpdateStats::default();
        let (grown, copied) = self.ensure_vertex_capacity(device, queue, vertex_bytes, 0)?;
        stats.buffers_grown += grown;
        stats.bytes_copied += copied;
        let (grown, copied) = self.ensure_index_capacity(device, queue, index_bytes, 0)?;
        stats.buffers_grown += grown;
        stats.bytes_copied += copied;
        if let Some(wireframe_indices) = wireframe_indices.as_ref() {
            let (grown, copied) =
                self.ensure_wireframe_capacity(device, queue, wireframe_bytes, 0)?;
            stats.buffers_grown += grown;
            stats.bytes_copied += copied;
            let buffer = self.wireframe_index_buffer.as_ref()?;
            if !wireframe_indices.is_empty() {
                queue.write_buffer(buffer, 0, bytemuck::cast_slice(wireframe_indices));
                stats.bytes_written += wireframe_bytes;
            }
            self.wireframe_index_count = wireframe_index_count;
        } else {
            self.wireframe_index_count = 0;
        }
        queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(vertices));
        stats.bytes_written += vertex_bytes;
        queue.write_buffer(&self.index_buffer, 0, bytemuck::cast_slice(indices));
        stats.bytes_written += index_bytes;
        stats.faces_written = u32::try_from(indices.len() / 3).unwrap_or(u32::MAX);
        self.vertex_count = vertex_count;
        self.live_index_count = index_count;
        self.index_count = index_count;
        Some(stats)
    }

    fn ensure_vertex_capacity(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        required_bytes: u64,
        copy_bytes: u64,
    ) -> Option<(u8, u64)> {
        if required_bytes <= self.vertex_capacity_bytes {
            return Some((0, 0));
        }
        let copied = ensure_capacity(
            device,
            queue,
            &mut self.vertex_buffer,
            &mut self.vertex_capacity_bytes,
            required_bytes,
            copy_bytes,
            "occluview vertex buffer",
            wgpu::BufferUsages::VERTEX,
        )?;
        Some((1, copied))
    }

    fn ensure_index_capacity(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        required_bytes: u64,
        copy_bytes: u64,
    ) -> Option<(u8, u64)> {
        if required_bytes <= self.index_capacity_bytes {
            return Some((0, 0));
        }
        let copied = ensure_capacity(
            device,
            queue,
            &mut self.index_buffer,
            &mut self.index_capacity_bytes,
            required_bytes,
            copy_bytes,
            "occluview index buffer",
            wgpu::BufferUsages::INDEX,
        )?;
        Some((1, copied))
    }

    fn ensure_wireframe_capacity(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        required_bytes: u64,
        copy_bytes: u64,
    ) -> Option<(u8, u64)> {
        let buffer = self.wireframe_index_buffer.as_mut()?;
        if required_bytes <= self.wireframe_index_capacity_bytes {
            return Some((0, 0));
        }
        let copied = ensure_capacity(
            device,
            queue,
            buffer,
            &mut self.wireframe_index_capacity_bytes,
            required_bytes,
            copy_bytes,
            "occluview wireframe index buffer",
            wgpu::BufferUsages::INDEX,
        )?;
        Some((1, copied))
    }
}

/// `updated_vertices` strictly ascending and inside the base range; `face_updates`
/// strictly ascending, inside the live triangles and indexing vertices below `vertex_count`.
fn delta_updates_are_ordered_and_in_range(
    delta: &SculptTopologyDelta,
    vertex_count: usize,
    live_triangles: usize,
) -> bool {
    delta.updated_vertices.windows(2).all(|pair| pair[0].vertex < pair[1].vertex)
        && delta
            .updated_vertices
            .iter()
            .all(|update| (update.vertex as usize) < delta.base_vertex_count)
        && delta.face_updates.windows(2).all(|pair| pair[0].triangle < pair[1].triangle)
        && delta.face_updates.iter().all(|update| {
            (update.triangle as usize) < live_triangles
                && update.indices.iter().all(|&index| (index as usize) < vertex_count)
        })
}

/// Every triangle slot in `base_index_count / 3 .. live_index_count / 3` carries
/// an update; `face_updates` must be strictly ascending.
fn every_new_triangle_has_an_update(
    delta: &SculptTopologyDelta,
    base_triangles: usize,
    live_triangles: usize,
) -> bool {
    (base_triangles..live_triangles).all(|triangle| {
        delta
            .face_updates
            .binary_search_by_key(&(triangle as u32), |update| update.triangle)
            .is_ok()
    })
}

/// Smallest doubled capacity of at least `required_bytes`, or `None` on overflow.
fn grown_capacity(current_capacity: u64, required_bytes: u64) -> Option<u64> {
    let mut capacity = current_capacity.max(4);
    while capacity < required_bytes {
        capacity = capacity.checked_mul(2)?;
    }
    Some(capacity)
}

/// Double capacity until `required_bytes` fits, copy up to `copy_bytes`, and refuse
/// sizes above the device limit.
#[allow(clippy::too_many_arguments)]
fn grow_buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source: &wgpu::Buffer,
    current_capacity: u64,
    required_bytes: u64,
    copy_bytes: u64,
    label: &'static str,
    usage: wgpu::BufferUsages,
) -> Option<(wgpu::Buffer, u64, u64)> {
    let capacity = grown_capacity(current_capacity, required_bytes)?;
    if capacity > device.limits().max_buffer_size {
        return None;
    }
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: capacity,
        usage: usage | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let copied = copy_bytes.min(current_capacity);
    if copied > 0 {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("occluview sculpt buffer growth"),
        });
        encoder.copy_buffer_to_buffer(source, 0, &buffer, 0, copied);
        queue.submit(Some(encoder.finish()));
    }
    Some((buffer, capacity, copied))
}

/// Grow `buffer` and `capacity_bytes` to hold `required_bytes`, copying live bytes.
#[allow(clippy::too_many_arguments)]
fn ensure_capacity(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &mut wgpu::Buffer,
    capacity_bytes: &mut u64,
    required_bytes: u64,
    copy_bytes: u64,
    label: &'static str,
    usage: wgpu::BufferUsages,
) -> Option<u64> {
    let (grown, capacity, copied) = grow_buffer(
        device,
        queue,
        buffer,
        *capacity_bytes,
        required_bytes,
        copy_bytes,
        label,
        usage,
    )?;
    *buffer = grown;
    *capacity_bytes = capacity;
    Some(copied)
}

fn write_face_updates(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    updates: &[SculptFaceUpdate],
) -> u64 {
    let mut bytes_written = 0u64;
    let mut start = 0;
    while start < updates.len() {
        let mut end = start + 1;
        while end < updates.len() && updates[end].triangle == updates[end - 1].triangle + 1 {
            end += 1;
        }
        let faces: Vec<_> = updates[start..end]
            .iter()
            .map(|update| update.indices)
            .collect();
        queue.write_buffer(
            buffer,
            u64::from(updates[start].triangle) * 3 * size_of::<u32>() as u64,
            bytemuck::cast_slice(&faces),
        );
        bytes_written += faces.len() as u64 * 3 * size_of::<u32>() as u64;
        start = end;
    }
    bytes_written
}

fn write_vertex_updates(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    updates: &[SculptVertexUpdate],
) -> u64 {
    let mut bytes_written = 0u64;
    let mut start = 0;
    while start < updates.len() {
        let mut end = start + 1;
        while end < updates.len() && updates[end].vertex == updates[end - 1].vertex + 1 {
            end += 1;
        }
        let values: Vec<_> = updates[start..end]
            .iter()
            .map(|update| update.value)
            .collect();
        queue.write_buffer(
            buffer,
            u64::from(updates[start].vertex) * size_of::<Vertex>() as u64,
            bytemuck::cast_slice(&values),
        );
        bytes_written += values.len() as u64 * size_of::<Vertex>() as u64;
        start = end;
    }
    bytes_written
}

fn write_degenerate_faces(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    first_triangle: usize,
    triangle_count: usize,
) -> u64 {
    if triangle_count == 0 {
        return 0;
    }
    let indices = vec![0u32; triangle_count * 3];
    queue.write_buffer(
        buffer,
        (first_triangle * 3 * size_of::<u32>()) as u64,
        bytemuck::cast_slice(&indices),
    );
    indices.len() as u64 * size_of::<u32>() as u64
}

fn write_wireframe_updates(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    updates: &[SculptFaceUpdate],
) -> u64 {
    let mut bytes_written = 0u64;
    let mut start = 0;
    while start < updates.len() {
        let mut end = start + 1;
        while end < updates.len() && updates[end].triangle == updates[end - 1].triangle + 1 {
            end += 1;
        }
        let lines: Vec<[u32; 6]> = updates[start..end]
            .iter()
            .map(|update| {
                let [a, b, c] = update.indices;
                [a, b, b, c, c, a]
            })
            .collect();
        queue.write_buffer(
            buffer,
            u64::from(updates[start].triangle) * 6 * size_of::<u32>() as u64,
            bytemuck::cast_slice(&lines),
        );
        bytes_written += lines.len() as u64 * 6 * size_of::<u32>() as u64;
        start = end;
    }
    bytes_written
}

fn write_degenerate_wireframe_faces(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    first_triangle: usize,
    triangle_count: usize,
) -> u64 {
    if triangle_count == 0 {
        return 0;
    }
    let indices = vec![0u32; triangle_count * 6];
    queue.write_buffer(
        buffer,
        (first_triangle * 6 * size_of::<u32>()) as u64,
        bytemuck::cast_slice(&indices),
    );
    indices.len() as u64 * size_of::<u32>() as u64
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use glam::Vec3;
    use occluview_core::{test_support::render_triangle_mesh, Vertex};

    use super::*;

    #[test]
    fn a_rejected_wireframe_geometry_write_keeps_the_existing_buffers() {
        let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
        let offscreen = pollster::block_on(crate::Offscreen::new()).expect("a fallback adapter");
        let device = offscreen.renderer().device();
        let queue = offscreen.renderer().queue();
        let mesh = render_triangle_mesh().expect("valid triangle mesh");
        let mut gpu_mesh = GpuMesh::upload(device, queue, &mesh);
        let vertex_capacity = gpu_mesh.vertex_capacity_bytes;
        let index_capacity = gpu_mesh.index_capacity_bytes;
        let vertices = vec![Vertex::at(Vec3::ZERO); 4];
        let outcome = gpu_mesh.write_sculpt_geometry(
            device,
            queue,
            SculptGeometry {
                vertices: &vertices,
                indices: &[0u32, 1, 2],
                draw_wireframe: true,
            },
        );
        assert!(outcome.is_none());
        assert_eq!(gpu_mesh.vertex_capacity_bytes, vertex_capacity);
        assert_eq!(gpu_mesh.index_capacity_bytes, index_capacity);
        assert_eq!(gpu_mesh.vertex_count, 3);
        assert_eq!(gpu_mesh.live_index_count, 3);
    }
}
