//! Contact readings for one viewport: open and close a pair, keep the reading
//! in step with the scene, submit measurements, and turn answers into per-layer
//! paint sources. The reading's state and worker live in `crate::contact`.
//!
//! The strip, details popover, and pointer readout live in `bar`, `details`, and
//! `hover`.

mod bar;
mod details;
mod hover;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod layout_tests;

pub(in crate::app) use bar::occupied_contact_bar_rect;
pub(in crate::app) use details::contact_details_rect;

use std::sync::Arc;

use eframe::egui;
use occluview_contact::ContactLengthUnit;
use occluview_core::{Scene, SceneMesh, SceneMeshId};
use occluview_render::{
    ContactFieldTexels, ContactPaintSource, GpuMeshUniform, PreparedSceneSource,
    PreparedSceneTopology, PreparedSceneUpdate,
};

use super::SceneContext;
use crate::app_settings::UnitDisplay;
use crate::contact::worker::{ContactCompletion, ContactFailure, ContactJob, ContactOutcome};
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use crate::contact::state::{
    ContactLayerField, ContactPair, ContactRequest, ContactState, ContactStatus,
};
use crate::contact::{
    can_read_contacts, contact_job_keys, is_measurable_surface, CONTACT_FIELD_TEXTURE_WIDTH,
};

impl SceneContext<'_> {
    pub(super) fn apply_contact_context_action(
        &mut self,
        scene: &Scene,
        request: LayerContextRequest,
    ) {
        let Some(entry) = scene.meshes().get(request.index) else {
            return;
        };
        if entry.id() != request.layer_id {
            return;
        }
        match request.action {
            LayerContextAction::Contacts => {
                let label = crate::layers_overlay::layer_label(
                    &self.document.current_paths,
                    entry,
                    request.index,
                    &self.ui.locale,
                );
                if self.begin_contacts_from_layer(scene, request.layer_id) {
                    self.scene_ui.status_message = Some(self.ui.locale.tr_with(
                        crate::i18n::message_id!("contact-opened"),
                        &[("label", &label)],
                    ));
                }
            }
            LayerContextAction::HideContacts
                if self.tools.contacts.is_open() =>
            {
                let ctx = self.ui.repaint_ctx.clone();
                self.close_contacts(&ctx);
                self.scene_ui.status_message = Some(
                    self.ui
                        .locale
                        .tr(crate::i18n::message_id!("contact-closed")),
                );
            }
            _ => {}
        }
    }

    pub(super) fn begin_contacts_from_layer(&mut self, scene: &Scene, layer: SceneMeshId) -> bool {
        let Some(antagonist) = crate::contact::antagonist_for(scene, layer) else {
            // The scene may have changed since the menu was drawn.
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("contact-status-needs-second")),
            );
            return false;
        };
        // Contact and deviation overlays are mutually exclusive.
        if self.tools.align.settings.show_deviation
            || !matches!(
                self.tools.align.overlay,
                super::align::display::AlignOverlay::Nothing
            )
        {
            self.tools.align.settings.show_deviation = false;
            self.clear_deviation_overlay();
        }
        self.tools.contacts.open(ContactPair {
            subject: layer,
            antagonist,
        });
        self.submit_contacts_job();
        true
    }

    pub(super) fn close_contacts(&mut self, ctx: &egui::Context) {
        if self.tools.contacts.close().is_none() {
            return;
        }
        if let Some(worker) = self.tools.contacts.worker() {
            worker.bump_generation();
        }
        // Re-prepare layers without the contact fields.
        self.mark_scene_materials_changed();
        ctx.request_repaint();
    }

    /// Change the patch rule; stored fields are dropped and the reading is measured again.
    pub(super) fn set_contacts_flatten_patches(&mut self, next: bool) {
        if !self.tools.contacts.set_flatten_patches(next) {
            return;
        }
        self.tools.contacts.drop_fields();
        self.mark_scene_materials_changed();
        self.submit_contacts_job();
    }

    pub(super) fn sync_contacts_with_scene(&mut self, ctx: &egui::Context) {
        if !self.tools.contacts.is_open() {
            return;
        }
        let Some(scene) = self.document.scene.clone() else {
            self.close_contacts(ctx);
            return;
        };
        let orphaned = self.tools.contacts.forget_missing(&scene);
        if !orphaned.is_empty() {
            self.mark_scene_materials_changed();
            ctx.request_repaint();
            return;
        }
        let Some(pair) = self.tools.contacts.pair() else {
            return;
        };
        // Defer measurement until a hand drag ends.
        if self.align_hand_drag_active() {
            self.tools.contacts.hold_for_drag();
            return;
        }
        self.tools.contacts.resume_after_drag();
        if !is_measurable_surface(&scene, pair.subject) {
            self.tools
                .contacts
                .status_override(ContactStatus::SubjectUnusable);
            return;
        }
        if !can_read_contacts(&scene, pair.antagonist) {
            self.tools
                .contacts
                .status_override(ContactStatus::AntagonistUnusable);
            return;
        }
        // Clear a stale unusable status before deciding on a new measurement.
        if self.tools.contacts.clear_status_override() {
            ctx.request_repaint();
        }
        let Some(keys) = contact_job_keys(&scene, pair, self.tools.contacts.flatten_patches())
        else {
            return;
        };
        if !self.tools.contacts.needs_measurement(keys) {
            return;
        }
        // Remove stale fields before submitting the replacement measurement.
        let had_measurement = self.tools.contacts.measured_keys().is_some();
        if had_measurement {
            self.tools.contacts.drop_fields();
            self.mark_scene_materials_changed();
        }
        self.submit_contacts_job();
    }

    /// Close the reading on Escape, unless a dialog or bridge split owns the key.
    pub(super) fn handle_contact_escape(&mut self, ctx: &egui::Context) {
        if !self.tools.contacts.is_open()
            || self.ui.modal_dialog_open()
            || self.tools.bridge_split_active()
        {
            return;
        }
        // Escape closes the details popover first, then the reading.
        if self.tools.contacts.details_open() {
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.tools.contacts.toggle_details();
                ctx.request_repaint();
            }
            return;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.close_contacts(ctx);
        }
    }

    fn align_hand_drag_active(&self) -> bool {
        self.tools.align.drag.is_some()
    }

    pub(super) fn submit_contacts_job(&mut self) {
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let Some(pair) = self.tools.contacts.pair() else {
            return;
        };
        let flatten = self.tools.contacts.flatten_patches();
        let Some(keys) = contact_job_keys(&scene, pair, flatten) else {
            // The pair became invalid between reconciliation and submit.
            self.tools
                .contacts
                .status_override(ContactStatus::NeedsAntagonist);
            return;
        };
        let (Some(subject), Some(antagonist)) = (
            scene
                .meshes()
                .iter()
                .find(|entry| entry.id() == pair.subject),
            scene
                .meshes()
                .iter()
                .find(|entry| entry.id() == pair.antagonist),
        ) else {
            return;
        };

        let geometry = self.tools.contacts.geometry_mut();
        let subject_positions = geometry.world_positions(subject);
        let subject_indices = geometry.indices(subject);
        let antagonist_positions = geometry.world_positions(antagonist);
        let antagonist_indices = geometry.indices(antagonist);

        let status = if self.tools.contacts.measured_keys().is_some() {
            ContactStatus::Remeasuring
        } else {
            ContactStatus::Measuring
        };
        let worker = self.tools.contacts.worker_mut();
        let generation = worker.generation();
        let submitted = worker.submit(ContactJob {
            generation,
            request_id: 0,
            keys,
            subject_positions,
            subject_indices,
            antagonist_positions,
            antagonist_indices,
            settings: occluview_contact::ContactSettings {
                search_radius_mm: occluview_contact::SEARCH_RADIUS_MM,
                flatten_patches: flatten,
            },
        });
        let Some(request_id) = submitted else {
            tracing::warn!("contact reading could not be submitted to its worker");
            self.tools.contacts.mark_unavailable(keys);
            return;
        };
        self.tools
            .contacts
            .mark_submitted(ContactRequest { request_id, keys, pair }, status);
    }

    fn completion_still_describes_the_scene(&self, request: &ContactRequest) -> bool {
        let Some(scene) = self.document.scene.as_ref() else {
            return false;
        };
        let flatten = request.keys.flatten_patches;
        contact_job_keys(scene, request.pair, flatten).is_some_and(|live| live == request.keys)
    }

    pub(super) fn drain_contacts_worker(&mut self, ctx: &egui::Context) {
        let Some((completions, worker_failed)) = self.tools.contacts.worker().map(|worker| {
            let completions = worker.drain();
            (completions, worker.has_failed())
        }) else {
            return;
        };
        if completions.is_empty() {
            self.release_a_reading_whose_worker_died(worker_failed, ctx);
            return;
        }
        let mut accepted = false;
        for completion in completions {
            accepted |= self.apply_contacts_completion(completion);
        }
        if accepted {
            self.mark_scene_materials_changed();
            ctx.request_repaint();
        }
        self.release_a_reading_whose_worker_died(worker_failed, ctx);
    }

    /// Applies one completion. Returns whether it changed the reading; false when it
    /// belongs to no live request.
    fn apply_contacts_completion(&mut self, completion: ContactCompletion) -> bool {
        let Some(request) = self
            .tools
            .contacts
            .matching_request(completion.request_id, completion.keys)
        else {
            return false;
        };
        if !self.completion_still_describes_the_scene(&request) {
            self.tools
                .contacts
                .mark_answer_dropped(request.request_id, request.keys);
            return true;
        }
        match completion.outcome {
            ContactOutcome::Measured {
                subject_signed_mm,
                antagonist_signed_mm,
                stats,
                diagnostics,
            } => {
                tracing::debug!(
                    subject_verts = diagnostics.subject_verts,
                    antagonist_verts = diagnostics.antagonist_verts,
                    subject_measured = diagnostics.subject_measured,
                    subject_penetrating = diagnostics.subject_penetrating,
                    worker_ms = diagnostics.worker_ms,
                    contacts = stats.contacts,
                    "contact field applied"
                );
                // Pack to the limit wgpu granted; it refuses a texture above that size.
                let texture_limit = self.render.granted_texture_dimension();
                let Some((subject_field, antagonist_field)) = pack_fields(
                    &mut self.tools.contacts,
                    request.pair,
                    subject_signed_mm,
                    antagonist_signed_mm,
                    texture_limit,
                ) else {
                    self.tools.contacts.mark_failed(
                        request.request_id,
                        request.keys,
                        ContactFailure::WorkerFailed,
                    );
                    return true;
                };
                if !self.tools.contacts.store_measured(
                    request,
                    subject_field,
                    antagonist_field,
                    stats,
                ) {
                    // A hand drag refuses matching measurements; release this
                    // answer or its request stays in flight.
                    self.tools
                        .contacts
                        .mark_answer_dropped(request.request_id, request.keys);
                    return true;
                }
                if diagnostics.subject_measured == 0 && diagnostics.antagonist_measured == 0 {
                    self.tools
                        .contacts
                        .status_override(ContactStatus::NoOverlap);
                }
                true
            }
            ContactOutcome::Failed(failure) => {
                self.tools
                    .contacts
                    .mark_failed(request.request_id, request.keys, failure)
            }
        }
    }

    fn release_a_reading_whose_worker_died(&mut self, worker_failed: bool, ctx: &egui::Context) {
        if !worker_failed {
            return;
        }
        let Some(keys) = self.tools.contacts.in_flight_keys() else {
            return;
        };
        tracing::warn!("contact worker is unusable; releasing the pending reading");
        self.tools.contacts.mark_unavailable(keys);
        ctx.request_repaint();
    }

    pub(super) fn prepared_scene_sources<'a>(
        &self,
        scene: &'a Scene,
    ) -> Vec<PreparedSceneSource<'a>> {
        scene
            .meshes()
            .iter()
            .map(|entry| {
                let (uniform, contact) = self.prepared_layer_paint(entry);
                PreparedSceneSource {
                    mesh: &entry.mesh,
                    uniform,
                    visible: entry.visible,
                    wireframe: entry.wireframe,
                    contact,
                }
            })
            .collect()
    }

    pub(super) fn prepared_scene_updates(
        &self,
        scene: &Scene,
    ) -> Vec<PreparedSceneUpdate> {
        scene
            .meshes()
            .iter()
            .map(|entry| {
                let (uniform, contact) = self.prepared_layer_paint(entry);
                PreparedSceneUpdate {
                    topology: PreparedSceneTopology::from_mesh(&entry.mesh),
                    uniform,
                    visible: entry.visible,
                    wireframe: entry.wireframe,
                    contact,
                }
            })
            .collect()
    }

    /// Per-layer uniform and contact paint source for `entry`.
    fn prepared_layer_paint(
        &self,
        entry: &SceneMesh,
    ) -> (GpuMeshUniform, Option<ContactPaintSource>) {
        let scale = self.tools.contacts.scale();
        let field = self.tools.contacts.field_for(entry.id());
        let mut uniform = super::render::contact::scene_mesh_uniform_with_contact(
            entry,
            field.map(|_| &scale),
            field_texel_width(field),
        );
        uniform.opacity = self.displayed_opacity(entry.id(), uniform.opacity);
        (uniform, field.map(contact_paint))
    }
}

/// Length unit for contact readouts, following the ruler and scale bar.
fn contact_length_unit(unit: UnitDisplay) -> ContactLengthUnit {
    match unit {
        UnitDisplay::Millimeters => ContactLengthUnit::Millimeters,
        UnitDisplay::Inches => ContactLengthUnit::Inches,
    }
}

pub(super) fn status_hint_key(status: ContactStatus) -> crate::i18n::MessageId {
    match status {
        ContactStatus::Measuring => crate::i18n::message_id!("contact-status-measuring-hint"),
        // A drag, a moved scene, or a discarded answer leaves a measurement owed.
        ContactStatus::Remeasuring => {
            crate::i18n::message_id!("contact-status-remeasuring-hint")
        }
        ContactStatus::NeedsAntagonist => {
            crate::i18n::message_id!("contact-status-needs-second-hint")
        }
        ContactStatus::SubjectUnusable => {
            crate::i18n::message_id!("contact-status-subject-unusable-hint")
        }
        ContactStatus::AntagonistUnusable => {
            crate::i18n::message_id!("contact-status-antagonist-unusable-hint")
        }
        ContactStatus::NoOverlap => crate::i18n::message_id!("contact-status-no-overlap-hint"),
        ContactStatus::Failed(_) => crate::i18n::message_id!("contact-status-failed-hint"),
    }
}

fn pack_fields(
    state: &mut ContactState,
    pair: ContactPair,
    subject_signed_mm: Vec<f32>,
    antagonist_signed_mm: Vec<f32>,
    texture_limit: u32,
) -> Option<(ContactLayerField, ContactLayerField)> {
    let subject_texels = pack_contact_field(&subject_signed_mm, texture_limit)?;
    let antagonist_texels = pack_contact_field(&antagonist_signed_mm, texture_limit)?;
    let subject_revision = state.take_revision();
    let antagonist_revision = state.take_revision();
    Some((
        ContactLayerField {
            layer: pair.subject,
            signed_mm: Arc::new(subject_signed_mm),
            texels: subject_texels,
            revision: subject_revision,
        },
        ContactLayerField {
            layer: pair.antagonist,
            signed_mm: Arc::new(antagonist_signed_mm),
            texels: antagonist_texels,
            revision: antagonist_revision,
        },
    ))
}

fn contact_paint(field: &ContactLayerField) -> ContactPaintSource {
    ContactPaintSource::new(Arc::clone(&field.texels), field.revision)
}

fn field_texel_width(field: Option<&ContactLayerField>) -> u32 {
    field.map_or(CONTACT_FIELD_TEXTURE_WIDTH, |field| field.texels.width)
}

/// Pack one field. `texture_limit` is the granted `max_texture_dimension_2d`.
fn pack_contact_field(values: &[f32], texture_limit: u32) -> Option<Arc<ContactFieldTexels>> {
    let width = crate::contact::contact_field_width(values.len(), texture_limit)?;
    let packed = occluview_contact::pack_field_texels(values, width);
    ContactFieldTexels::new(packed.rgba, packed.width, packed.height).map(Arc::new)
}
