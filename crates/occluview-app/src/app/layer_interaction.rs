//! Layers panel and viewport layer gestures.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use occluview_core::{Scene, ScenePickHit};

use super::workspace::commands::{LayerDragPayload, SplitSide, WorkspaceCommand};
use super::workspace::input::PaneTarget;
use super::{LayerOverlayChanges, MeshSelectionDrag, SceneContext, layers_overlay, pick_scene_hit};
use crate::layers_overlay::LayerRowChange;

fn discard_lasso_outline(drag: &mut Option<MeshSelectionDrag>) -> bool {
    if matches!(drag, Some(MeshSelectionDrag::Lasso { .. })) {
        *drag = None;
        true
    } else {
        false
    }
}

/// Opacity of a temporarily dimmed layer during editing.
const TRANSLUCENT_LAYER_OPACITY: f32 = 0.35;

/// Maximum layer-window height in points before it scrolls.
const LAYER_WINDOW_MAX_HEIGHT_PX: f32 = 1200.0;

impl SceneContext<'_> {
    pub(super) fn layers_panel_rect(
        &self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
    ) -> egui::Rect {
        layers_overlay::current_panel_rect(
            ctx,
            self.workspace_rect.unwrap_or(viewport_rect),
            self.active_layer_count,
        )
    }

    fn grow_window_for_layers(
        &mut self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
        layer_count: usize,
    ) {
        if self.scene_ui.layers_window_layer_count == Some(layer_count) {
            return;
        }
        let wanted = layers_overlay::layer_overlay_desired_height(layer_count)
            + layers_overlay::LAYER_OVERLAY_TOP_OFFSET_PX
            + layers_overlay::LAYER_OVERLAY_BOTTOM_RESERVE_PX;
        let deficit = wanted - viewport_rect.height();
        if deficit <= 0.0 {
            self.scene_ui.layers_window_layer_count = Some(layer_count);
            return;
        }
        // A programmatic size would drop a maximized or fullscreen window out of its state.
        let viewport_info = ctx.input(|input| input.viewport().clone());
        if viewport_info.maximized == Some(true) || viewport_info.fullscreen == Some(true) {
            self.scene_ui.layers_window_layer_count = Some(layer_count);
            return;
        }
        // No screen_rect on the first frame: leave the count unrecorded so the next frame retries.
        let Some(screen) = ctx.input(|input| input.raw.screen_rect) else {
            return;
        };
        self.scene_ui.layers_window_layer_count = Some(layer_count);
        let target_height = (screen.height() + deficit).min(LAYER_WINDOW_MAX_HEIGHT_PX);
        if target_height > screen.height() + 1.0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                screen.width(),
                target_height,
            )));
        }
    }

    pub(super) fn show_layers_overlay(
        &mut self,
        ui: &mut egui::Ui,
        viewport_rect: egui::Rect,
        ctx: &egui::Context,
    ) {
        if !self.is_active {
            return;
        }
        let panel_rect = self.workspace_rect.unwrap_or(viewport_rect);
        let scene = self.document.scene.clone();
        let empty_scene = Scene::new();
        let scene_names = self
            .scene_summaries
            .iter()
            .map(|summary| (summary.key.id.get(), summary.name.clone()))
            .collect::<Vec<_>>();
        let scene_tab_items = scene_names
            .iter()
            .map(|(id, name)| layers_overlay::LayerSceneTab { id: *id, name })
            .collect::<Vec<_>>();
        let scene_tabs = layers_overlay::LayerSceneTabs {
            scenes: &scene_tab_items,
            active_scene_id: self.scene_key.id.get(),
            can_create: self.scene_summaries.len() < 2,
        };

        let paths = self.document.current_paths.clone();
        let active_layer_id = self.document.edit_mode.selected_layer_id();
        let focused_layer_id = self.document.focused_layer_id;
        let viewport_clip = ui.clip_rect();
        ui.set_clip_rect(viewport_clip.union(panel_rect));
        let changes = {
            let scene_ref = scene.as_deref().unwrap_or(&empty_scene);
            if self.scene_summaries.len() < 2 {
                self.grow_window_for_layers(ctx, panel_rect, scene_ref.meshes().len());
            }
            let (marked, readable) = self.contact_rows(scene_ref);
            layers_overlay::show_panel(
                ui,
                layers_overlay::LayerPanelRequest {
                    viewport_rect: panel_rect,
                    scene: scene_ref,
                    paths: &paths,
                    active_layer_id,
                    focused_layer_id,
                    scene_tabs: Some(&scene_tabs),
                    contacts: layers_overlay::LayerContactRows {
                        marked: &marked,
                        readable: &readable,
                    },
                    locale: &self.ui.locale,
                },
            )
        };
        ui.set_clip_rect(viewport_clip);
        self.apply_layer_overlay_changes_to_scene(scene, &paths, changes, ctx);
    }

    pub(super) fn apply_layer_overlay_changes(
        &mut self,
        scene: Arc<Scene>,
        paths: &[PathBuf],
        changes: LayerOverlayChanges,
        ctx: &egui::Context,
    ) {
        self.apply_layer_overlay_changes_to_scene(Some(scene), paths, changes, ctx);
    }

    fn apply_layer_overlay_changes_to_scene(
        &mut self,
        scene: Option<Arc<Scene>>,
        paths: &[PathBuf],
        mut changes: LayerOverlayChanges,
        ctx: &egui::Context,
    ) {
        if let Some(layer_id) = changes.focused_layer_id
            && self.layer_exists_in_live_scene(layer_id)
        {
            self.document.focused_layer_id = Some(layer_id);
        }

        let tab_rects = std::mem::take(&mut changes.scene_tab_rects)
            .into_iter()
            .filter_map(|(scene_id, rect)| {
                self.scene_summaries
                    .iter()
                    .find(|summary| summary.key.id.get() == scene_id)
                    .map(|summary| (summary.key, rect))
            })
            .collect();
        *self.scene_tab_rects = tab_rects;
        *self.scene_create_rect = changes.scene_create_rect;

        self.apply_layer_overlay_intents(&mut changes);

        if changes.context_request.is_none() && changes.layer_edits.is_empty() {
            return;
        }
        let Some(scene) = scene else {
            return;
        };
        if changes.context_request.is_none() {
            drop(scene);
            self.apply_layer_material_edits(&changes.layer_edits, ctx);
            return;
        }

        // Drop `scene` first: `live_scene_mut` must hold the only `Arc`.
        if let Some(request) = changes.context_request
            && matches!(
                request.action,
                crate::layer_actions::LayerContextAction::Contacts
                    | crate::layer_actions::LayerContextAction::HideContacts
                    | crate::layer_actions::LayerContextAction::EditMesh
            )
        {
            let mut draft = scene.as_ref().clone();
            drop(scene);
            super::apply_layer_context_action_with_status(self, &mut draft, paths, request);
            self.apply_layer_material_edits(&changes.layer_edits, ctx);
            return;
        }
        self.apply_layer_edits_to_scene(scene, paths, changes, ctx);
    }

    fn apply_layer_overlay_intents(&mut self, changes: &mut LayerOverlayChanges) {
        if self.is_active
            && !self.ui.modal_dialog_open()
            && let Some(source) = changes.drag_started.take()
        {
            let layer_is_live = self.layer_exists_in_live_scene(source.layer_id);
            if source.scene_id == self.scene_key.id.get()
                && self.layer_drag.is_none()
                && layer_is_live
            {
                *self.layer_drag = Some(LayerDragPayload {
                    source: self.scene_key,
                    layer: source.layer_id,
                    label: source.label,
                    tint: source.tint,
                });
            }
        }

        if self.is_active
            && let Some(action) = changes.scene_action.take()
        {
            match action {
                layers_overlay::LayerOverlaySceneAction::Activate(scene_id) => {
                    if let Some(summary) = self
                        .scene_summaries
                        .iter()
                        .find(|summary| summary.key.id.get() == scene_id)
                    {
                        self.commands
                            .push_back(WorkspaceCommand::Activate(PaneTarget {
                                scene: summary.key,
                                pane: summary.pane,
                            }));
                    }
                }
                layers_overlay::LayerOverlaySceneAction::Close(scene_id) => {
                    if let Some(summary) = self
                        .scene_summaries
                        .iter()
                        .find(|summary| summary.key.id.get() == scene_id)
                    {
                        self.commands
                            .push_back(WorkspaceCommand::CloseScene { scene: summary.key });
                    }
                }
                layers_overlay::LayerOverlaySceneAction::Create => {
                    self.queue_new_scene(SplitSide::Right);
                }
                layers_overlay::LayerOverlaySceneAction::TransferToNew { layer_id } => {
                    if self.layer_exists_in_live_scene(layer_id) {
                        self.queue_transfer(layer_id, None);
                    }
                }
                layers_overlay::LayerOverlaySceneAction::Transfer { layer_id, scene_id } => {
                    let destination = self
                        .scene_summaries
                        .iter()
                        .find(|summary| {
                            summary.key.id.get() == scene_id && summary.key != self.scene_key
                        })
                        .map(|summary| summary.key);
                    if self.layer_exists_in_live_scene(layer_id)
                        && let Some(destination) = destination
                    {
                        self.queue_transfer(layer_id, Some(destination));
                    }
                }
            }
        }
    }

    fn apply_layer_edits_to_scene(
        &mut self,
        scene: Arc<Scene>,
        paths: &[PathBuf],
        changes: LayerOverlayChanges,
        ctx: &egui::Context,
    ) {
        let mut draft = scene.as_ref().clone();
        let mut scene_changed = false;
        let mut structural_scene_change = false;
        let mut visibility_changed = Vec::new();
        if let Some(request) = changes.context_request {
            let apply =
                super::apply_layer_context_action_with_status(self, &mut draft, paths, request);
            scene_changed |= apply.scene_changed;
            structural_scene_change |= apply.structural_scene_change;
        }
        if !structural_scene_change {
            for edit in changes.layer_edits {
                if let Some(entry) = draft.meshes_mut().get_mut(edit.index) {
                    if entry.visible != edit.visible {
                        visibility_changed.push(entry.id());
                    }
                    entry.visible = edit.visible;
                    entry.opacity = edit.opacity;
                    crate::layer_actions::apply_picked_tint(entry, edit.tint, edit.tint_clicked);
                    scene_changed = true;
                }
            }
        }

        if scene_changed {
            *self.preserve_on_transfer_undo = true;
            self.remember_visibility_changes(scene.as_ref(), &draft);
            if structural_scene_change {
                self.commit_structural_scene(Some(scene.as_ref()), draft, ctx);
            } else {
                if draft.meshes().is_empty() {
                    self.clear_scene();
                } else {
                    self.update_scene_materials(draft);
                    self.invalidate_alignment_for_visibility_changes(&visibility_changed);
                }
                ctx.request_repaint();
            }
            self.retain_focused_layer_if_present();
        }
    }

    fn layer_exists_in_live_scene(&self, layer_id: occluview_core::SceneMeshId) -> bool {
        self.document
            .scene
            .as_ref()
            .is_some_and(|scene| scene.meshes().iter().any(|entry| entry.id() == layer_id))
    }

    fn retain_focused_layer_if_present(&mut self) {
        if self
            .document
            .focused_layer_id
            .is_some_and(|focused| !self.layer_exists_in_live_scene(focused))
        {
            self.document.focused_layer_id = None;
        }
    }

    fn apply_layer_material_edits(&mut self, edits: &[LayerRowChange], ctx: &egui::Context) {
        let Some(live) = self.document.live_scene_mut() else {
            return;
        };
        let mut hidden: Vec<occluview_core::SceneMeshId> = Vec::new();
        let mut shown: Vec<occluview_core::SceneMeshId> = Vec::new();
        let mut visibility_changed = Vec::new();
        let mut changed = false;
        for edit in edits {
            let Some(entry) = live.meshes_mut().get_mut(edit.index) else {
                continue;
            };
            if entry.visible != edit.visible {
                visibility_changed.push(entry.id());
                if edit.visible {
                    shown.push(entry.id());
                } else {
                    hidden.push(entry.id());
                }
            }
            entry.visible = edit.visible;
            entry.opacity = edit.opacity;
            crate::layer_actions::apply_picked_tint(entry, edit.tint, edit.tint_clicked);
            changed = true;
        }
        if !changed {
            return;
        }
        *self.preserve_on_transfer_undo = true;
        for layer in shown {
            self.document.hidden_layer_stack.retain(|id| *id != layer);
        }
        for layer in hidden {
            self.document.hidden_layer_stack.retain(|id| *id != layer);
            self.document.hidden_layer_stack.push(layer);
        }
        self.mark_scene_materials_changed();
        self.invalidate_alignment_for_visibility_changes(&visibility_changed);
        ctx.request_repaint();
    }

    fn remember_visibility_changes(&mut self, before: &Scene, after: &Scene) {
        for entry in after.meshes() {
            let previous = before
                .meshes()
                .iter()
                .find(|candidate| candidate.id() == entry.id())
                .map(|candidate| candidate.visible);
            match (previous, entry.visible) {
                (Some(true), false) if !self.document.hidden_layer_stack.contains(&entry.id()) => {
                    self.document.hidden_layer_stack.push(entry.id());
                }
                (Some(false), true) => {
                    self.document
                        .hidden_layer_stack
                        .retain(|id| *id != entry.id());
                }
                _ => {}
            }
        }
        self.document
            .hidden_layer_stack
            .retain(|id| after.meshes().iter().any(|entry| entry.id() == *id));
    }

    fn viewport_menu_target_id(&self) -> egui::Id {
        egui::Id::new(("occluview_viewport_layer_menu_target", self.scene_key))
    }

    fn pointer_scene_hit(&self, response: &egui::Response) -> Option<(Arc<Scene>, ScenePickHit)> {
        let camera = self.render.camera?;
        let scene = self.document.scene.clone()?;
        let pointer = response.interact_pointer_pos()?;
        let hit = pick_scene_hit(&camera, response.rect, pointer, &scene)?;
        Some((scene, hit))
    }

    fn pick_viewport_menu_target(
        &self,
        response: &egui::Response,
    ) -> Option<layers_overlay::LayerMenuTarget> {
        let (scene, hit) = self.pointer_scene_hit(response)?;
        let entry = scene.meshes().get(hit.layer_index)?;
        if entry.id() != hit.layer_id {
            return None;
        }
        Some(layers_overlay::LayerMenuTarget {
            label: layers_overlay::layer_label(
                &self.document.current_paths,
                entry,
                hit.layer_index,
                &self.ui.locale,
            ),
            index: hit.layer_index,
            layer_id: hit.layer_id,
            visible: entry.visible,
            mesh: layers_overlay::LayerMenuMesh {
                wireframe: entry.wireframe,
                face_editable: !entry.mesh.is_point_cloud() && entry.mesh.triangle_count() > 0,
                can_export: !entry.mesh.vertices().is_empty(),
            },
            color_display: layers_overlay::LayerMenuColorDisplay {
                vertex_colors: entry.show_vertex_colors,
                texture: entry.show_texture && entry.show_vertex_colors,
            },
            color_data: layers_overlay::LayerMenuColorData {
                colors: entry.mesh.carries_color_data(),
                texture: entry.mesh.texture().is_some(),
            },
            contacts: layers_overlay::LayerMenuContacts {
                marked: self.tools.contacts.pair().is_some_and(|pair| {
                    pair.subject == hit.layer_id || pair.antagonist == hit.layer_id
                }),
                readable: crate::contact::can_read_contacts(&scene, hit.layer_id),
            },
            unverified_units_extent: (entry.import_units().confidence
                == occluview_core::UnitConfidence::Ambiguous)
                .then(|| entry.import_bbox().size().max_element()),
        })
    }

    /// Which layers wear contact marks and which can open a reading.
    fn contact_rows(&self, scene: &Scene) -> (Vec<bool>, Vec<bool>) {
        let pair = self.tools.contacts.pair();
        let marked = scene
            .meshes()
            .iter()
            .map(|entry| {
                pair.is_some_and(|pair| entry.id() == pair.subject || entry.id() == pair.antagonist)
            })
            .collect();
        let readable = scene
            .meshes()
            .iter()
            .map(|entry| crate::contact::can_read_contacts(scene, entry.id()))
            .collect();
        (marked, readable)
    }

    pub(super) fn handle_viewport_context_menu(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
    ) {
        if self.tools.bridge_split_active() {
            return;
        }
        if response.secondary_clicked()
            && discard_lasso_outline(&mut self.document.mesh_selection_drag)
        {
            self.scene_ui.status_message =
                Some(self.ui.locale.tr(crate::i18n::message_id!("lasso-dropped")));
            ctx.request_repaint();
        }
        if response.secondary_clicked() {
            let menu_id = self.viewport_menu_target_id();
            let picked = self.pick_viewport_menu_target(response);
            ctx.data_mut(|data| match picked {
                Some(target) => {
                    data.insert_temp(menu_id, target);
                }
                None => {
                    data.remove::<layers_overlay::LayerMenuTarget>(menu_id);
                }
            });
            self.scene_ui.viewport_context_menu = Some((response.clone(), true));
        }
    }

    pub(super) fn show_viewport_context_menu(&mut self, ctx: &egui::Context) {
        let Some((response, open_requested)) = self.scene_ui.viewport_context_menu.take() else {
            return;
        };
        let popup_id = egui::Popup::default_response_id(&response);
        if self.ui.command_dialog_open() || self.tools.bridge_split_active() {
            egui::Popup::close_id(ctx, popup_id);
            return;
        }
        let menu_id = self.viewport_menu_target_id();
        let stored = ctx.data(|data| data.get_temp::<layers_overlay::LayerMenuTarget>(menu_id));
        if let Some(target) = &stored {
            let still_valid = self
                .document
                .scene
                .as_ref()
                .and_then(|scene| scene.meshes().get(target.index))
                .is_some_and(|entry| entry.id() == target.layer_id);
            if !still_valid {
                ctx.data_mut(|data| data.remove::<layers_overlay::LayerMenuTarget>(menu_id));
            }
        }

        let target = ctx.data(|data| data.get_temp::<layers_overlay::LayerMenuTarget>(menu_id));
        let mut request = None;
        let mut scene_request = None;
        let menu_state = self.scene_menu_state();
        egui::Popup::context_menu(&response)
            .open_memory(open_requested.then_some(egui::SetOpenCommand::Bool(true)))
            .show(|ui| match target {
                Some(target) => {
                    layers_overlay::show_layer_context_menu(
                        ui,
                        &target,
                        &mut request,
                        &self.ui.locale,
                    );
                }
                None => layers_overlay::show_scene_context_menu(
                    ui,
                    menu_state.has_layers,
                    menu_state.any_moved,
                    &mut scene_request,
                    &self.ui.locale,
                ),
            });

        if egui::Popup::is_id_open(ctx, popup_id) {
            self.scene_ui.viewport_context_menu = Some((response, false));
        }

        if let Some(action) = scene_request {
            self.apply_scene_context_action(action, ctx);
            return;
        }

        let Some(request) = request else {
            return;
        };
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let paths = self.document.current_paths.clone();
        self.apply_layer_overlay_changes(
            scene,
            &paths,
            LayerOverlayChanges {
                context_request: Some(request),
                layer_edits: Vec::new(),
                ..LayerOverlayChanges::default()
            },
            ctx,
        );
    }

    pub(super) fn hide_layer_under_cursor(
        &mut self,
        response: &egui::Response,
        ctx: &egui::Context,
    ) {
        if self.tools.bridge_split_active() {
            return;
        }
        let Some((scene, hit)) = self.pointer_scene_hit(response) else {
            return;
        };
        let mut draft = scene.as_ref().clone();
        let Some(entry) = draft
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == hit.layer_id)
        else {
            return;
        };
        if !entry.visible {
            return;
        }
        entry.visible = false;
        let label = layers_overlay::layer_label(
            &self.document.current_paths,
            entry,
            hit.layer_index,
            &self.ui.locale,
        );
        self.scene_ui.status_message = Some(self.ui.locale.tr_with(
            crate::i18n::message_id!("layer-hidden"),
            &[("label", &label)],
        ));
        self.remember_visibility_changes(&scene, &draft);
        self.update_scene_materials(draft);
        self.invalidate_alignment_for_visibility_changes(&[hit.layer_id]);
        *self.preserve_on_transfer_undo = true;
        ctx.request_repaint();
    }

    pub(super) fn toggle_layer_translucency_under_cursor(
        &mut self,
        response: &egui::Response,
        ctx: &egui::Context,
    ) {
        if self.tools.bridge_split_active() {
            return;
        }
        let Some((scene, hit)) = self.pointer_scene_hit(response) else {
            return;
        };
        let mut draft = scene.as_ref().clone();
        let Some(entry) = draft
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == hit.layer_id)
        else {
            return;
        };
        let label = layers_overlay::layer_label(
            &self.document.current_paths,
            entry,
            hit.layer_index,
            &self.ui.locale,
        );
        if let Some(previous) = self
            .document
            .translucent_layer_restore
            .remove(&hit.layer_id)
        {
            entry.opacity = previous;
            self.scene_ui.status_message = Some(self.ui.locale.tr_with(
                crate::i18n::message_id!("layer-opaque-again"),
                &[("label", &label)],
            ));
        } else {
            self.document
                .translucent_layer_restore
                .insert(hit.layer_id, entry.opacity);
            entry.opacity = TRANSLUCENT_LAYER_OPACITY;
            self.scene_ui.status_message = Some(self.ui.locale.tr_with(
                crate::i18n::message_id!("layer-translucent"),
                &[("label", &label)],
            ));
        }
        self.update_scene_materials(draft);
        *self.preserve_on_transfer_undo = true;
        ctx.request_repaint();
    }

    pub(super) fn restore_last_hidden_layer(&mut self, ctx: &egui::Context) {
        if self.tools.bridge_split_active() {
            return;
        }
        let Some(scene) = self.document.scene.clone() else {
            self.document.hidden_layer_stack.clear();
            return;
        };
        while let Some(layer_id) = self.document.hidden_layer_stack.pop() {
            let mut draft = scene.as_ref().clone();
            let Some(entry) = draft
                .meshes_mut()
                .iter_mut()
                .find(|entry| entry.id() == layer_id)
            else {
                continue;
            };
            if entry.visible {
                continue;
            }
            entry.visible = true;
            let position = scene
                .as_ref()
                .meshes()
                .iter()
                .position(|probe| probe.id() == layer_id)
                .map_or(1, |index| index + 1);
            let label = layers_overlay::layer_label(
                &self.document.current_paths,
                entry,
                position - 1,
                &self.ui.locale,
            );
            self.scene_ui.status_message = Some(self.ui.locale.tr_with(
                crate::i18n::message_id!("layer-restored"),
                &[("label", &label)],
            ));
            self.update_scene_materials(draft);
            self.invalidate_alignment_for_visibility_changes(&[layer_id]);
            *self.preserve_on_transfer_undo = true;
            ctx.request_repaint();
            return;
        }
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("layers-none-hidden")),
        );
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "Layer interaction tests assert fixture setup and expected scene state."
    )]

    use eframe::egui;
    use occluview_core::Scene;

    use super::{MeshSelectionDrag, discard_lasso_outline};
    use crate::layers_overlay::{LayerOverlayChanges, LayerRowChange};

    /// Horizontal offset of the antagonist layer in the reading fixture.
    const ANTAGONIST_X_OFFSET: f32 = 0.1;
    /// Horizontal offset of the bystander layer in the reading fixture.
    const BYSTANDER_X_OFFSET: f32 = 5.0;
    /// Number of layers in the reading fixture.
    const READING_LAYER_COUNT: usize = 3;
    /// Horizontal coordinate of the lasso fixture point.
    const LASSO_POINT_X: f32 = 10.0;
    /// Vertical coordinate of the lasso fixture point.
    const LASSO_POINT_Y: f32 = 20.0;
    /// Number of RGBA channels in a layer tint.
    const TINT_CHANNELS: usize = 4;

    #[test]
    fn a_reading_marks_both_of_its_arches() {
        use crate::app::app_test_support::{push_named_layer, test_app};
        use crate::contact::state::ContactPair;

        let mut app = test_app("reading-marks-both-arches");
        let mut scene = Scene::new();
        let subject = push_named_layer(&mut scene, "lower", 0.0);
        let antagonist = push_named_layer(&mut scene, "upper", ANTAGONIST_X_OFFSET);
        let _bystander = push_named_layer(&mut scene, "wax", BYSTANDER_X_OFFSET);
        let scene = super::Arc::new(scene);
        app.workspace.scenes[0].document.scene = Some(super::Arc::clone(&scene));
        app.workspace.scenes[0].tools.contacts.open(ContactPair {
            subject,
            antagonist,
        });

        let (marked, readable) = app
            .active_context()
            .expect("live test scene")
            .contact_rows(scene.as_ref());

        assert_eq!(marked.len(), READING_LAYER_COUNT, "one row per layer");
        assert!(
            marked[0] && marked[1],
            "both scans of the reading wear the marks: {marked:?}"
        );
        assert!(
            !marked[2],
            "a layer outside the pair is not a participant: {marked:?}"
        );
        assert_eq!(
            readable,
            vec![true, true, true],
            "every layer here has a visible antagonist to read against"
        );
    }

    #[test]
    fn context_menu_drops_only_an_in_progress_lasso() {
        let mut lasso = Some(MeshSelectionDrag::Lasso {
            points: vec![egui::pos2(LASSO_POINT_X, LASSO_POINT_Y)],
        });
        assert!(discard_lasso_outline(&mut lasso));
        assert!(lasso.is_none());

        let mut marquee = Some(MeshSelectionDrag::Rect {
            origin: egui::pos2(1.0, 1.0),
            current: egui::pos2(2.0, 2.0),
        });
        assert!(!discard_lasso_outline(&mut marquee));
        assert!(matches!(marquee, Some(MeshSelectionDrag::Rect { .. })));
    }

    #[test]
    fn showing_a_layer_from_the_panel_clears_its_hidden_stack_entry() {
        use crate::app::app_test_support::{named_scene, test_app};

        let mut app = test_app("hidden-stack-show-panel");
        let scene = named_scene("scan", 0.0);
        let layer_id = scene.meshes()[0].id();
        app.workspace.scenes[0].document.scene = Some(super::Arc::new(scene));
        let ctx = egui::Context::default();
        let edit = |visible| LayerRowChange {
            index: 0,
            visible,
            opacity: 1.0,
            tint: [0.0; TINT_CHANNELS],
            tint_clicked: false,
        };

        for visible in [false, true] {
            let scene = app.workspace.scenes[0]
                .document
                .scene
                .clone()
                .expect("scene");
            let mut context = app.active_context().expect("live test scene");
            context.apply_layer_overlay_changes(
                scene,
                &[],
                LayerOverlayChanges {
                    layer_edits: vec![edit(visible)],
                    ..LayerOverlayChanges::default()
                },
                &ctx,
            );
        }

        let document = &app.workspace.scenes[0].document;
        assert!(document.scene.as_ref().expect("scene").meshes()[0].visible);
        assert!(
            !document.hidden_layer_stack.contains(&layer_id),
            "a layer shown again must not stay queued as hidden"
        );
    }

    #[test]
    fn restoring_a_hidden_layer_marks_the_scene_as_used() {
        use crate::app::app_test_support::{named_scene, test_app};

        let mut app = test_app("restore-hidden-preserves-undo");
        let mut scene = named_scene("scan", 0.0);
        let layer_id = scene.meshes()[0].id();
        scene.meshes_mut()[0].visible = false;
        app.workspace.scenes[0].document.scene = Some(super::Arc::new(scene));
        app.workspace.scenes[0].document.hidden_layer_stack = vec![layer_id];

        app.active_context()
            .expect("live test scene")
            .restore_last_hidden_layer(&egui::Context::default());

        let scene = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene");
        assert!(scene.meshes()[0].visible);
        assert!(
            app.workspace.scenes[0].preserve_on_transfer_undo,
            "restoring a layer is user activity that transfer undo must keep"
        );
    }
}
