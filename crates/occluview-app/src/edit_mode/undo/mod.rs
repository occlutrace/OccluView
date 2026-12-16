//! Undo journal integration for edit-mode snapshots and structural history steps.

mod edit_ops;

mod snapshot;

mod steps;

#[cfg(test)]
pub(crate) use self::snapshot::MeshEditUndoSnapshot;
pub(in crate::edit_mode) use self::snapshot::checkpoint_bytes;
pub(crate) use self::steps::StructuralHistoryStep;
