use eframe::egui;
use glam::Vec3;
use occluview_core::{Camera, Scene, SceneMesh, SceneMeshId, ScenePickHit};
use occluview_mesh_edit::FaceSelection;

use super::selection_geometry::{triangle_intersects_polygon, ScreenPoint};
#[cfg(test)]
use super::selection_geometry::point_in_polygon_pts;

/// Region selection request for a lasso or marquee outline. A triangle is
/// marked when its screen footprint intersects the outline. With
/// `through_mesh` false it must also face the camera; `unmark` clears instead.
#[derive(Clone, Debug)]
pub(crate) struct ScreenPolygonSelectionRequest<'a> {
    pub(crate) viewport_rect: egui::Rect,
    pub(crate) polygon_px: &'a [egui::Pos2],
    pub(crate) unmark: bool,
    pub(crate) through_mesh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FaceSelectionState {
    layer_id: SceneMeshId,
    selected_faces: Vec<bool>,
    /// Number of true entries in `selected_faces`, kept in step by every write.
    selected_count: usize,
}

impl FaceSelectionState {
    pub(super) fn empty_for_layer(layer_id: SceneMeshId, triangle_count: usize) -> Option<Self> {
        if triangle_count == 0 {
            return None;
        }
        Some(Self {
            layer_id,
            selected_faces: vec![false; triangle_count],
            selected_count: 0,
        })
    }

    /// Click selection, dental CAD convention: a click marks the face
    /// (accumulates into the highlight); with `unmark` (Shift) it un-marks
    /// instead.
    pub(super) fn select_scene_hit(
        &mut self,
        scene: &Scene,
        hit: ScenePickHit,
        unmark: bool,
    ) -> Option<()> {
        let entry = scene.meshes().get(hit.layer_index)?;
        if entry.id() != self.layer_id
            || hit.layer_id != self.layer_id
            || !entry.visible
            || entry.mesh.is_point_cloud()
        {
            return None;
        }
        if entry.mesh.triangle_count() != self.selected_faces.len() {
            return None;
        }
        self.mark_face(hit.triangle_index, !unmark)
    }

    /// Mark (or un-mark with Shift) the whole connected component under the
    /// cursor. Same guards as `select_scene_hit`.
    pub(super) fn select_component_hit(
        &mut self,
        scene: &Scene,
        hit: ScenePickHit,
        unmark: bool,
    ) -> Option<()> {
        let entry = scene.meshes().get(hit.layer_index)?;
        if entry.id() != self.layer_id
            || hit.layer_id != self.layer_id
            || !entry.visible
            || entry.mesh.is_point_cloud()
        {
            return None;
        }
        if entry.mesh.triangle_count() != self.selected_faces.len() {
            return None;
        }
        let component = component_triangles(entry, hit.triangle_index)?;
        let mark = !unmark;
        for &triangle in &component {
            self.write_face(triangle, mark);
        }
        Some(())
    }

    pub(crate) fn selected_count(&self) -> usize {
        self.selected_count
    }

    /// Set one face and update the running count. False when the index is out
    /// of range or the face already has that value.
    fn write_face(&mut self, triangle_index: usize, selected: bool) -> bool {
        let Some(slot) = self.selected_faces.get_mut(triangle_index) else {
            return false;
        };
        if *slot == selected {
            return false;
        }
        *slot = selected;
        if selected {
            self.selected_count += 1;
        } else {
            self.selected_count -= 1;
        }
        true
    }

    pub(crate) fn triangle_count(&self) -> usize {
        self.selected_faces.len()
    }

    pub(super) fn clear_selection(&mut self) -> bool {
        let had_selection = self.selected_count > 0;
        self.selected_faces.fill(false);
        self.selected_count = 0;
        had_selection
    }

    pub(super) fn select_all(&mut self) -> bool {
        let needs_change = self.selected_count < self.selected_faces.len();
        self.selected_faces.fill(true);
        self.selected_count = self.selected_faces.len();
        needs_change
    }

    pub(super) fn invert_selection(&mut self) -> bool {
        if self.selected_faces.is_empty() {
            return false;
        }
        self.selected_count = self.selected_faces.len() - self.selected_count;
        for selected in &mut self.selected_faces {
            *selected = !*selected;
        }
        true
    }

    /// Region selection from a lasso or marquee polygon. A triangle is marked
    /// when its screen footprint intersects the outline; surface mode also
    /// needs it to face the camera. Outlines accumulate; `unmark` clears.
    pub(super) fn select_screen_polygon(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        request: ScreenPolygonSelectionRequest<'_>,
    ) -> Option<bool> {
        let entry = scene
            .meshes()
            .iter()
            .find(|entry| entry.id() == self.layer_id)?;
        if !entry.visible || entry.mesh.is_point_cloud() {
            return None;
        }
        if entry.mesh.triangle_count() != self.selected_faces.len() {
            return None;
        }

        let polygon = request.polygon_px;
        if polygon.len() < 3 || polygon.iter().any(|point| !point.is_finite()) {
            return None;
        }
        let mut polygon_bbox = egui::Rect::NOTHING;
        for &point in polygon {
            polygon_bbox.extend_with(point);
        }
        let polygon_bbox = polygon_bbox.intersect(request.viewport_rect);
        if polygon_bbox.width() <= f32::EPSILON || polygon_bbox.height() <= f32::EPSILON {
            return None;
        }
        // Project the outline to f64 once and reuse it for every triangle.
        let polygon_pts: Vec<ScreenPoint> = polygon.iter().copied().map(ScreenPoint::new).collect();

        // Build the ortho basis once: `toward_viewer` is the constant view
        // direction; a triangle is front-facing when its geometric normal
        // points along it.
        let projector = OrthoProjector::new(camera, request.viewport_rect)?;
        let toward_viewer = projector.toward_viewer();
        let mark = !request.unmark;
        let mut changed = false;

        let vertices = entry.mesh.vertices();
        for (triangle_index, triangle) in entry.mesh.indices().as_chunks::<3>().0.iter().enumerate()
        {
            let [a, b, c] = triangle_world_points(vertices, triangle, entry.transform)?;

            let Some((screen_a, depth_a)) = projector.project(a) else {
                continue;
            };
            let Some((screen_b, depth_b)) = projector.project(b) else {
                continue;
            };
            let Some((screen_c, depth_c)) = projector.project(c) else {
                continue;
            };
            if depth_a <= 0.0 || depth_b <= 0.0 || depth_c <= 0.0 {
                continue;
            }

            // Skip triangles whose screen bbox misses the outline's bbox.
            let mut triangle_bbox = egui::Rect::NOTHING;
            triangle_bbox.extend_with(screen_a);
            triangle_bbox.extend_with(screen_b);
            triangle_bbox.extend_with(screen_c);
            if !triangle_bbox.intersects(polygon_bbox) {
                continue;
            }

            if !triangle_intersects_polygon(
                ScreenPoint::new(screen_a),
                ScreenPoint::new(screen_b),
                ScreenPoint::new(screen_c),
                &polygon_pts,
            ) {
                continue;
            }

            // Surface mode: skip back-facing triangles. Degeneracy is judged
            // relative to the triangle's own edge scale so micro-facets still
            // select.
            if !request.through_mesh {
                let e1 = (b - a).as_dvec3();
                let e2 = (c - a).as_dvec3();
                let normal = e1.cross(e2);
                let edge_scale = e1.length_squared() * e2.length_squared();
                if normal.length_squared() <= edge_scale * 1e-24 {
                    continue;
                }
                if normal.dot(toward_viewer.as_dvec3()) <= 0.0 {
                    continue;
                }
            }

            if self.selected_faces[triangle_index] != mark {
                self.write_face(triangle_index, mark);
                changed = true;
            }
        }

        Some(changed)
    }

    fn mark_face(&mut self, triangle_index: usize, selected: bool) -> Option<()> {
        if triangle_index >= self.selected_faces.len() {
            return None;
        }
        self.write_face(triangle_index, selected);
        Some(())
    }

    pub(crate) fn to_face_selection(&self) -> FaceSelection {
        FaceSelection::new(self.selected_faces.clone())
    }
}

/// Connected-component triangle indices for `triangle_index` on `entry`'s mesh,
/// resolved by the welded-topology kernel so a soup STL yields whole objects.
/// `None` on a point cloud, faceless mesh or bad index, never a panic.
fn component_triangles(entry: &SceneMesh, triangle_index: usize) -> Option<Vec<usize>> {
    occluview_mesh_edit::component_at_triangle_in_mesh(&entry.mesh, triangle_index)
        .ok()
        .flatten()
}

fn triangle_world_points(
    vertices: &[occluview_core::Vertex],
    triangle: &[u32],
    transform: glam::Affine3A,
) -> Option<[Vec3; 3]> {
    let ia = usize::try_from(*triangle.first()?).ok()?;
    let ib = usize::try_from(*triangle.get(1)?).ok()?;
    let ic = usize::try_from(*triangle.get(2)?).ok()?;
    Some([
        transform.transform_point3(Vec3::from_array(vertices.get(ia)?.position)),
        transform.transform_point3(Vec3::from_array(vertices.get(ib)?.position)),
        transform.transform_point3(Vec3::from_array(vertices.get(ic)?.position)),
    ])
}

/// Orthographic projection basis, resolved once per region-selection call.
struct OrthoProjector {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    half_width: f32,
    half_height: f32,
    width: f32,
    height: f32,
    left: f32,
    top: f32,
}

impl OrthoProjector {
    /// Resolve the camera and viewport basis, or `None` when either input is
    /// nonfinite or degenerate.
    fn new(camera: &Camera, viewport: egui::Rect) -> Option<Self> {
        let width = viewport.width();
        let height = viewport.height();
        if !viewport.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
        {
            return None;
        }
        let eye = camera.eye();
        let forward = camera.view_direction();
        if !eye.is_finite() || !forward.is_finite() || forward.length_squared() <= f32::EPSILON {
            return None;
        }
        let up = camera.view_up();
        let right = forward.cross(up).normalize_or_zero();
        if !right.is_finite()
            || !up.is_finite()
            || right.length_squared() <= f32::EPSILON
            || up.length_squared() <= f32::EPSILON
        {
            return None;
        }
        let half_height = camera.orthographic_height * 0.5;
        let half_width = half_height * (width / height);
        if !half_height.is_finite()
            || !half_width.is_finite()
            || half_height <= f32::EPSILON
            || half_width <= f32::EPSILON
        {
            return None;
        }
        Some(Self {
            eye,
            forward,
            right,
            up,
            half_width,
            half_height,
            width,
            height,
            left: viewport.left(),
            top: viewport.top(),
        })
    }

    /// Project a world point to (screen pixel, depth); `None` for non-finite
    /// input or output.
    #[inline]
    fn project(&self, point: Vec3) -> Option<(egui::Pos2, f32)> {
        if !point.is_finite() {
            return None;
        }
        let offset = point - self.eye;
        let depth = offset.dot(self.forward);
        if !depth.is_finite() {
            return None;
        }
        let ndc_x = offset.dot(self.right) / self.half_width;
        let ndc_y = offset.dot(self.up) / self.half_height;
        #[expect(
            clippy::manual_midpoint,
            reason = "preserve established last-bit screen geometry"
        )]
        let screen = egui::pos2(
            self.left + (ndc_x + 1.0) * 0.5 * self.width,
            self.top + (1.0 - (ndc_y + 1.0) * 0.5) * self.height,
        );
        screen.is_finite().then_some((screen, depth))
    }

    /// The constant direction from the surface back toward the camera (ortho).
    #[inline]
    fn toward_viewer(&self) -> Vec3 {
        -self.forward
    }
}

/// Test-only egui wrapper over [`point_in_polygon_pts`].
#[cfg(test)]
fn point_in_polygon(point: egui::Pos2, polygon: &[egui::Pos2]) -> bool {
    let polygon: Vec<ScreenPoint> = polygon.iter().copied().map(ScreenPoint::new).collect();
    point_in_polygon_pts(ScreenPoint::new(point), &polygon)
}

#[cfg(test)]
#[path = "selection_polygon_tests.rs"]
mod polygon_tests;
#[cfg(test)]
#[path = "selection_projection_tests.rs"]
mod projection_tests;
#[cfg(test)]
#[path = "selection_perf_tests.rs"]
mod perf_tests;
