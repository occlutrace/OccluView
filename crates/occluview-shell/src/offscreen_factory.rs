//! Process-wide offscreen renderer for the preview pane; a failed render discards it.

use std::sync::{Arc, Mutex, OnceLock};

use occluview_render::Offscreen;

use crate::ShellError;

const fn should_prefer_hardware_offscreen() -> bool {
    !cfg!(test)
}

fn create_shell_offscreen() -> Result<Offscreen, ShellError> {
    if let Some(offscreen) = hardware_offscreen_that_draws() {
        return Ok(offscreen);
    }
    pollster::block_on(Offscreen::new()).map_err(Into::into)
}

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

#[cfg(windows)]
pub(crate) fn prewarm_shared_shell_offscreen() {
    // Best-effort prewarm, the next caller initializes or reports the error.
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
mod tests;
