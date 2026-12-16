//! Typed transfer errors and their localized status text.

use thiserror::Error;

use crate::app::OccluViewApp;
use crate::app::workspace::history::{HistoryNavigateError, HistoryRecordError};
use crate::i18n::{LocaleManager, message_id};

/// Why a layer transfer or a linked transfer history step failed.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub(in crate::app) enum TransferError {
    /// The workspace already has two scenes.
    #[error("the workspace supports two scenes")]
    TwoSceneLimit,
    /// The referenced scene or layer is no longer present.
    #[error("the scene or layer is no longer available")]
    StaleTarget,
    /// A command dialog is open.
    #[error("close the open dialog first")]
    CloseDialog,
    /// The pointer is captured by a gesture.
    #[error("finish the current mouse gesture first")]
    WaitGesture,
    /// A scene still has pending loading work.
    #[error("wait for the scenes to finish loading")]
    WaitLoad,
    /// A scene has editing, drag, or tool work in progress.
    #[error("finish or cancel editing in both scenes first")]
    WaitEdit,
    /// The history journal cannot take another step.
    #[error("there is not enough undo history capacity for this operation")]
    HistoryBudget,
    /// Another scene has a later history step.
    #[error("undo the later changes in the other scene first")]
    HistoryOrder,
    /// A transfer cannot target its own source scene.
    #[error("choose another scene for the layer")]
    SameScene,
    /// The destination pane is already used.
    #[error("that viewport is already in use")]
    ViewportInUse,
    /// The destination scene identity is already used.
    #[error("that scene identity is already in use")]
    SceneIdInUse,
    /// A scene session could not be created.
    #[error("could not create a scene: {detail}")]
    SceneCreateFailed {
        /// Underlying scene session failure text.
        detail: String,
    },
    /// A recreated destination scene could not be restored.
    #[error("could not restore the destination scene: {detail}")]
    RestoreFailed {
        /// Underlying scene restore failure text.
        detail: String,
    },
    /// The transfer history commit failed and its rollback outcome is recorded.
    #[error("transfer history could not be committed ({detail})")]
    CommitFailed {
        /// History commit failure detail.
        detail: Box<Self>,
        /// Rollback failure, or `None` when rollback completed.
        rollback: Option<Box<Self>>,
    },
    /// The destination rekey failed and its rollback outcome is recorded.
    #[error("transfer history rekey failed ({detail})")]
    RekeyFailed {
        /// Rekey failure detail.
        detail: Box<Self>,
        /// Rollback failure, or `None` when rollback completed.
        rollback: Option<Box<Self>>,
    },
    /// No layer was selected.
    #[error("choose at least one layer to move")]
    EmptyTransfer,
    /// The source scene is no longer open.
    #[error("the source scene is no longer open")]
    SourceClosed,
    /// The destination scene is no longer open.
    #[error("the destination scene is no longer open")]
    DestinationClosed,
    /// A scene cannot receive its own layer.
    #[error("a scene cannot receive its own layer")]
    SelfTransfer,
    /// A layer changed scenes before the transfer history applied.
    #[error("a layer changed scenes before transfer history applied")]
    LayerChangedScenes,
    /// A transferred layer already exists in the destination.
    #[error("a transferred layer already exists in the destination")]
    AlreadyInDestination,
    /// The source layer disappeared during transfer.
    #[error("the source layer disappeared during transfer")]
    SourceLayerGone,
    /// The transfer payload lost a selected layer.
    #[error("the transfer payload lost a selected layer")]
    PayloadMissingLayer,
    /// A transferred layer is no longer in the destination.
    #[error("a transferred layer is no longer in the destination")]
    LayerNotInDestination,
    /// A transferred layer already exists in the source.
    #[error("a transferred layer already exists in the source")]
    AlreadyInSource,
    /// The destination layer disappeared during undo.
    #[error("the destination layer disappeared during undo")]
    DestinationLayerGone,
    /// The source scene has no layers to move.
    #[error("the source scene has no layers to move")]
    SourceEmpty,
    /// A layer was selected more than once.
    #[error("a layer was selected more than once")]
    DuplicateLayer,
    /// A selected layer is no longer in the source scene.
    #[error("one of the selected layers is no longer in the source scene")]
    LayerMissing,
    /// The destination already contains a selected layer.
    #[error("the destination already contains one of the selected layers")]
    DestinationContainsLayer,
    /// The created destination metadata is unavailable.
    #[error("the created destination metadata is unavailable")]
    DestinationMetadataMissing,
    /// The transfer history entry changed during navigation.
    #[error("the transfer history entry changed during navigation")]
    HistoryChanged,
}

impl From<HistoryRecordError> for TransferError {
    fn from(error: HistoryRecordError) -> Self {
        match error {
            HistoryRecordError::EditSessionActive(_) => Self::WaitEdit,
            HistoryRecordError::BudgetExceeded => Self::HistoryBudget,
            HistoryRecordError::EmptyTransfer => Self::EmptyTransfer,
            HistoryRecordError::SameSceneTransfer => Self::SameScene,
            HistoryRecordError::UnknownCommand(_) => Self::StaleTarget,
        }
    }
}

impl From<HistoryNavigateError> for TransferError {
    fn from(error: HistoryNavigateError) -> Self {
        match error {
            HistoryNavigateError::EditSessionActive(_) => Self::WaitEdit,
            HistoryNavigateError::SceneClosed(_) | HistoryNavigateError::UnknownCommand(_) => {
                Self::StaleTarget
            }
            HistoryNavigateError::CommandNotAtHead(_) => Self::HistoryOrder,
        }
    }
}

impl OccluViewApp {
    /// Localized status text for a failed transfer or linked history step.
    pub(in crate::app) fn transfer_error_status(&self, error: &TransferError) -> String {
        transfer_error_text(error, &self.ui.locale)
    }
}

/// Build the localized status text for `error` using the exact transfer message ids.
pub(super) fn transfer_error_text(error: &TransferError, locale: &LocaleManager) -> String {
    match error {
        TransferError::TwoSceneLimit => locale.tr(message_id!("workspace-two-scene-limit")),
        TransferError::StaleTarget => locale.tr(message_id!("workspace-stale-target")),
        TransferError::CloseDialog => locale.tr(message_id!("workspace-close-dialog")),
        TransferError::WaitGesture => locale.tr(message_id!("workspace-wait-gesture")),
        TransferError::WaitLoad => locale.tr(message_id!("workspace-wait-load")),
        TransferError::WaitEdit => locale.tr(message_id!("workspace-wait-edit")),
        TransferError::HistoryBudget => locale.tr(message_id!("workspace-history-budget")),
        TransferError::HistoryOrder => locale.tr(message_id!("workspace-history-order")),
        TransferError::SameScene => locale.tr(message_id!("workspace-transfer-same-scene")),
        TransferError::ViewportInUse => {
            locale.tr(message_id!("workspace-transfer-viewport-in-use"))
        }
        TransferError::SceneIdInUse => locale.tr(message_id!("workspace-transfer-scene-id-in-use")),
        TransferError::SceneCreateFailed { detail } => locale.tr_with(
            message_id!("workspace-scene-create-failed"),
            &[("detail", detail)],
        ),
        TransferError::RestoreFailed { detail } => locale.tr_with(
            message_id!("workspace-transfer-restore-failed"),
            &[("detail", detail)],
        ),
        TransferError::CommitFailed { detail, rollback } => {
            let detail = transfer_error_text(detail, locale);
            let rollback = transfer_rollback_text(rollback.as_deref(), locale);
            locale.tr_with(
                message_id!("workspace-transfer-commit-failed"),
                &[("detail", &detail), ("rollback", &rollback)],
            )
        }
        TransferError::RekeyFailed { detail, rollback } => {
            let detail = transfer_error_text(detail, locale);
            let rollback = transfer_rollback_text(rollback.as_deref(), locale);
            locale.tr_with(
                message_id!("workspace-transfer-rekey-failed"),
                &[("detail", &detail), ("rollback", &rollback)],
            )
        }
        TransferError::EmptyTransfer => locale.tr(message_id!("workspace-transfer-empty")),
        TransferError::SourceClosed => locale.tr(message_id!("workspace-transfer-source-closed")),
        TransferError::DestinationClosed => {
            locale.tr(message_id!("workspace-transfer-destination-closed"))
        }
        TransferError::SelfTransfer => locale.tr(message_id!("workspace-transfer-self")),
        TransferError::LayerChangedScenes => {
            locale.tr(message_id!("workspace-transfer-layer-changed-scenes"))
        }
        TransferError::AlreadyInDestination => {
            locale.tr(message_id!("workspace-transfer-already-in-destination"))
        }
        TransferError::SourceLayerGone => {
            locale.tr(message_id!("workspace-transfer-source-layer-gone"))
        }
        TransferError::PayloadMissingLayer => {
            locale.tr(message_id!("workspace-transfer-payload-missing-layer"))
        }
        TransferError::LayerNotInDestination => {
            locale.tr(message_id!("workspace-transfer-layer-not-in-destination"))
        }
        TransferError::AlreadyInSource => {
            locale.tr(message_id!("workspace-transfer-already-in-source"))
        }
        TransferError::DestinationLayerGone => {
            locale.tr(message_id!("workspace-transfer-destination-layer-gone"))
        }
        TransferError::SourceEmpty => locale.tr(message_id!("workspace-transfer-source-empty")),
        TransferError::DuplicateLayer => {
            locale.tr(message_id!("workspace-transfer-duplicate-layer"))
        }
        TransferError::LayerMissing => locale.tr(message_id!("workspace-transfer-layer-missing")),
        TransferError::DestinationContainsLayer => {
            locale.tr(message_id!("workspace-transfer-destination-contains-layer"))
        }
        TransferError::DestinationMetadataMissing => locale.tr(message_id!(
            "workspace-transfer-destination-metadata-missing"
        )),
        TransferError::HistoryChanged => {
            locale.tr(message_id!("workspace-transfer-history-changed"))
        }
    }
}

fn transfer_rollback_text(rollback: Option<&TransferError>, locale: &LocaleManager) -> String {
    rollback.map_or_else(
        || locale.tr(message_id!("workspace-transfer-rollback-complete")),
        |rollback| transfer_error_text(rollback, locale),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::workspace::id::SceneKey;

    const SIMPLE_TRANSFER_ERROR_CASES: [(TransferError, &str); 28] = [
        (
            TransferError::TwoSceneLimit,
            "This workspace supports two scenes.",
        ),
        (
            TransferError::StaleTarget,
            "The scene or layer is no longer available.",
        ),
        (TransferError::CloseDialog, "Close the open dialog first."),
        (
            TransferError::WaitGesture,
            "Finish the current mouse gesture first.",
        ),
        (
            TransferError::WaitLoad,
            "Wait for the scenes to finish loading.",
        ),
        (
            TransferError::WaitEdit,
            "Finish or cancel editing in both scenes first.",
        ),
        (
            TransferError::HistoryBudget,
            "There is not enough undo history capacity for this operation.",
        ),
        (
            TransferError::HistoryOrder,
            "Undo the later changes in the other scene first.",
        ),
        (
            TransferError::SameScene,
            "Choose another scene for the layer.",
        ),
        (
            TransferError::ViewportInUse,
            "That viewport is already in use.",
        ),
        (
            TransferError::SceneIdInUse,
            "That scene identity is already in use.",
        ),
        (
            TransferError::EmptyTransfer,
            "Choose at least one layer to move.",
        ),
        (
            TransferError::SourceClosed,
            "The source scene is no longer open.",
        ),
        (
            TransferError::DestinationClosed,
            "The destination scene is no longer open.",
        ),
        (
            TransferError::SelfTransfer,
            "A scene cannot receive its own layer.",
        ),
        (
            TransferError::LayerChangedScenes,
            "A layer changed scenes before transfer history applied.",
        ),
        (
            TransferError::AlreadyInDestination,
            "A transferred layer already exists in the destination.",
        ),
        (
            TransferError::SourceLayerGone,
            "The source layer disappeared during transfer.",
        ),
        (
            TransferError::PayloadMissingLayer,
            "The transfer payload lost a selected layer.",
        ),
        (
            TransferError::LayerNotInDestination,
            "A transferred layer is no longer in the destination.",
        ),
        (
            TransferError::AlreadyInSource,
            "A transferred layer already exists in the source.",
        ),
        (
            TransferError::DestinationLayerGone,
            "The destination layer disappeared during undo.",
        ),
        (
            TransferError::SourceEmpty,
            "The source scene has no layers to move.",
        ),
        (
            TransferError::DuplicateLayer,
            "A layer was selected more than once.",
        ),
        (
            TransferError::LayerMissing,
            "One of the selected layers is no longer in the source scene.",
        ),
        (
            TransferError::DestinationContainsLayer,
            "The destination already contains one of the selected layers.",
        ),
        (
            TransferError::DestinationMetadataMissing,
            "The created destination metadata is unavailable.",
        ),
        (
            TransferError::HistoryChanged,
            "The transfer history entry changed during navigation.",
        ),
    ];

    #[test]
    fn simple_transfer_errors_keep_the_existing_localized_text() {
        let locale = LocaleManager::for_tests();
        for (error, expected) in SIMPLE_TRANSFER_ERROR_CASES {
            assert_eq!(
                transfer_error_text(&error, &locale),
                expected,
                "unexpected text for {error:?}"
            );
        }
    }

    #[test]
    fn detailed_transfer_errors_keep_the_existing_localized_text() {
        let locale = LocaleManager::for_tests();
        assert_eq!(
            transfer_error_text(
                &TransferError::SceneCreateFailed {
                    detail: "driver unavailable".to_owned(),
                },
                &locale,
            ),
            "Could not create a scene: \u{2068}driver unavailable\u{2069}"
        );
        assert_eq!(
            transfer_error_text(
                &TransferError::RestoreFailed {
                    detail: "identity exhausted".to_owned(),
                },
                &locale,
            ),
            "Could not restore the destination scene: \u{2068}identity exhausted\u{2069}"
        );
        assert_eq!(
            transfer_error_text(
                &TransferError::CommitFailed {
                    detail: Box::new(TransferError::HistoryBudget),
                    rollback: None,
                },
                &locale,
            ),
            concat!(
                "Transfer history could not be committed (\u{2068}There is not enough ",
                "undo history capacity for this operation.\u{2069}); ",
                "rollback: \u{2068}complete\u{2069}"
            )
        );
        assert_eq!(
            transfer_error_text(
                &TransferError::CommitFailed {
                    detail: Box::new(TransferError::StaleTarget),
                    rollback: Some(Box::new(TransferError::SourceClosed)),
                },
                &locale,
            ),
            concat!(
                "Transfer history could not be committed (\u{2068}The scene or layer is ",
                "no longer available.\u{2069}); rollback: \u{2068}The source scene is no ",
                "longer open.\u{2069}"
            )
        );
        assert_eq!(
            transfer_error_text(
                &TransferError::RekeyFailed {
                    detail: Box::new(TransferError::HistoryOrder),
                    rollback: None,
                },
                &locale,
            ),
            concat!(
                "\u{2068}Undo the later changes in the other scene first.\u{2069}; ",
                "rollback: \u{2068}complete\u{2069}"
            )
        );
        assert_eq!(
            transfer_error_text(
                &TransferError::RekeyFailed {
                    detail: Box::new(TransferError::WaitEdit),
                    rollback: Some(Box::new(TransferError::DestinationClosed)),
                },
                &locale,
            ),
            concat!(
                "\u{2068}Finish or cancel editing in both scenes first.\u{2069}; ",
                "rollback: \u{2068}The destination scene is no longer open.\u{2069}"
            )
        );
    }

    #[test]
    fn history_errors_map_to_the_same_transfer_reasons() {
        assert_eq!(
            TransferError::from(HistoryRecordError::EditSessionActive(SceneKey::INITIAL)),
            TransferError::WaitEdit
        );
        assert_eq!(
            TransferError::from(HistoryRecordError::BudgetExceeded),
            TransferError::HistoryBudget
        );
        assert_eq!(
            TransferError::from(HistoryRecordError::EmptyTransfer),
            TransferError::EmptyTransfer
        );
        assert_eq!(
            TransferError::from(HistoryRecordError::SameSceneTransfer),
            TransferError::SameScene
        );
        assert_eq!(
            TransferError::from(HistoryRecordError::UnknownCommand(7)),
            TransferError::StaleTarget
        );
        assert_eq!(
            TransferError::from(HistoryNavigateError::EditSessionActive(SceneKey::INITIAL)),
            TransferError::WaitEdit
        );
        assert_eq!(
            TransferError::from(HistoryNavigateError::SceneClosed(SceneKey::INITIAL)),
            TransferError::StaleTarget
        );
        assert_eq!(
            TransferError::from(HistoryNavigateError::UnknownCommand(7)),
            TransferError::StaleTarget
        );
        assert_eq!(
            TransferError::from(HistoryNavigateError::CommandNotAtHead(7)),
            TransferError::HistoryOrder
        );
    }
}
