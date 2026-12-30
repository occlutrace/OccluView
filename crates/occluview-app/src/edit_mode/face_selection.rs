//! Screen-space polygon face selection over scene layers.

use eframe::egui;
use glam::{Affine3A, Vec3};
use occluview_core::{Camera, Scene, SceneMesh, SceneMeshId, ScenePickHit, Vertex};
use occluview_mesh_edit::FaceSelection;

use super::screen_polygon::{ScreenPoint, triangle_intersects_polygon};
use crate::viewer::OrthoProjector;

/// Number of vertex indices in one triangle.
const TRIANGLE_VERTICES: usize = 3;

/// Minimum vertices required for a selection polygon.
const MIN_POLYGON_VERTICES: usize = 3;

/// Squared edge scale below which a triangle normal is treated as degenerate.
const DEGENERATE_NORMAL_EPSILON: f64 = 1e-24;

/// Lasso or marquee region request in screen coordinates.
#[derive(Clone, Debug)]
pub(crate) struct ScreenPolygonSelectionRequest<'a> {
    pub(crate) viewport_rect: egui::Rect,
    /// Closed outline; the first point need not be repeated.
    pub(crate) polygon_px: &'a [egui::Pos2],
    pub(crate) unmark: bool,
    /// Select back-facing and degenerate triangles instead of only front-facing ones.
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

    /// Region selection from a polygon; returns whether any face changed. `None` when the
    /// layer or input is invalid.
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

        let projector = OrthoProjector::new(camera, request.viewport_rect)?;
        let toward_viewer = projector.toward_viewer();
        let mark = !request.unmark;
        let mut changed = false;

        let vertices = entry.mesh.vertices();
        for (triangle_index, triangle) in entry
            .mesh
            .indices()
            .as_chunks::<TRIANGLE_VERTICES>()
            .0
            .iter()
            .enumerate()
        {
            let [a, b, c] = triangle_world_points(vertices, triangle, entry.transform)?;

            let Some((screen_a, _)) = projector.project(a) else {
                continue;
            };
            let Some((screen_b, _)) = projector.project(b) else {
                continue;
            };
            let Some((screen_c, _)) = projector.project(c) else {
                continue;
            };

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
    entry.is_visible_triangle_mesh()
}

fn component_triangles(entry: &SceneMesh, triangle_index: usize) -> Option<Vec<usize>> {
    occluview_mesh_edit::component_at_triangle_in_mesh(&entry.mesh, triangle_index)
        .ok()
        .flatten()
}

fn triangle_world_points(
    vertices: &[Vertex],
    triangle: &[u32],
    transform: Affine3A,
) -> Option<[Vec3; TRIANGLE_VERTICES]> {
    let ia = usize::try_from(*triangle.first()?).ok()?;
    let ib = usize::try_from(*triangle.get(1)?).ok()?;
    let ic = usize::try_from(*triangle.get(2)?).ok()?;
    Some([
        transform.transform_point3(Vec3::from_array(vertices.get(ia)?.position)),
        transform.transform_point3(Vec3::from_array(vertices.get(ib)?.position)),
        transform.transform_point3(Vec3::from_array(vertices.get(ic)?.position)),
    ])
}

/// Outline bounds clipped to `viewport_rect`; `None` when the outline or clipped bounds
/// are invalid.
fn outline_bounds(polygon_px: &[egui::Pos2], viewport_rect: egui::Rect) -> Option<egui::Rect> {
    if polygon_px.len() < MIN_POLYGON_VERTICES
        || polygon_px.iter().any(|point| !point.is_finite())
        || is_collinear(polygon_px)
    {
        return None;
    }
    let mut bounds = egui::Rect::NOTHING;
    for &point in polygon_px {
        bounds.extend_with(point);
    }
    let bounds = bounds.intersect(viewport_rect);
    (bounds.width() > f32::EPSILON && bounds.height() > f32::EPSILON).then_some(bounds)
}

/// Whether every point lies on one line, so the outline encloses nothing.
#[allow(
    clippy::float_cmp,
    reason = "A product of two f32 values is exact in f64, so equality is exact collinearity."
)]
fn is_collinear(points: &[egui::Pos2]) -> bool {
    let Some((&first, rest)) = points.split_first() else {
        return true;
    };
    let Some(&second) = rest.iter().find(|point| **point != first) else {
        return true;
    };
    let along = (second - first).to_pos2();
    rest.iter().all(|&point| {
        let to = point - first;
        f64::from(along.x) * f64::from(to.y) == f64::from(along.y) * f64::from(to.x)
    })
}

fn faces_viewer(a: Vec3, b: Vec3, c: Vec3, toward_viewer: Vec3) -> bool {
    let e1 = (b - a).as_dvec3();
    let e2 = (c - a).as_dvec3();
    let normal = e1.cross(e2);
    let edge_scale = e1.length_squared() * e2.length_squared();
    if normal.length_squared() <= edge_scale * DEGENERATE_NORMAL_EPSILON {
        return false;
    }
    normal.dot(toward_viewer.as_dvec3()) > 0.0
}

#[cfg(test)]
mod tests;
