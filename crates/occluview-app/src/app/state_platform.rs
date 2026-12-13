//! Platform-owned state: single-instance guard, open-request handoff, and window activation.

use crate::desktop::single_instance;
use eframe::egui;

pub(crate) struct StartupHandles {
    pub(crate) single_instance: single_instance::SingleInstance,
    pub(crate) raise_target: single_instance::RaiseTarget,
    pub(crate) activation_token: Option<String>,
}

pub(super) struct PlatformState {
    /// The process-wide primary claim; absent in headless tests.
    pub(super) _single_instance: Option<single_instance::SingleInstance>,
    pub(super) incoming_open_requests: single_instance::OpenRequestListener,
    pub(super) raise_target: single_instance::RaiseTarget,
    /// Latest activation token, the provenance for the raise.
    pub(super) pending_raise_token: Option<String>,
}

impl PlatformState {
    pub(super) fn new(repaint_ctx: egui::Context, startup: StartupHandles) -> Self {
        Self {
            incoming_open_requests: single_instance::OpenRequestListener::spawn(repaint_ctx),
            _single_instance: Some(startup.single_instance),
            raise_target: startup.raise_target,
            pending_raise_token: startup.activation_token,
        }
    }

    #[cfg(test)]
    pub(super) fn for_tests(repaint_ctx: egui::Context) -> Self {
        let _ = repaint_ctx;
        Self {
            incoming_open_requests: single_instance::OpenRequestListener::for_tests(),
            _single_instance: None,
            raise_target: single_instance::RaiseTarget::default(),
            pending_raise_token: None,
        }
    }

    /// Drain second-instance open requests.
    pub(super) fn drain_open_requests(&self) -> Vec<single_instance::OpenRequest> {
        self.incoming_open_requests.take_requests()
    }

    /// Keep the most recent forwarded activation token.
    pub(super) fn remember_raise_token(&mut self, token: Option<String>) {
        remember_token(&mut self.pending_raise_token, token);
    }

    /// Consume the pending activation provenance for a raise attempt.
    pub(super) fn take_raise_token(&mut self) -> Option<String> {
        self.pending_raise_token.take()
    }
}

/// A forwarded token replaces the slot, and `None` leaves it untouched.
fn remember_token(slot: &mut Option<String>, token: Option<String>) {
    if token.is_some() {
        *slot = token;
    }
}

#[cfg(test)]
mod tests {
    use super::remember_token;

    #[test]
    fn raise_token_keeps_only_the_most_recent_provenance() {
        let mut slot: Option<String> = None;
        assert!(slot.take().is_none());
        remember_token(&mut slot, None);
        assert!(slot.take().is_none());
        remember_token(&mut slot, Some("first".to_string()));
        remember_token(&mut slot, Some("second".to_string()));
        assert_eq!(slot.take().as_deref(), Some("second"));
        assert!(slot.take().is_none());
    }
}
