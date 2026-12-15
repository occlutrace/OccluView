use std::any::Any;

use super::{MemoryContribution, TransferRecord};

/// A value stored by one history entry and downcast when the step is restored.
pub(crate) trait HistoryPayload: Any {
    /// An undeclared shared buffer undercounts the ledger.
    fn memory_contribution(&self, declared_bytes: usize) -> MemoryContribution;
}

impl dyn HistoryPayload {
    // `Box<dyn HistoryPayload>` cannot call `Any`'s downcasts directly.
    pub(super) fn downcast_ref<T: Any>(&self) -> Option<&T> {
        (self as &dyn Any).downcast_ref()
    }

    pub(super) fn downcast_mut<T: Any>(&mut self) -> Option<&mut T> {
        (self as &mut dyn Any).downcast_mut()
    }

    pub(super) fn downcast<T: Any>(self: Box<Self>) -> Result<Box<T>, Box<dyn Any>> {
        let value: Box<dyn Any> = self;
        value.downcast()
    }
}

impl HistoryPayload for TransferRecord {
    fn memory_contribution(&self, declared_bytes: usize) -> MemoryContribution {
        MemoryContribution::from_exclusive(declared_bytes)
    }
}

#[cfg(test)]
impl HistoryPayload for String {
    fn memory_contribution(&self, declared_bytes: usize) -> MemoryContribution {
        MemoryContribution::from_exclusive(declared_bytes)
    }
}

#[cfg(test)]
impl HistoryPayload for &'static str {
    fn memory_contribution(&self, declared_bytes: usize) -> MemoryContribution {
        MemoryContribution::from_exclusive(declared_bytes)
    }
}
