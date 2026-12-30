//! State of one contact reading.

use std::sync::Arc;

use occluview_contact::{
    CLINICAL, ContactLaw, ContactScale, ContactStats, LOAD_MAX_MM, LOAD_MIN_MM, TIGHTNESS,
};
use occluview_core::{Scene, SceneMeshId};
use occluview_render::ContactFieldTexels;

use crate::align::geometry_cache::AlignGeometry;
use crate::contact::worker::{ContactFailure, ContactJobKeys, ContactWorker};

#[cfg(any(test, feature = "test-support"))]
mod test_support;

/// Reading style: articulating-paper marks or the wider proximity approach band.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactMode {
    #[default]
    /// Articulating-paper marks; only the contact band is painted.
    Marks,
    /// Proximity band: gaps are painted out to the law's far edge.
    Approach,
}

impl ContactMode {
    /// Contact law that classifies and scales readings for this mode.
    pub fn law(self) -> &'static ContactLaw {
        match self {
            Self::Marks => &TIGHTNESS,
            Self::Approach => &CLINICAL,
        }
    }

    /// Localization key for the mode name.
    pub fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Marks => crate::i18n::message_id!("contact-mode-marks"),
            Self::Approach => crate::i18n::message_id!("contact-mode-approach"),
        }
    }

    /// Localization key for the mode's explanatory hint.
    pub fn hint_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Marks => crate::i18n::message_id!("contact-mode-marks-hint"),
            Self::Approach => crate::i18n::message_id!("contact-mode-approach-hint"),
        }
    }

    /// Every contact mode in menu order.
    pub const ALL: [Self; 2] = [Self::Marks, Self::Approach];
}

/// The subject and antagonist layers of a contact reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactPair {
    /// Layer that wears the contact marks and is painted as the subject.
    pub subject: SceneMeshId,
    /// Opposing layer the subject is measured against.
    pub antagonist: SceneMeshId,
}

/// Measurement job in flight, including the caller-visible identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactRequest {
    /// Unique identifier assigned by the worker on submission.
    pub request_id: u64,
    /// Geometry, pose, and option identity of the requested measurement.
    pub keys: ContactJobKeys,
    /// Pair of layers being measured.
    pub pair: ContactPair,
}

/// Lifecycle and usability state of the open contact reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactStatus {
    /// A measurement job has been submitted for the current pair.
    Measuring,
    /// Previous field was dropped and a replacement measurement is owed.
    Remeasuring,
    /// No usable opposing scan was found to measure against.
    NeedsAntagonist,
    /// The scan wearing the marks is hidden or is not a surface.
    SubjectUnusable,
    /// The surface the reading runs against is hidden or is not a surface.
    AntagonistUnusable,
    /// Neither layer found the other within reach.
    NoOverlap,
    /// The job failed with the given reason.
    Failed(ContactFailure),
}

impl ContactStatus {
    /// Localization key describing this status.
    pub fn key(self) -> crate::i18n::MessageId {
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

/// Packed contact field and paint metadata for one layer of the pair.
pub struct ContactLayerField {
    /// Scene layer this field is painted on.
    pub layer: SceneMeshId,
    /// Signed millimeters per vertex: negative penetration, positive gap, infinite unmeasured.
    pub signed_mm: Arc<Vec<f32>>,
    /// Packed field texels uploaded when painting this layer.
    pub texels: Arc<ContactFieldTexels>,
    /// Revision tag passed with the painted field to detect changes.
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ContactFlags(u8);

impl ContactFlags {
    const FLATTEN_PATCHES: Self = Self(1 << 0);
    const OVERRIDE_ACTIVE: Self = Self(1 << 1);
    const HELD: Self = Self(1 << 2);
    const DETAILS_OPEN: Self = Self(1 << 3);

    const fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }

    fn insert(&mut self, flag: Self) {
        self.0 |= flag.0;
    }

    fn remove(&mut self, flag: Self) {
        self.0 &= !flag.0;
    }

    fn set(&mut self, flag: Self, value: bool) {
        if value {
            self.insert(flag);
        } else {
            self.remove(flag);
        }
    }

    fn toggle(&mut self, flag: Self) {
        self.0 ^= flag.0;
    }
}

/// Per-scene contact reading state, including the active pair and worker.
pub struct ContactState {
    pair: Option<ContactPair>,
    mode: ContactMode,
    load_mm: f64,
    flags: ContactFlags,
    status: Option<ContactStatus>,
    fields: Vec<ContactLayerField>,
    measured: Option<ContactJobKeys>,
    in_flight: Option<ContactRequest>,
    failed: Option<ContactJobKeys>,
    failure: Option<ContactFailure>,
    stats: Option<ContactStats>,
    worker: Option<ContactWorker>,
    geometry: AlignGeometry,
    next_revision: u64,
}

impl Default for ContactState {
    fn default() -> Self {
        Self {
            pair: None,
            mode: ContactMode::Marks,
            load_mm: TIGHTNESS.load_mm,
            flags: ContactFlags::default(),
            status: None,
            fields: Vec::new(),
            measured: None,
            in_flight: None,
            failed: None,
            failure: None,
            stats: None,
            worker: None,
            geometry: AlignGeometry::default(),
            next_revision: 0,
        }
    }
}

impl ContactState {
    /// Subject and antagonist of the open reading, if any.
    pub fn pair(&self) -> Option<ContactPair> {
        self.pair
    }

    /// Whether a contact reading is currently open.
    pub fn is_open(&self) -> bool {
        self.pair.is_some()
    }

    /// Active contact display and classification mode.
    pub fn mode(&self) -> ContactMode {
        self.mode
    }

    /// Penetration depth mapped to the red stop, in millimeters.
    pub fn load_mm(&self) -> f64 {
        self.load_mm
    }

    /// Whether each contact patch is flattened to its deepest point.
    pub fn flatten_patches(&self) -> bool {
        self.flags.contains(ContactFlags::FLATTEN_PATCHES)
    }

    /// Current status shown to the operator, if any.
    pub fn status(&self) -> Option<ContactStatus> {
        self.status
    }

    /// Aggregate statistics for the stored fields, if measured.
    pub fn stats(&self) -> Option<ContactStats> {
        self.stats
    }

    /// Color scale derived from the active mode and load depth stop.
    pub fn scale(&self) -> ContactScale {
        ContactScale::new(self.mode.law(), self.load_mm)
    }

    /// Stored field painted on `layer`, if this pair measured it.
    pub fn field_for(&self, layer: SceneMeshId) -> Option<&ContactLayerField> {
        self.fields.iter().find(|field| field.layer == layer)
    }

    /// Stored fields for the measured subject and antagonist layers.
    pub fn fields(&self) -> &[ContactLayerField] {
        &self.fields
    }

    /// Mutable access to the cached geometry used to build measurement inputs.
    pub fn geometry_mut(&mut self) -> &mut AlignGeometry {
        &mut self.geometry
    }

    /// Start a reading of `pair`: reset the stop to the law default, drop fields, set `Measuring`.
    pub fn open(&mut self, pair: ContactPair) {
        self.pair = Some(pair);
        self.load_mm = self.mode.law().load_mm;
        self.drop_fields();
        self.in_flight = None;
        self.failed = None;
        self.failure = None;
        self.flags.remove(ContactFlags::HELD);
        self.status = Some(ContactStatus::Measuring);
        self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
    }

    /// Close the reading, clear its transient state, and return the pair.
    pub fn close(&mut self) -> Option<ContactPair> {
        self.drop_fields();
        self.in_flight = None;
        self.failed = None;
        self.failure = None;
        self.status = None;
        self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
        self.flags.remove(ContactFlags::HELD);
        self.flags.remove(ContactFlags::DETAILS_OPEN);
        self.pair.take()
    }

    /// Set an externally driven status, such as a hidden layer, until cleared.
    pub fn status_override(&mut self, status: ContactStatus) {
        self.status = Some(status);
        self.flags.insert(ContactFlags::OVERRIDE_ACTIVE);
    }

    /// Drop an override set by `status_override`; returns whether one was active.
    pub fn clear_status_override(&mut self) -> bool {
        if !self.flags.contains(ContactFlags::OVERRIDE_ACTIVE) {
            return false;
        }
        self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
        if matches!(
            self.status,
            Some(ContactStatus::SubjectUnusable | ContactStatus::AntagonistUnusable)
        ) {
            // Hiding leaves geometry and pose unchanged, so the keys rebuild the dropped fields.
            if self.fields.is_empty() {
                self.status = self
                    .in_flight
                    .is_none()
                    .then_some(self.failure)
                    .flatten()
                    .map(ContactStatus::Failed);
            } else {
                self.drop_fields();
                self.status = Some(ContactStatus::Remeasuring);
            }
        }
        true
    }

    /// Clamp a requested penetration depth to `LOAD_MIN_MM..=LOAD_MAX_MM`; true if moved.
    pub fn set_load_mm(&mut self, load_mm: f64) -> bool {
        if !load_mm.is_finite() {
            return false;
        }
        let next = load_mm.clamp(LOAD_MIN_MM, LOAD_MAX_MM);
        let moved = (next - self.load_mm).abs() > f64::EPSILON;
        self.load_mm = next;
        moved
    }

    /// Switch contact mode and reset the depth stop to the new law; true if changed.
    pub fn set_mode(&mut self, mode: ContactMode) -> bool {
        if self.mode == mode {
            return false;
        }
        self.mode = mode;
        self.load_mm = mode.law().load_mm;
        true
    }

    /// Replace the antagonist, dropping the old field; true when the pair changed.
    pub fn set_antagonist(&mut self, antagonist: SceneMeshId) -> bool {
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
        self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
        true
    }

    /// Set patch flattening and clear a prior failure; true when the setting changed.
    pub fn set_flatten_patches(&mut self, flatten: bool) -> bool {
        if self.flatten_patches() == flatten {
            return false;
        }
        self.flags.set(ContactFlags::FLATTEN_PATCHES, flatten);
        self.forget_failure();
        true
    }

    /// Record the submitted request and the status to show while it runs.
    pub fn mark_submitted(&mut self, request: ContactRequest, status: ContactStatus) {
        self.in_flight = Some(request);
        self.status = Some(status);
        self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
    }

    /// The in-flight request when identifier and keys both match.
    pub fn matching_request(
        &self,
        request_id: u64,
        keys: ContactJobKeys,
    ) -> Option<ContactRequest> {
        self.in_flight
            .filter(|request| request.request_id == request_id && request.keys == keys)
    }

    /// True when no hold, stored measurement, running request, or failure covers `keys`.
    pub fn needs_measurement(&self, keys: ContactJobKeys) -> bool {
        !self.flags.contains(ContactFlags::HELD)
            && self.measured != Some(keys)
            && self.in_flight.is_none_or(|request| request.keys != keys)
            && self.failed != Some(keys)
    }

    /// Store a matching answer; `false` when held or the request is not in flight.
    pub fn store_measured(
        &mut self,
        request: ContactRequest,
        subject_field: ContactLayerField,
        antagonist_field: ContactLayerField,
        stats: ContactStats,
    ) -> bool {
        if self.flags.contains(ContactFlags::HELD)
            || self
                .matching_request(request.request_id, request.keys)
                .is_none()
        {
            return false;
        }
        self.fields.clear();
        self.fields.push(subject_field);
        self.fields.push(antagonist_field);
        self.measured = Some(request.keys);
        self.in_flight = None;
        self.failed = None;
        self.failure = None;
        self.stats = Some(stats);
        self.status = None;
        self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
        true
    }

    /// Release a matching request whose answer was dropped; sets `Remeasuring` unless failed.
    pub fn mark_answer_dropped(&mut self, request_id: u64, keys: ContactJobKeys) {
        if self.matching_request(request_id, keys).is_none() {
            return;
        }
        self.in_flight = None;
        // A failure still recorded blocks its retry, so it stays the thing to show.
        self.status = Some(
            self.failure
                .map_or(ContactStatus::Remeasuring, ContactStatus::Failed),
        );
        self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
    }

    /// Record a failure for the matching in-flight request, drop fields, and return
    /// whether the request matched.
    pub fn mark_failed(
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
        self.failure = Some(failure);
        self.status = Some(ContactStatus::Failed(failure));
        self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
        true
    }

    /// Record `WorkerFailed` for `keys`, dropping the pending request and fields.
    pub fn mark_unavailable(&mut self, keys: ContactJobKeys) {
        self.in_flight = None;
        self.drop_fields();
        self.failed = Some(keys);
        self.failure = Some(ContactFailure::WorkerFailed);
        self.status = Some(ContactStatus::Failed(ContactFailure::WorkerFailed));
        self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
    }

    /// Allocate the next render revision for a freshly packed field.
    pub fn take_revision(&mut self) -> u64 {
        self.next_revision = self.next_revision.wrapping_add(1);
        self.next_revision
    }

    /// Keys of the stored successful measurement, if any.
    pub fn measured_keys(&self) -> Option<ContactJobKeys> {
        self.measured
    }

    /// Keys of the request currently in flight, if any.
    pub fn in_flight_keys(&self) -> Option<ContactJobKeys> {
        self.in_flight.as_ref().map(|request| request.keys)
    }

    /// Whether a request is pending or the worker is still running a job.
    pub fn is_busy(&self) -> bool {
        self.in_flight.is_some() || self.worker.as_ref().is_some_and(ContactWorker::is_busy)
    }

    /// Whether the contact details panel is open.
    pub fn details_open(&self) -> bool {
        self.flags.contains(ContactFlags::DETAILS_OPEN)
    }

    /// Open or close the contact details panel.
    pub fn toggle_details(&mut self) {
        self.flags.toggle(ContactFlags::DETAILS_OPEN);
    }

    /// The worker, started on first use; a failed worker is replaced.
    pub fn worker_mut(&mut self) -> &mut ContactWorker {
        if self.worker.as_ref().is_some_and(ContactWorker::has_failed) {
            self.worker = None;
        }
        self.worker.get_or_insert_with(ContactWorker::spawn)
    }

    /// The measurement worker after it has been started.
    pub fn worker(&self) -> Option<&ContactWorker> {
        self.worker.as_ref()
    }

    /// Discard stored fields, measured keys, and statistics.
    pub fn drop_fields(&mut self) {
        self.fields.clear();
        self.measured = None;
        self.stats = None;
    }

    /// Whether a worker failure is recorded as the current status.
    pub fn refused(&self) -> bool {
        matches!(self.status, Some(ContactStatus::Failed(_)))
    }

    /// Pause measurement during a hand drag: drops fields and sets `Remeasuring` unless failed.
    pub fn hold_for_drag(&mut self) {
        if self.flags.contains(ContactFlags::HELD) {
            return;
        }
        self.flags.insert(ContactFlags::HELD);
        self.drop_fields();
        if !matches!(self.status, Some(ContactStatus::Failed(_))) {
            self.status = Some(ContactStatus::Remeasuring);
            self.flags.remove(ContactFlags::OVERRIDE_ACTIVE);
        }
    }

    /// Clear the hand-drag hold so measurement can resume.
    pub fn resume_after_drag(&mut self) {
        self.flags.remove(ContactFlags::HELD);
    }

    /// Clear the recorded failure keys and reason so a retry is allowed.
    pub fn forget_failure(&mut self) {
        self.failed = None;
        self.failure = None;
        if self.refused() {
            self.status = Some(ContactStatus::Remeasuring);
        }
    }

    /// Close the reading when a pair member left the scene; returns the layers to repaint.
    pub fn forget_missing(&mut self, scene: &Scene) -> Vec<SceneMeshId> {
        let Some(pair) = self.pair else {
            return Vec::new();
        };
        let present = |id: SceneMeshId| scene.meshes().iter().any(|entry| entry.id() == id);
        if present(pair.subject) && present(pair.antagonist) {
            return Vec::new();
        }
        let mut orphaned = Vec::new();
        for layer in [pair.subject, pair.antagonist] {
            if present(layer) && !orphaned.contains(&layer) {
                orphaned.push(layer);
            }
        }
        for field in &self.fields {
            if present(field.layer) && !orphaned.contains(&field.layer) {
                orphaned.push(field.layer);
            }
        }
        self.close();
        orphaned
    }
}

#[cfg(test)]
mod tests;
