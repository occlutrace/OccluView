//! Process-wide offscreen renderer for the preview pane.
//!
//! The first preview creates the renderer and later previews reuse it; a failed
//! render discards it so the next load builds a fresh device.

use std::sync::{Arc, Mutex, OnceLock};

use occluview_render::Offscreen;

use crate::ShellError;

/// Whether this build should try a hardware adapter first; unit tests use the software rasterizer so they do not need a GPU.
const fn should_prefer_hardware_offscreen() -> bool {
    !cfg!(test)
}

/// Create a hardware renderer that passes a draw check, otherwise a software one.
fn create_shell_offscreen() -> Result<Offscreen, ShellError> {
    if let Some(offscreen) = hardware_offscreen_that_draws() {
        return Ok(offscreen);
    }
    pollster::block_on(Offscreen::new()).map_err(Into::into)
}

/// Try a hardware renderer and keep it only if a test draw lands.
fn hardware_offscreen_that_draws() -> Option<Offscreen> {
    if !should_prefer_hardware_offscreen() {
        return None;
    }
    let offscreen = pollster::block_on(Offscreen::new_prefer_hardware()).ok()?;
    if pollster::block_on(offscreen.can_draw()) {
        return Some(offscreen);
    }
    tracing::warn!("hardware adapter drew nothing; falling back to the software rasteriser");
    None
}

static SHARED_SHELL_OFFSCREEN: OnceLock<Mutex<Option<Arc<Offscreen>>>> = OnceLock::new();

fn shared_shell_offscreen_slot() -> &'static Mutex<Option<Arc<Offscreen>>> {
    SHARED_SHELL_OFFSCREEN.get_or_init(|| Mutex::new(None))
}

/// The process-wide renderer, created on first use.
///
/// A poisoned lock is recovered because the slot holds only an optional handle.
pub(crate) fn shared_shell_offscreen() -> Result<Arc<Offscreen>, ShellError> {
    let mut slot = shared_shell_offscreen_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(offscreen) = slot.as_ref() {
        return Ok(offscreen.clone());
    }
    let offscreen = Arc::new(create_shell_offscreen()?);
    *slot = Some(offscreen.clone());
    Ok(offscreen)
}

#[cfg_attr(not(windows), allow(dead_code))]
/// Create the shared renderer now; a failure is ignored because the first real load retries.
pub(crate) fn prewarm_shared_shell_offscreen() {
    let _ = shared_shell_offscreen();
}

/// Retire the shared renderer after a failed render; a concurrent replacement is kept.
pub(crate) fn discard_shared_shell_offscreen(sick: &Arc<Offscreen>) {
    let mut slot = shared_shell_offscreen_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot
        .as_ref()
        .is_some_and(|current| Arc::ptr_eq(current, sick))
    {
        *slot = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{discard_shared_shell_offscreen, shared_shell_offscreen};
    use std::sync::Arc;

    #[test]
    fn the_shared_renderer_is_reused_until_it_is_discarded() {
        let _guard = occluview_core::test_support::acquire_render_test_guard("shell");
        let first = shared_shell_offscreen().expect("first renderer");
        let reused = shared_shell_offscreen().expect("reused renderer");
        assert!(Arc::ptr_eq(&first, &reused), "consecutive calls share one renderer");

        discard_shared_shell_offscreen(&first);
        let replacement = shared_shell_offscreen().expect("replacement renderer");
        discard_shared_shell_offscreen(&first);
        let kept = shared_shell_offscreen().expect("kept renderer");
        assert!(
            Arc::ptr_eq(&replacement, &kept),
            "a stale handle must not retire the replacement"
        );
    }
}
