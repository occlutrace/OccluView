use eframe::egui;
use glam::{Affine3A, Vec3};
use occluview_core::{Camera, Scene, SceneMesh, SceneMeshId, ScenePickHit, Vertex};
use occluview_mesh_edit::FaceSelection;

use crate::viewer::OrthoProjector;
use super::screen_polygon::{triangle_intersects_polygon, ScreenPoint};

/// Lasso or marquee region request in screen coordinates.
#[derive(Clone, Debug)]
pub(crate) struct ScreenPolygonSelectionRequest<'a> {
    /// Viewport the screen coordinates are measured in.
    pub(crate) viewport_rect: egui::Rect,
    /// Closed outline; the first point need not be repeated.
    pub(crate) polygon_px: &'a [egui::Pos2],
    /// Clear covered marks instead of setting them.
    pub(crate) unmark: bool,
    /// Select back-facing and degenerate triangles as well as front-facing ones.
    pub(crate) through_mesh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FaceSelectionState {
    layer_id: SceneMeshId,
    selected_faces: Vec<bool>,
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

    /// The scene entry for `hit` when the index names this layer, the layer is
    /// selectable, and its triangle count still matches the marks.
    fn entry_for_hit<'a>(&self, scene: &'a Scene, hit: ScenePickHit) -> Option<&'a SceneMesh> {
        let entry = scene.meshes().get(hit.layer_index)?;
        (entry.id() == self.layer_id
            && hit.layer_id == self.layer_id
            && is_selectable(entry)
            && entry.mesh.triangle_count() == self.selected_faces.len())
            .then_some(entry)
    }

    /// Click-select one face; `unmark` clears the face instead of setting it.
    pub(super) fn select_scene_hit(
        &mut self,
        scene: &Scene,
        hit: ScenePickHit,
        unmark: bool,
    ) -> Option<()> {
        self.entry_for_hit(scene, hit)?;
        self.mark_face(hit.triangle_index, !unmark)
    }

    /// Mark the whole connected component under the cursor, or clear it when `unmark` is set.
    pub(super) fn select_component_hit(
        &mut self,
        scene: &Scene,
        hit: ScenePickHit,
        unmark: bool,
    ) -> Option<()> {
        let entry = self.entry_for_hit(scene, hit)?;
        let component = component_triangles(entry, hit.triangle_index)?;
        let mark = !unmark;
        for &triangle in &component {
            self.write_face(triangle, mark);
        }
        Some(())
    }

    pub(super) fn selected_count(&self) -> usize {
        self.selected_count
    }

    /// Set one face and update the count; false when out of range or unchanged.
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

    pub(super) fn triangle_count(&self) -> usize {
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

    /// Region selection from a lasso or marquee polygon; returns whether any
    /// face changed. `None` when the layer is missing, hidden, stale, or the
    /// outline, viewport, or camera is invalid.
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
        if !is_selectable(entry) {
            return None;
        }
        if entry.mesh.triangle_count() != self.selected_faces.len() {
            return None;
        }

        let polygon = request.polygon_px;
        let polygon_bbox = outline_bounds(polygon, request.viewport_rect)?;
        let polygon_pts: Vec<ScreenPoint> = polygon.iter().copied().map(ScreenPoint::new).collect();

        // One basis per call; `toward_viewer` is the constant direction toward the viewer.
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

            // Surface mode drops back-facing and degenerate triangles.
            if !request.through_mesh && !faces_viewer(a, b, c, toward_viewer) {
                continue;
            }

            if self.write_face(triangle_index, mark) {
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

    pub(super) fn to_face_selection(&self) -> FaceSelection {
        FaceSelection::new(self.selected_faces.clone())
    }
}

/// Visible, non-point-cloud layers with at least one triangle can take marks.
pub(super) fn is_selectable(entry: &SceneMesh) -> bool {
    entry.visible && !entry.mesh.is_point_cloud() && entry.mesh.triangle_count() > 0
}

/// Connected-component triangle indices from the welded-topology kernel.
fn component_triangles(entry: &SceneMesh, triangle_index: usize) -> Option<Vec<usize>> {
    occluview_mesh_edit::component_at_triangle_in_mesh(&entry.mesh, triangle_index)
        .ok()
        .flatten()
}

fn triangle_world_points(
    vertices: &[Vertex],
    triangle: &[u32],
    transform: Affine3A,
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

/// Outline bounds clipped to `viewport_rect`; `None` when the outline has fewer
/// than three points, holds a non-finite point, or the clipped bounds are degenerate.
fn outline_bounds(polygon_px: &[egui::Pos2], viewport_rect: egui::Rect) -> Option<egui::Rect> {
    if polygon_px.len() < 3 || polygon_px.iter().any(|point| !point.is_finite()) {
        return None;
    }
    let mut bounds = egui::Rect::NOTHING;
    for &point in polygon_px {
        bounds.extend_with(point);
    }
    let bounds = bounds.intersect(viewport_rect);
    (bounds.width() > f32::EPSILON && bounds.height() > f32::EPSILON).then_some(bounds)
}

/// Whether the world-space triangle faces the viewer with a non-degenerate normal.
fn faces_viewer(a: Vec3, b: Vec3, c: Vec3, toward_viewer: Vec3) -> bool {
    let e1 = (b - a).as_dvec3();
    let e2 = (c - a).as_dvec3();
    let normal = e1.cross(e2);
    let edge_scale = e1.length_squared() * e2.length_squared();
    // |sin(corner angle)| <= 1e-12: the face normal is numerically zero.
    if normal.length_squared() <= edge_scale * 1e-24 {
        return false;
    }
    normal.dot(toward_viewer.as_dvec3()) > 0.0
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
