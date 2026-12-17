//! Test-only listener helpers on the production `OpenRequestListener` type.

use std::sync::{Arc, mpsc};

use super::OpenRequestListener;

impl OpenRequestListener {
    /// Listener whose sender is already dropped, so it yields no requests.
    pub fn for_tests() -> Self {
        let (sender, receiver) = mpsc::channel();
        drop(sender);
        Self {
            receiver,
            _listener_alive: Arc::new(()),
        }
    }
}
