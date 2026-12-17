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
