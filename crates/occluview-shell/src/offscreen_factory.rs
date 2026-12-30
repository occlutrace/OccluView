//! Process-wide offscreen renderer for the preview pane; a failed render discards it.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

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

/// Pause between attempts on a held lock.
const LOCK_RETRY: Duration = Duration::from_millis(5);

fn renderer_timed_out() -> ShellError {
    ShellError::Platform("the preview renderer did not answer in time".to_string())
}

/// Take `lock` before `deadline`; a holder stuck inside a driver must not hang the host.
pub(crate) fn lock_by<T>(
    lock: &Mutex<T>,
    deadline: Instant,
) -> Result<MutexGuard<'_, T>, ShellError> {
    loop {
        match lock.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(LOCK_RETRY);
            }
            Err(TryLockError::WouldBlock) => return Err(renderer_timed_out()),
        }
    }
}

/// The answer of `job`, run on its own thread, or an error at `deadline`. Adapter creation and
/// the draw check can block inside a driver; the thread is left to finish by itself.
pub(crate) fn answer_by<T: Send + 'static>(
    deadline: Instant,
    job: impl FnOnce() -> Result<T, ShellError> + Send + 'static,
) -> Result<T, ShellError> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("occluview-preview-gpu".to_string())
        .spawn(move || drop(sender.send(job())))
        .map_err(|error| ShellError::Platform(format!("preview renderer thread: {error}")))?;
    receiver
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| renderer_timed_out())?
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

/// The shared renderer, waiting no longer than `deadline` for it to exist.
pub(crate) fn shared_shell_offscreen_by(deadline: Instant) -> Result<Arc<Offscreen>, ShellError> {
    if let Some(offscreen) = lock_by(shared_shell_offscreen_slot(), deadline)?.as_ref() {
        return Ok(offscreen.clone());
    }
    answer_by(deadline, shared_shell_offscreen)
}

#[cfg(windows)]
pub(crate) fn prewarm_shared_shell_offscreen() {
    // Best-effort prewarm, the next caller initializes or reports the error.
    drop(shared_shell_offscreen());
}

/// Longest wait for the shared slot when retiring a renderer. It is held for long only while a
/// renderer is being created, and then there is none to retire.
const DISCARD_WAIT: Duration = Duration::from_millis(250);

/// Retire the shared renderer after a failed render; a concurrent replacement is kept.
pub(crate) fn discard_shared_shell_offscreen(sick: &Arc<Offscreen>) {
    let Ok(mut slot) = lock_by(shared_shell_offscreen_slot(), Instant::now() + DISCARD_WAIT) else {
        return;
    };
    if slot
        .as_ref()
        .is_some_and(|current| Arc::ptr_eq(current, sick))
    {
        *slot = None;
    }
}

#[cfg(test)]
mod tests;
