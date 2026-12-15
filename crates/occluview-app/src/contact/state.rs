//! State of one contact reading: pair, mode, penetration depth, stored fields,
//! and request in flight.

use std::sync::Arc;

use occluview_contact::{
    ContactLaw, ContactScale, ContactStats, CLINICAL, LOAD_MAX_MM, LOAD_MIN_MM, TIGHTNESS,
};
use occluview_core::{Scene, SceneMeshId};
use occluview_render::ContactFieldTexels;

use crate::align::geometry_cache::AlignGeometry;
use crate::contact::worker::{ContactFailure, ContactJobKeys, ContactWorker};

/// Display mode of the reading: articulating-paper marks or the proximity band.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ContactMode {
    #[default]
    /// Articulating-paper marks; only the contact band is painted.
    Marks,
    /// Proximity band: gaps are painted out to the law's far edge.
    Approach,
}

impl ContactMode {
    pub(crate) fn law(self) -> &'static ContactLaw {
        match self {
            Self::Marks => &TIGHTNESS,
            Self::Approach => &CLINICAL,
        }
    }

    pub(crate) fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Marks => crate::i18n::message_id!("contact-mode-marks"),
            Self::Approach => crate::i18n::message_id!("contact-mode-approach"),
        }
    }

    pub(crate) fn hint_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Marks => crate::i18n::message_id!("contact-mode-marks-hint"),
            Self::Approach => crate::i18n::message_id!("contact-mode-approach-hint"),
        }
    }

    pub(crate) const ALL: [Self; 2] = [Self::Marks, Self::Approach];
}

/// The marked layer (subject) and the surface it is read against (antagonist).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContactPair {
    pub(crate) subject: SceneMeshId,
    pub(crate) antagonist: SceneMeshId,
}

/// A submitted job and the pair it measures, matched when the answer returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContactRequest {
    pub(crate) request_id: u64,
    pub(crate) keys: ContactJobKeys,
    pub(crate) pair: ContactPair,
}

/// Status of one reading, mapped to a panel message key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContactStatus {
    Measuring,
    Remeasuring,
    NeedsAntagonist,
    /// The scan wearing the marks is hidden or is not a surface.
    SubjectUnusable,
    /// The surface the reading runs against is hidden or is not a surface.
    AntagonistUnusable,
    /// Neither layer found the other within reach.
    NoOverlap,
    Failed(ContactFailure),
}

impl ContactStatus {
    pub(crate) fn key(self) -> crate::i18n::MessageId {
        match self {
            Self::Measuring => crate::i18n::message_id!("contact-status-measuring"),
            Self::Remeasuring => crate::i18n::message_id!("contact-status-remeasuring"),
            Self::NeedsAntagonist => crate::i18n::message_id!("contact-status-needs-second"),
            Self::SubjectUnusable => crate::i18n::message_id!("contact-status-subject-unusable"),
            Self::AntagonistUnusable => {
                crate::i18n::message_id!("contact-status-antagonist-unusable")
            }
            Self::NoOverlap => crate::i18n::message_id!("contact-status-no-overlap"),
            Self::Failed(ContactFailure::NoSurface) => {
                crate::i18n::message_id!("contact-status-no-surface")
            }
            Self::Failed(ContactFailure::WorkerFailed) => {
                crate::i18n::message_id!("contact-status-worker-failed")
            }
        }
    }
}

/// One layer's measured field: signed values, packed texels, and revision.
pub(crate) struct ContactLayerField {
    pub(crate) layer: SceneMeshId,
    /// Signed millimeters per vertex in the layer's vertex order: negative is
    /// penetration depth, positive a gap, and infinite where unmeasured.
    pub(crate) signed_mm: Arc<Vec<f32>>,
    /// Packed field texels the renderer uploads.
    pub(crate) texels: Arc<ContactFieldTexels>,
    /// Identity of texels; the renderer re-uploads when it changes.
    pub(crate) revision: u64,
}

/// One reading: pair, measurement keys, painted fields, and the worker.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the four flags track independent reading state"
)]
pub(crate) struct ContactState {
    pair: Option<ContactPair>,
    mode: ContactMode,
    load_mm: f64,
    flatten_patches: bool,
    /// A status chosen by a caller rather than produced by a worker result.
    override_active: bool,
    status: Option<ContactStatus>,
    fields: Vec<ContactLayerField>,
    measured: Option<ContactJobKeys>,
    in_flight: Option<ContactRequest>,
    failed: Option<ContactJobKeys>,
    held: bool,
    stats: Option<ContactStats>,
    worker: Option<ContactWorker>,
    geometry: AlignGeometry,
    next_revision: u64,
    details_open: bool,
}

impl Default for ContactState {
    fn default() -> Self {
        Self {
            pair: None,
            mode: ContactMode::Marks,
            load_mm: TIGHTNESS.load_mm,
            flatten_patches: false,
            override_active: false,
            status: None,
            fields: Vec::new(),
            measured: None,
            in_flight: None,
            failed: None,
            held: false,
            stats: None,
            worker: None,
            geometry: AlignGeometry::default(),
            next_revision: 0,
            details_open: false,
        }
    }
}

impl ContactState {
    pub(crate) fn pair(&self) -> Option<ContactPair> {
        self.pair
    }

    pub(crate) fn is_open(&self) -> bool {
        self.pair.is_some()
    }

    pub(crate) fn mode(&self) -> ContactMode {
        self.mode
    }

    /// Penetration depth mapped to the red stop, in millimeters.
    pub(crate) fn load_mm(&self) -> f64 {
        self.load_mm
    }

    pub(crate) fn flatten_patches(&self) -> bool {
        self.flatten_patches
    }

    pub(crate) fn status(&self) -> Option<ContactStatus> {
        self.status
    }

    pub(crate) fn stats(&self) -> Option<ContactStats> {
        self.stats
    }

    pub(crate) fn scale(&self) -> ContactScale {
        ContactScale::new(self.mode.law(), self.load_mm)
    }

    pub(crate) fn field_for(&self, layer: SceneMeshId) -> Option<&ContactLayerField> {
        self.fields.iter().find(|field| field.layer == layer)
    }

    pub(crate) fn fields(&self) -> &[ContactLayerField] {
        &self.fields
    }

    /// Cache for the world-space arrays a measurement needs.
    pub(crate) fn geometry_mut(&mut self) -> &mut AlignGeometry {
        &mut self.geometry
    }

    /// Start a reading of `pair`: reset the stop to the law default, drop fields, set `Measuring`.
    pub(crate) fn open(&mut self, pair: ContactPair) {
        self.pair = Some(pair);
        self.load_mm = self.mode.law().load_mm;
        self.drop_fields();
        self.in_flight = None;
        self.failed = None;
        self.status = Some(ContactStatus::Measuring);
        self.override_active = false;
    }

    /// Close the reading and return its pair; clears fields, request, status, and details.
    pub(crate) fn close(&mut self) -> Option<ContactPair> {
        self.drop_fields();
        self.in_flight = None;
        self.failed = None;
        self.status = None;
        self.override_active = false;
        self.details_open = false;
        self.pair.take()
    }

    pub(crate) fn status_override(&mut self, status: ContactStatus) {
        self.status = Some(status);
        self.override_active = true;
    }

    /// Drop an override set by `status_override`; returns whether one was active.
    /// An unusable status becomes `None`, or `Remeasuring` after dropping stored fields.
    pub(crate) fn clear_status_override(&mut self) -> bool {
        if !self.override_active {
            return false;
        }
        self.override_active = false;
        if matches!(
            self.status,
            Some(ContactStatus::SubjectUnusable | ContactStatus::AntagonistUnusable)
        ) {
            // Hiding leaves geometry and pose unchanged, so the keys rebuild the dropped fields.
            if self.fields.is_empty() {
                self.status = None;
            } else {
                self.drop_fields();
                self.status = Some(ContactStatus::Remeasuring);
            }
        }
        true
    }

    #[cfg(test)]
    pub(crate) fn has_status_override(&self) -> bool {
        self.override_active
    }

    /// Clamp a requested penetration depth to LOAD_MIN_MM..=LOAD_MAX_MM; true if moved.
    pub(crate) fn set_load_mm(&mut self, load_mm: f64) -> bool {
        if !load_mm.is_finite() {
            return false;
        }
        let next = load_mm.clamp(LOAD_MIN_MM, LOAD_MAX_MM);
        let moved = (next - self.load_mm).abs() > f64::EPSILON;
        self.load_mm = next;
        moved
    }

    /// Switch mode and reset the stop to the new law default; returns whether it changed.
    pub(crate) fn set_mode(&mut self, mode: ContactMode) -> bool {
        if self.mode == mode {
            return false;
        }
        self.mode = mode;
        self.load_mm = mode.law().load_mm;
        true
    }

    /// Read against `antagonist`: drop fields, request, refusal; set `Measuring`. True if changed.
    pub(crate) fn set_antagonist(&mut self, antagonist: SceneMeshId) -> bool {
        let Some(pair) = self.pair.as_mut() else {
            return false;
        };
        if pair.antagonist == antagonist {
            return false;
        }
        pair.antagonist = antagonist;
        self.drop_fields();
        self.forget_failure();
        self.in_flight = None;
        self.status = Some(ContactStatus::Measuring);
        self.override_active = false;
        true
    }

    /// Change the patch rule and clear a refusal; returns whether it changed. Stored fields stay.
    pub(crate) fn set_flatten_patches(&mut self, flatten: bool) -> bool {
        if self.flatten_patches == flatten {
            return false;
        }
        self.flatten_patches = flatten;
        self.forget_failure();
        true
    }

    pub(crate) fn mark_submitted(&mut self, request: ContactRequest, status: ContactStatus) {
        self.in_flight = Some(request);
        self.status = Some(status);
        self.override_active = false;
    }

    #[cfg(test)]
    pub(crate) fn pending_request(&self) -> Option<ContactRequest> {
        self.in_flight
    }

    pub(crate) fn matching_request(
        &self,
        request_id: u64,
        keys: ContactJobKeys,
    ) -> Option<ContactRequest> {
        self.in_flight
            .filter(|request| request.request_id == request_id && request.keys == keys)
    }

    /// True when `keys` is not held, measured, in flight, or refused.
    pub(crate) fn needs_measurement(&self, keys: ContactJobKeys) -> bool {
        !self.held
            && self.measured != Some(keys)
            && self.in_flight.is_none_or(|request| request.keys != keys)
            && self.failed != Some(keys)
    }

    /// Store a matching answer; `false` when held or the request is not in flight.
    pub(crate) fn store_measured(
        &mut self,
        request: ContactRequest,
        subject_field: ContactLayerField,
        antagonist_field: ContactLayerField,
        stats: ContactStats,
    ) -> bool {
        if self.held || self.matching_request(request.request_id, request.keys).is_none() {
            return false;
        }
        self.fields.clear();
        self.fields.push(subject_field);
        self.fields.push(antagonist_field);
        self.measured = Some(request.keys);
        self.in_flight = None;
        self.failed = None;
        self.stats = Some(stats);
        self.status = None;
        self.override_active = false;
        true
    }

    /// Release a matching request whose answer was dropped; sets `Remeasuring` unless failed.
    pub(crate) fn mark_answer_dropped(&mut self, request_id: u64, keys: ContactJobKeys) {
        if self.matching_request(request_id, keys).is_none() {
            return;
        }
        self.in_flight = None;
        if !matches!(self.status, Some(ContactStatus::Failed(_))) {
            self.status = Some(ContactStatus::Remeasuring);
            self.override_active = false;
        }
    }

    pub(crate) fn mark_failed(
        &mut self,
        request_id: u64,
        keys: ContactJobKeys,
        failure: ContactFailure,
    ) -> bool {
        if self.matching_request(request_id, keys).is_none() {
            return false;
        }
        self.in_flight = None;
        self.drop_fields();
        self.failed = Some(keys);
        self.status = Some(ContactStatus::Failed(failure));
        self.override_active = false;
        true
    }

    /// Abandon the reading for `keys`: drop fields, refuse `keys`, set `Failed(WorkerFailed)`.
    pub(crate) fn mark_unavailable(&mut self, keys: ContactJobKeys) {
        self.in_flight = None;
        self.drop_fields();
        self.failed = Some(keys);
        self.status = Some(ContactStatus::Failed(ContactFailure::WorkerFailed));
        self.override_active = false;
    }

    /// Next identity for a newly packed field.
    pub(crate) fn take_revision(&mut self) -> u64 {
        self.next_revision = self.next_revision.wrapping_add(1);
        self.next_revision
    }

    pub(crate) fn measured_keys(&self) -> Option<ContactJobKeys> {
        self.measured
    }

    pub(crate) fn in_flight_keys(&self) -> Option<ContactJobKeys> {
        self.in_flight.as_ref().map(|request| request.keys)
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.in_flight.is_some() || self.worker.as_ref().is_some_and(ContactWorker::is_busy)
    }

    pub(crate) fn details_open(&self) -> bool {
        self.details_open
    }

    pub(crate) fn toggle_details(&mut self) {
        self.details_open = !self.details_open;
    }

    /// The worker, started on first use; a failed worker is replaced.
    pub(crate) fn worker_mut(&mut self) -> &mut ContactWorker {
        if self.worker.as_ref().is_some_and(ContactWorker::has_failed) {
            self.worker = None;
        }
        self.worker.get_or_insert_with(ContactWorker::spawn)
    }

    #[cfg(test)]
    pub(crate) fn install_worker_for_tests(&mut self, worker: ContactWorker) {
        self.worker = Some(worker);
    }

    pub(crate) fn worker(&self) -> Option<&ContactWorker> {
        self.worker.as_ref()
    }

    /// Drop the painted fields, their measurement keys, and their statistics.
    pub(crate) fn drop_fields(&mut self) {
        self.fields.clear();
        self.measured = None;
        self.stats = None;
    }

    /// Whether the last status is a failure that offers a retry.
    pub(crate) fn refused(&self) -> bool {
        matches!(self.status, Some(ContactStatus::Failed(_)))
    }

    /// Pause measurement during a hand drag: drops fields and sets `Remeasuring` unless failed.
    pub(crate) fn hold_for_drag(&mut self) {
        if self.held {
            return;
        }
        self.held = true;
        self.drop_fields();
        if !matches!(self.status, Some(ContactStatus::Failed(_))) {
            self.status = Some(ContactStatus::Remeasuring);
            self.override_active = false;
        }
    }

    pub(crate) fn resume_after_drag(&mut self) {
        self.held = false;
    }

    pub(crate) fn forget_failure(&mut self) {
        self.failed = None;
    }

    /// Close the reading when a pair member left the scene; returns the layers to repaint.
    pub(crate) fn forget_missing(&mut self, scene: &Scene) -> Vec<SceneMeshId> {
        let Some(pair) = self.pair else {
            return Vec::new();
        };
        let present = |id: SceneMeshId| scene.meshes().iter().any(|entry| entry.id() == id);
        if present(pair.subject) && present(pair.antagonist) {
            return Vec::new();
        }
        let mut orphaned = Vec::new();
        if present(pair.subject) {
            orphaned.push(pair.subject);
        }
        for field in &self.fields {
            if !orphaned.contains(&field.layer) {
                orphaned.push(field.layer);
            }
        }
        self.close();
        orphaned
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
