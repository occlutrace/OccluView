use occluview_core::SceneMeshId;

/// App-level identity for an edit-session layer, stable across scene-index shifts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LayerKey(u64);

impl LayerKey {
    #[cfg(test)]
    pub(super) const fn new(value: u64) -> Self {
        Self(value)
    }

    pub(super) const fn from_scene_mesh_id(id: SceneMeshId) -> Self {
        Self(id.get())
    }

    #[cfg(test)]
    pub(super) const fn get(self) -> u64 {
        self.0
    }
}

/// Token attached to background edit work; a stale completion is rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct EditSessionToken(u64);

impl EditSessionToken {
    pub(super) const fn new(value: u64) -> Self {
        Self(value)
    }

    #[cfg(test)]
    pub(super) const fn get(self) -> u64 {
        self.0
    }
}

/// One mesh operation a busy session step runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditModeCommand {
    BridgeSplit,
    InvertNormals,
    DeleteSelectedFaces,
    CropToSelectedFaces,
    CutSelectionToNewLayer,
    SeparateSelectedComponents,
    CloseHoles,
    Sculpt,
    RepairMesh,
    MoveLayer,
}

/// Result of reporting a busy step's completion; only `Applied` changes the state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BusyFinish {
    Applied,
    Stale,
    NotBusy,
}

/// Session state of the edit controller. A `Busy` step may only complete with
/// the token returned when it started; other completions leave the state unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum EditModeState {
    #[default]
    Inactive,
    ActiveClean {
        layer: LayerKey,
    },
    ActiveDirty {
        layer: LayerKey,
    },
    Busy {
        layer: LayerKey,
        token: EditSessionToken,
        command: EditModeCommand,
        was_dirty: bool,
    },
    Error {
        layer: Option<LayerKey>,
        message: String,
        recoverable: bool,
    },
}

impl EditModeState {
    /// Enters a clean session on `layer`. Returns false while an op is busy.
    pub(super) fn begin_clean(&mut self, layer: LayerKey) -> bool {
        if matches!(self, Self::Busy { .. }) {
            return false;
        }
        *self = Self::ActiveClean { layer };
        true
    }

    /// Layer the session targets; `None` while inactive.
    pub(super) fn active_layer(&self) -> Option<LayerKey> {
        match self {
            Self::Inactive => None,
            Self::ActiveClean { layer }
            | Self::ActiveDirty { layer }
            | Self::Busy { layer, .. } => Some(*layer),
            Self::Error { layer, .. } => *layer,
        }
    }

    /// Whether an applied edit left the session dirty; a busy op keeps its pre-op flag.
    pub(super) fn is_dirty(&self) -> bool {
        matches!(
            self,
            Self::ActiveDirty { .. }
                | Self::Busy {
                    was_dirty: true,
                    ..
                }
        )
    }

    #[cfg(test)]
    pub(crate) fn mark_dirty(&mut self) -> bool {
        let layer = match self {
            Self::ActiveClean { layer } | Self::ActiveDirty { layer } => *layer,
            _ => return false,
        };
        *self = Self::ActiveDirty { layer };
        true
    }

    /// Leaves the session without restoring the baseline or touching the scene.
    pub(super) fn reset_inactive(&mut self) {
        *self = Self::Inactive;
    }

    pub(super) fn begin_busy(&mut self, command: EditModeCommand, token: EditSessionToken) -> bool {
        let (layer, was_dirty) = match *self {
            Self::ActiveClean { layer } => (layer, false),
            Self::ActiveDirty { layer } => (layer, true),
            _ => return false,
        };
        *self = Self::Busy {
            layer,
            token,
            command,
            was_dirty,
        };
        true
    }

    pub(super) fn finish_busy_success(
        &mut self,
        token: EditSessionToken,
        dirty_after: bool,
    ) -> BusyFinish {
        let Self::Busy {
            layer,
            token: active_token,
            was_dirty,
            ..
        } = *self
        else {
            return BusyFinish::NotBusy;
        };

        if active_token != token {
            return BusyFinish::Stale;
        }

        *self = if was_dirty || dirty_after {
            Self::ActiveDirty { layer }
        } else {
            Self::ActiveClean { layer }
        };
        BusyFinish::Applied
    }

    pub(super) fn finish_busy_error(
        &mut self,
        token: EditSessionToken,
        message: String,
    ) -> BusyFinish {
        let Self::Busy {
            layer,
            token: active_token,
            ..
        } = *self
        else {
            return BusyFinish::NotBusy;
        };

        if active_token != token {
            return BusyFinish::Stale;
        }

        *self = Self::Error {
            layer: Some(layer),
            message,
            recoverable: true,
        };
        BusyFinish::Applied
    }

    #[cfg(test)]
    pub(crate) fn clear_error(&mut self) -> bool {
        let Self::Error {
            layer, recoverable, ..
        } = *self
        else {
            return false;
        };
        *self = if recoverable {
            layer.map_or(Self::Inactive, |layer| Self::ActiveDirty { layer })
        } else {
            Self::Inactive
        };
        true
    }
}
