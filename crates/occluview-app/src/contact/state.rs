//! Contact state, request identity, and display helpers.

use occluview_contact::{
    ContactLaw, ContactScale, ContactStats, CLINICAL, LOAD_MAX_MM, LOAD_MIN_MM, TIGHTNESS,
};
use occluview_core::{Scene, SceneMeshId};
use occluview_render::ContactFieldTexels;
use std::sync::Arc;

use crate::align::align_geometry::AlignGeometry;
use crate::contact::worker::{ContactFailure, ContactJobKeys, ContactWorker};

pub(crate) use super::packing::{contact_field_width, world_soup, CONTACT_FIELD_TEXTURE_WIDTH};
pub(crate) use super::readout::{field_value_at, reading_of};
pub(crate) use super::selection::{
    antagonist_candidates, antagonist_for, can_read_contacts, contact_job_keys,
};

/// Which contact display law is active.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ContactMode {
    /// Where the surfaces meet, coloured by how hard. The default.
    #[default]
    Marks,
    /// How close the antagonist is everywhere, load included.
    Approach,
}

impl ContactMode {
    /// The colour law this reading paints with.
    pub(crate) fn law(self) -> &'static ContactLaw {
        match self {
            Self::Marks => &TIGHTNESS,
            Self::Approach => &CLINICAL,
        }
    }

    /// Catalog key for the label on the mode button.
    pub(crate) fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Marks => crate::i18n::message_id!("contact-mode-marks"),
            Self::Approach => crate::i18n::message_id!("contact-mode-approach"),
        }
    }

    /// Catalog key for the one line explaining what the mode is for.
    pub(crate) fn hint_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Marks => crate::i18n::message_id!("contact-mode-marks-hint"),
            Self::Approach => crate::i18n::message_id!("contact-mode-approach-hint"),
        }
    }

    /// Both modes, in the order the panel offers them.
    pub(crate) const ALL: [Self; 2] = [Self::Marks, Self::Approach];
}

/// Which two scans a contact reading runs between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContactPair {
    /// The scan wearing the marks.
    pub(crate) subject: SceneMeshId,
    /// The scan it is measured against.
    pub(crate) antagonist: SceneMeshId,
}

/// A submitted contact measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContactRequest {
    pub(crate) id: u64,
    pub(crate) keys: ContactJobKeys,
    pub(crate) pair: ContactPair,
}

/// What the panel is currently saying.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContactStatus {
    /// A job is in flight.
    Measuring,
    /// The scene changed under a finished reading and it is being re-measured.
    Remeasuring,
    /// Nothing in the scene can be measured against.
    NeedsAntagonist,
    /// The scan wearing the marks is hidden or is not a surface any more, so
    /// the reading is on hold.
    SubjectUnusable,
    /// The surface the reading runs against is hidden or is not a surface.
    AntagonistUnusable,
    /// Every vertex was outside the search radius: the two surfaces are simply
    /// further apart than a contact reading reaches.
    NoOverlap,
    /// The job produced nothing trustworthy.
    Failed(ContactFailure),
}

impl ContactStatus {
    /// Catalog key for this status.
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

/// One layer's measured values and packed viewport texture.
pub(crate) struct ContactLayerField {
    /// The layer this field belongs to.
    pub(crate) layer: SceneMeshId,
    /// Signed millimetres per vertex, in the layer's own vertex order.
    pub(crate) signed_mm: Arc<Vec<f32>>,
    /// The same field packed for the GPU.
    pub(crate) texels: Arc<ContactFieldTexels>,
    /// Monotone identity of `texels`. Changes exactly when the field changes.
    pub(crate) revision: u64,
}

/// The contact view: what it is showing, and how it is set.
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct ContactState {
    pair: Option<ContactPair>,
    mode: ContactMode,
    load_mm: f64,
    /// Whether each connected penetration patch is collapsed to its peak.
    flatten_patches: bool,
    /// Whether the status on screen explains an unusable side rather than a
    /// measurement. Cleared as soon as both sides are readable again.
    unusable_override: bool,
    status: Option<ContactStatus>,
    /// The fields on screen, at most one per layer and never more than the two
    /// participants.
    fields: Vec<ContactLayerField>,
    /// The keys the on-screen fields were measured from.
    measured: Option<ContactJobKeys>,
    in_flight: Option<ContactRequest>,
    /// The keys of the last failed request.
    failed: Option<ContactJobKeys>,
    /// Whether measurement is held while a scan is dragged by hand.
    held: bool,
    /// What the last measurement found, for the panel's numbers.
    stats: Option<ContactStats>,
    worker: Option<ContactWorker>,
    /// Prepared worker arrays keyed by geometry and pose.
    pub(crate) geometry: AlignGeometry,
    next_revision: u64,
    /// Whether the details popover is showing beside the bar.
    details_open: bool,
}

impl Default for ContactState {
    fn default() -> Self {
        Self {
            pair: None,
            mode: ContactMode::Marks,
            load_mm: TIGHTNESS.load_mm,
            flatten_patches: false,
            unusable_override: false,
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
    /// Which two scans the reading runs between, or `None` when it is closed.
    pub(crate) fn pair(&self) -> Option<ContactPair> {
        self.pair
    }

    /// Whether a reading is on screen.
    pub(crate) fn is_open(&self) -> bool {
        self.pair.is_some()
    }

    /// The reading currently shown.
    pub(crate) fn mode(&self) -> ContactMode {
        self.mode
    }

    /// The depth the ramp reads fully loaded at, in millimetres.
    pub(crate) fn load_mm(&self) -> f64 {
        self.load_mm
    }

    /// Whether penetration patches are collapsed to their peak.
    pub(crate) fn flatten_patches(&self) -> bool {
        self.flatten_patches
    }

    /// The sentence the panel is showing.
    pub(crate) fn status(&self) -> Option<ContactStatus> {
        self.status
    }

    /// The numbers the last measurement produced.
    pub(crate) fn stats(&self) -> Option<ContactStats> {
        self.stats
    }

    /// The display scale for the active law and threshold.
    pub(crate) fn scale(&self) -> ContactScale {
        ContactScale::new(self.mode.law(), self.load_mm)
    }

    /// One layer's finished field, if it has one.
    pub(crate) fn field_for(&self, layer: SceneMeshId) -> Option<&ContactLayerField> {
        self.fields.iter().find(|field| field.layer == layer)
    }

    /// The fields currently on screen.
    pub(crate) fn fields(&self) -> &[ContactLayerField] {
        &self.fields
    }

    /// Open a reading on `pair` and clear its previous result.
    pub(crate) fn open(&mut self, pair: ContactPair) {
        self.pair = Some(pair);
        self.load_mm = self.mode.law().load_mm;
        self.fields.clear();
        self.measured = None;
        self.in_flight = None;
        self.failed = None;
        self.stats = None;
        self.status = Some(ContactStatus::Measuring);
    }

    /// Close the reading, returning the pair that was on screen.
    pub(crate) fn close(&mut self) -> Option<ContactPair> {
        self.fields.clear();
        self.measured = None;
        self.in_flight = None;
        self.failed = None;
        self.stats = None;
        self.status = None;
        self.pair.take()
    }

    /// Replace the panel status without changing the reading.
    pub(crate) fn status_override(&mut self, status: ContactStatus) {
        self.status = Some(status);
        self.unusable_override = true;
    }

    /// Drop an "unusable" override once both sides are readable. Returns whether
    /// the status changed, so the caller can repaint.
    ///
    /// The override explains why nothing is being measured and is set on a frame
    /// where a side was hidden. Nothing else clears it, so without this the bar
    /// keeps saying a scan cannot be measured after the operator shows it again.
    /// When it replaced a failure, the retry chip it hid never comes back.
    pub(crate) fn clear_unusable_override(&mut self) -> bool {
        if !self.unusable_override {
            return false;
        }
        self.unusable_override = false;
        if matches!(
            self.status,
            Some(ContactStatus::SubjectUnusable | ContactStatus::AntagonistUnusable)
        ) {
            // A completed job needs a fresh submission: hiding a layer changes
            // neither geometry id nor pose, so the keys stay equal.
            if self.fields.is_empty() {
                self.status = None;
            } else {
                self.fields.clear();
                self.measured = None;
                self.status = Some(ContactStatus::Remeasuring);
            }
        }
        true
    }

    /// Whether an "unusable" override is currently steering the status.
    #[cfg(test)]
    pub(crate) fn has_unusable_override(&self) -> bool {
        self.unusable_override
    }

    /// Set the display threshold, returning whether it changed.
    pub(crate) fn set_load_mm(&mut self, load_mm: f64) -> bool {
        if !load_mm.is_finite() {
            return false;
        }
        let next = load_mm.clamp(LOAD_MIN_MM, LOAD_MAX_MM);
        let moved = (next - self.load_mm).abs() > f64::EPSILON;
        self.load_mm = next;
        moved
    }

    /// Switch display laws, returning whether the mode changed.
    pub(crate) fn set_mode(&mut self, mode: ContactMode) -> bool {
        if self.mode == mode {
            return false;
        }
        self.mode = mode;
        self.load_mm = mode.law().load_mm;
        true
    }

    /// Read against a different layer. Returns whether the pair moved.
    ///
    /// Drops the measurement taken against the antagonist it replaces.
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
        true
    }

    /// Toggle the patch collapse. Returns whether it changed.
    pub(crate) fn set_flatten_patches(&mut self, flatten: bool) -> bool {
        if self.flatten_patches == flatten {
            return false;
        }
        self.flatten_patches = flatten;
        self.forget_failure();
        true
    }

    /// Record a submitted job.
    pub(crate) fn mark_submitted(&mut self, request: ContactRequest, status: ContactStatus) {
        self.in_flight = Some(request);
        self.status = Some(status);
    }

    /// Return the request currently awaiting a completion.
    #[cfg(test)]
    pub(crate) fn pending_request(&self) -> Option<ContactRequest> {
        self.in_flight
    }

    /// Return the pending request when its identity and keys match.
    pub(crate) fn matching_request(
        &self,
        request_id: u64,
        keys: ContactJobKeys,
    ) -> Option<ContactRequest> {
        self.in_flight
            .filter(|request| request.id == request_id && request.keys == keys)
    }

    /// Whether `keys` needs a new measurement.
    pub(crate) fn needs_measurement(&self, keys: ContactJobKeys) -> bool {
        !self.held
            && self.measured != Some(keys)
            && self.in_flight.is_none_or(|request| request.keys != keys)
            && self.failed != Some(keys)
    }

    /// Store a completion if it answers the pending request and the pair is not
    /// being dragged. A held completion is retired by the caller, so the settled
    /// scene can submit a fresh measurement when the drag ends.
    pub(crate) fn store_measured(
        &mut self,
        request: ContactRequest,
        subject_field: ContactLayerField,
        antagonist_field: ContactLayerField,
        stats: ContactStats,
    ) -> bool {
        if self.held || self.matching_request(request.id, request.keys).is_none() {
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
        true
    }

    /// Release a dropped completion and allow the scene to be measured again.
    pub(crate) fn mark_answer_dropped(&mut self, request_id: u64, keys: ContactJobKeys) {
        if self.matching_request(request_id, keys).is_none() {
            return;
        }
        self.in_flight = None;
        if !matches!(self.status, Some(ContactStatus::Failed(_))) {
            self.status = Some(ContactStatus::Remeasuring);
        }
    }

    /// Mark a request as failed with `failure`. Returns whether it matched the
    /// pending request. A stale request is ignored.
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
        self.fields.clear();
        self.measured = None;
        self.failed = Some(keys);
        self.stats = None;
        self.status = Some(ContactStatus::Failed(failure));
        true
    }

    /// Mark a request as unavailable because its worker could not run.
    pub(crate) fn mark_unavailable(&mut self, keys: ContactJobKeys) {
        self.in_flight = None;
        self.fields.clear();
        self.measured = None;
        self.failed = Some(keys);
        self.stats = None;
        self.status = Some(ContactStatus::Failed(ContactFailure::WorkerFailed));
    }

    /// Take the next field revision number.
    pub(crate) fn take_revision(&mut self) -> u64 {
        self.next_revision = self.next_revision.wrapping_add(1);
        self.next_revision
    }

    /// The keys currently on screen, if the fields describe the live scene.
    pub(crate) fn measured_keys(&self) -> Option<ContactJobKeys> {
        self.measured
    }

    /// The keys of the request the viewer is waiting for, if any.
    pub(crate) fn in_flight_keys(&self) -> Option<ContactJobKeys> {
        self.in_flight.as_ref().map(|request| request.keys)
    }

    /// Whether a measurement is queued or running.
    pub(crate) fn is_busy(&self) -> bool {
        self.in_flight.is_some() || self.worker.as_ref().is_some_and(ContactWorker::is_busy)
    }

    /// Whether the details popover is open.
    pub(crate) fn details_open(&self) -> bool {
        self.details_open
    }

    /// Toggle the details popover.
    pub(crate) fn toggle_details(&mut self) {
        self.details_open = !self.details_open;
    }

    /// The worker, started on first use. A failed worker is replaced because its
    /// thread has exited.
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

    /// The worker, if one has been started.
    pub(crate) fn worker(&self) -> Option<&ContactWorker> {
        self.worker.as_ref()
    }

    /// Drop measured fields while keeping the pair.
    pub(crate) fn drop_fields(&mut self) {
        self.fields.clear();
        self.measured = None;
        self.stats = None;
    }

    /// Whether the panel should offer a retry.
    pub(crate) fn refused(&self) -> bool {
        matches!(self.status, Some(ContactStatus::Failed(_)))
    }

    /// Hold measurement and clear fields while a scan is dragged.
    pub(crate) fn hold_for_drag(&mut self) {
        if self.held {
            return;
        }
        self.held = true;
        self.drop_fields();
        if !matches!(self.status, Some(ContactStatus::Failed(_))) {
            self.status = Some(ContactStatus::Remeasuring);
        }
    }

    /// The drag ended; the next frame may measure again.
    pub(crate) fn resume_after_drag(&mut self) {
        self.held = false;
    }

    /// Allow a new attempt for the current inputs.
    pub(crate) fn forget_failure(&mut self) {
        self.failed = None;
    }

    /// Close a reading whose pair has left the scene and return affected layers.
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
