//! Activation for file handoff: capture the launcher token, complete X11
//! startup notification, and raise the window via `_NET_ACTIVE_WINDOW` or the
//! Wayland xdg-activation protocol.

#[cfg(target_os = "linux")]
use std::{ffi::c_void, ptr::NonNull};

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

#[cfg(target_os = "linux")]
use super::{Context as _, Result, SingleInstanceError};

#[cfg(target_os = "linux")]
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
#[cfg(target_os = "linux")]
use wayland_client::backend::{Backend, ObjectId};
#[cfg(target_os = "linux")]
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
#[cfg(target_os = "linux")]
use wayland_client::protocol::wl_registry::{Event as WlRegistryEvent, WlRegistry};
#[cfg(target_os = "linux")]
use wayland_client::protocol::wl_surface::WlSurface;
#[cfg(target_os = "linux")]
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
#[cfg(target_os = "linux")]
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;
#[cfg(target_os = "linux")]
use x11rb::COPY_FROM_PARENT;
#[cfg(target_os = "linux")]
use x11rb::connection::Connection as X11Connection;
#[cfg(target_os = "linux")]
use x11rb::protocol::xproto::{
    ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask, WindowClass,
};

/// X11 client message format for 32-bit data words.
const X11_CLIENT_MESSAGE_FORMAT_32: u8 = 32;

/// X11 client message format for 8-bit property data.
const X11_CLIENT_MESSAGE_FORMAT_8: u8 = 8;

/// Byte length of one startup-notification client message chunk.
const STARTUP_INFO_CHUNK_BYTES: usize = 20;

/// Top-level window activation target captured at startup.
#[derive(Default)]
pub struct RaiseTarget {
    /// X11 window id, when the session is X11.
    #[cfg(target_os = "linux")]
    x11_window: Option<u32>,
    /// Wayland surface plus the compositor's activation object.
    #[cfg(target_os = "linux")]
    wayland: Option<WaylandActivator>,
}

impl RaiseTarget {
    /// Capture the window activation target from the winit handles.
    #[cfg(target_os = "linux")]
    pub fn from_handles<W, D>(window_handle: &W, display_handle: &D) -> Self
    where
        W: HasWindowHandle,
        D: HasDisplayHandle,
    {
        let raw_window = window_handle
            .window_handle()
            .ok()
            .map(|handle| handle.as_raw());
        let raw_display = display_handle
            .display_handle()
            .ok()
            .map(|handle| handle.as_raw());
        let x11_window = raw_window.as_ref().and_then(|raw| match raw {
            // X11 window ids are 32-bit XIDs even though Xlib widens them to `c_ulong`.
            RawWindowHandle::Xlib(window) => u32::try_from(window.window).ok(),
            RawWindowHandle::Xcb(window) => Some(window.window.get()),
            _ => None,
        });
        let wayland = match (raw_window, raw_display) {
            (Some(RawWindowHandle::Wayland(window)), Some(RawDisplayHandle::Wayland(display))) => {
                match WaylandActivator::new(display.display, window.surface) {
                    Ok(activator) => Some(activator),
                    Err(error) => {
                        tracing::warn!(?error, "Wayland window activation is unavailable");
                        None
                    }
                }
            }
            _ => None,
        };

        if x11_window.is_none() && wayland.is_none() {
            tracing::debug!(
                "no compositor activation target for open handoff; using the window fallback"
            );
        }
        Self {
            x11_window,
            wayland,
        }
    }

    /// Return an empty activation target on platforms without compositor activation.
    #[cfg(not(target_os = "linux"))]
    pub fn from_handles<W: HasWindowHandle, D: HasDisplayHandle>(
        _window_handle: &W,
        _display_handle: &D,
    ) -> Self {
        Self::default()
    }

    /// Raise the window from the forwarded token; `true` once the platform request is sent.
    #[cfg(target_os = "linux")]
    pub fn try_activate(&self, token: Option<&str>) -> bool {
        if let Some(window) = self.x11_window
            && try_activate_x11(window, token)
        {
            return true;
        }
        try_activate_wayland(self.wayland.as_ref(), token)
    }

    /// Returns `false`; window activation is unsupported on this platform.
    #[cfg(not(target_os = "linux"))]
    #[allow(
        clippy::unused_self,
        reason = "Matches the Linux method signature on platforms without activation."
    )]
    pub fn try_activate(&self, _token: Option<&str>) -> bool {
        false
    }
}

#[cfg(target_os = "linux")]
fn try_activate_x11(window: u32, token: Option<&str>) -> bool {
    match x11_activate(window, token) {
        Ok(()) => {
            tracing::debug!(window, "issued X11 _NET_ACTIVE_WINDOW for open handoff");
            true
        }
        Err(error) => {
            tracing::warn!(?error, window, "X11 open-handoff activation failed");
            false
        }
    }
}

#[cfg(target_os = "linux")]
fn try_activate_wayland(wayland: Option<&WaylandActivator>, token: Option<&str>) -> bool {
    let Some(wayland) = wayland else {
        return false;
    };
    let Some(token) = launch_token(token) else {
        tracing::debug!("cannot activate Wayland surface without a launch token");
        return false;
    };
    send_wayland_activation(wayland, token)
}

#[cfg(target_os = "linux")]
fn launch_token(token: Option<&str>) -> Option<&str> {
    token.filter(|token| !token.is_empty())
}

#[cfg(target_os = "linux")]
fn send_wayland_activation(wayland: &WaylandActivator, token: &str) -> bool {
    match wayland.activate(token) {
        Ok(()) => {
            tracing::debug!("issued Wayland xdg-activation request");
            true
        }
        Err(error) => {
            tracing::warn!(?error, "Wayland open-handoff activation failed");
            false
        }
    }
}

/// Finish an X11 startup-notification sequence when the token has a `_TIME` timestamp;
/// Wayland has none.
#[cfg(target_os = "linux")]
pub fn complete_startup_notification(token: Option<&str>) {
    if let Some(token) = token.filter(|token| startup_id_timestamp(token).is_some())
        && let Err(error) = x11_remove_startup_notification(token)
    {
        tracing::debug!(?error, "could not complete X11 startup notification");
    }
}

/// No-op on platforms without X11 startup notification.
#[cfg(not(target_os = "linux"))]
pub fn complete_startup_notification(_token: Option<&str>) {}

#[cfg(target_os = "linux")]
struct WaylandActivator {
    connection: Connection,
    _event_queue: EventQueue<WaylandActivationState>,
    _globals: GlobalList,
    activation: XdgActivationV1,
    surface: WlSurface,
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct WaylandActivationState;

#[cfg(target_os = "linux")]
impl Dispatch<WlRegistry, GlobalListContents> for WaylandActivationState {
    fn event(
        _state: &mut Self,
        _proxy: &WlRegistry,
        _event: WlRegistryEvent,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(target_os = "linux")]
impl Dispatch<XdgActivationV1, ()> for WaylandActivationState {
    fn event(
        _state: &mut Self,
        _proxy: &XdgActivationV1,
        _event: <XdgActivationV1 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(target_os = "linux")]
impl WaylandActivator {
    fn new(display: NonNull<c_void>, surface: NonNull<c_void>) -> Result<Self> {
        // SAFETY: eframe/winit owns this connection; the foreign display mode only borrows it.
        let backend = unsafe { Backend::from_foreign_display(display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, event_queue) = registry_queue_init::<WaylandActivationState>(&connection)
            .context("enumerating Wayland globals for window activation")?;
        let queue_handle = event_queue.handle();
        let activation = globals
            .bind::<XdgActivationV1, _, _>(&queue_handle, 1..=1, ())
            .context("binding xdg_activation_v1")?;

        let surface_id =
            // SAFETY: `surface` is the live winit Wayland surface; importing its id only
            // borrows it.
            unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.as_ptr().cast()) }
                .context("importing the eframe Wayland surface")?;
        let surface = WlSurface::from_id(&connection, surface_id)
            .context("creating a Wayland surface proxy")?;

        Ok(Self {
            connection,
            _event_queue: event_queue,
            _globals: globals,
            activation,
            surface,
        })
    }

    fn activate(&self, token: &str) -> Result<()> {
        self.activation.activate(token.to_owned(), &self.surface);
        self.connection
            .flush()
            .context("flushing Wayland xdg-activation request")?;
        Ok(())
    }
}

/// Read the inherited activation token, preferring `XDG_ACTIVATION_TOKEN` on
/// Wayland and `DESKTOP_STARTUP_ID` elsewhere, then clear both variables.
#[allow(
    unsafe_code,
    reason = "startup clears one-shot launcher variables before the event loop and workers start"
)]
pub fn capture_activation_token() -> Option<String> {
    let names: &[&str] = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        &["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
    } else {
        &["DESKTOP_STARTUP_ID", "XDG_ACTIVATION_TOKEN"]
    };
    let mut token = None;
    for name in names {
        if let Some(value) = std::env::var_os(name)
            && let Ok(text) = value.into_string()
        {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                token = Some(trimmed.to_string());
                break;
            }
        }
    }
    // Clear both after reading so a child process cannot reuse the one-shot token.
    // SAFETY: startup runs before eframe spawns worker threads, so no other
    // thread can be reading these environment variables concurrently.
    // SAFETY: startup runs before eframe spawns worker threads, so no other
    // thread can be reading these environment variables concurrently.
    unsafe { std::env::remove_var("XDG_ACTIVATION_TOKEN") };
    // SAFETY: startup runs before eframe spawns worker threads, so no other
    // thread can be reading these environment variables concurrently.
    unsafe { std::env::remove_var("DESKTOP_STARTUP_ID") };
    token
}

/// Extract the X server timestamp after `_TIME` in a `DESKTOP_STARTUP_ID`.
#[cfg(target_os = "linux")]
fn startup_id_timestamp(token: &str) -> Option<u32> {
    let index = token.rfind("_TIME")?;
    let digits = &token[index + "_TIME".len()..];
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    // Timestamps wrap at 32 bits, so a value that does not fit is malformed.
    digits.parse::<u32>().ok()
}

#[cfg(target_os = "linux")]
fn x11_activate(window: u32, token: Option<&str>) -> Result<()> {
    let (conn, screen_num) = x11rb::connect(None)?;
    let root = conn
        .setup()
        .roots
        .get(screen_num)
        .ok_or_else(|| SingleInstanceError::missing(format!("X11 screen {screen_num} is missing")))?
        .root;
    let net_active_window = conn
        .intern_atom(false, b"_NET_ACTIVE_WINDOW")?
        .reply()?
        .atom;

    // Prefer the launcher's timestamp (source 1), else a pager request (source 2).
    let (source_indication, timestamp) = match token.and_then(startup_id_timestamp) {
        Some(timestamp) => (1u32, timestamp),
        None => (2u32, 0u32),
    };

    let event = ClientMessageEvent::new(
        X11_CLIENT_MESSAGE_FORMAT_32,
        window,
        net_active_window,
        [source_indication, timestamp, 0, 0, 0],
    );
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )?;
    conn.flush()?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn x11_remove_startup_notification(token: &str) -> Result<()> {
    let (conn, screen_num) = x11rb::connect(None)?;
    let root = conn
        .setup()
        .roots
        .get(screen_num)
        .ok_or_else(|| SingleInstanceError::missing(format!("X11 screen {screen_num} is missing")))?
        .root;
    let startup_info_begin = conn
        .intern_atom(false, b"_NET_STARTUP_INFO_BEGIN")?
        .reply()?
        .atom;
    let startup_info = conn.intern_atom(false, b"_NET_STARTUP_INFO")?.reply()?.atom;

    // Startup messages use a short-lived unmapped window as their identity.
    let message_window = conn.generate_id()?;
    conn.create_window(
        u8::try_from(COPY_FROM_PARENT)?,
        message_window,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new(),
    )?;

    for (first, data) in startup_info_chunks(token) {
        let message_type = if first {
            startup_info_begin
        } else {
            startup_info
        };
        let event = ClientMessageEvent::new(
            X11_CLIENT_MESSAGE_FORMAT_8,
            message_window,
            message_type,
            data,
        );
        conn.send_event(false, root, EventMask::PROPERTY_CHANGE, event)?;
    }
    conn.destroy_window(message_window)?;
    conn.flush()?;
    Ok(())
}

/// Remove message with the startup ID quoted as a string literal.
#[cfg(target_os = "linux")]
fn startup_info_message(token: &str) -> Vec<u8> {
    let mut message = b"remove: ID=\"".to_vec();
    for &byte in token.as_bytes() {
        if byte == b'"' {
            message.push(b'\\');
        }
        message.push(byte);
    }
    message.push(b'"');
    message.push(0);
    message
}

/// Split the remove message into the protocol's 20-byte client message chunks.
#[cfg(target_os = "linux")]
fn startup_info_chunks(token: &str) -> Vec<(bool, [u8; STARTUP_INFO_CHUNK_BYTES])> {
    let message = startup_info_message(token);
    message
        .chunks(STARTUP_INFO_CHUNK_BYTES)
        .enumerate()
        .map(|(index, chunk)| {
            let mut data = [0_u8; STARTUP_INFO_CHUNK_BYTES];
            data[..chunk.len()].copy_from_slice(chunk);
            (index == 0, data)
        })
        .collect()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// Expected timestamp parsed from a trailing `_TIME` run.
    const SAMPLE_TIMESTAMP: u32 = 1_234_567;

    /// Expected timestamp for a short digit run.
    const SHORT_TIMESTAMP: u32 = 99;

    /// Expected timestamp after the last `_TIME` marker.
    const LAST_MARKER_TIMESTAMP: u32 = 8;

    /// Number of chunks in the sample remove message.
    const SAMPLE_REMOVE_CHUNK_COUNT: usize = 3;

    #[test]
    fn startup_id_timestamp_parses_trailing_time() {
        assert_eq!(
            startup_id_timestamp("occluview/host/42-7-host_TIME1234567"),
            Some(SAMPLE_TIMESTAMP)
        );
    }

    #[test]
    fn startup_id_timestamp_stops_at_non_digits() {
        assert_eq!(
            startup_id_timestamp("prefix_TIME99trailer"),
            Some(SHORT_TIMESTAMP),
            "only the leading run of digits after _TIME is the timestamp"
        );
    }

    #[test]
    fn startup_id_timestamp_uses_last_time_marker() {
        assert_eq!(
            startup_id_timestamp("_TIME5/thing_TIME8"),
            Some(LAST_MARKER_TIMESTAMP)
        );
    }

    #[test]
    fn startup_id_timestamp_absent_or_malformed_is_none() {
        assert_eq!(startup_id_timestamp("no-time-here"), None);
        assert_eq!(startup_id_timestamp("ends_TIME"), None);
        assert_eq!(startup_id_timestamp("ends_TIMExyz"), None);
    }

    #[test]
    fn startup_id_timestamp_rejects_values_over_32_bits() {
        assert_eq!(startup_id_timestamp("_TIME4294967295"), Some(u32::MAX));
        assert_eq!(startup_id_timestamp("_TIME4294967296"), None);
    }

    #[test]
    fn startup_notification_remove_message_is_chunked_from_the_first_byte() {
        let token = "occluview/host/42-7-host_TIME1234567";
        let chunks = startup_info_chunks(token);
        assert_eq!(chunks.len(), SAMPLE_REMOVE_CHUNK_COUNT);
        assert!(chunks[0].0);
        assert!(chunks[1..].iter().all(|(first, _)| !first));
        let mut bytes = Vec::new();
        for (_, data) in &chunks {
            bytes.extend_from_slice(data);
        }
        let expected = format!("remove: ID=\"{token}\"\0");
        assert_eq!(&bytes[..expected.len()], expected.as_bytes());
        assert!(bytes[expected.len()..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn startup_notification_id_with_a_quote_is_escaped() {
        let chunks = startup_info_chunks("a\"b");
        let mut bytes = Vec::new();
        for (_, data) in &chunks {
            bytes.extend_from_slice(data);
        }
        assert!(bytes.starts_with(b"remove: ID=\"a\\\"b\"\0"));
    }

    #[test]
    fn raise_target_without_handle_does_not_activate() {
        let target = RaiseTarget::default();
        assert!(!target.try_activate(Some("occluview_TIME1")));
        assert!(!target.try_activate(None));
    }
}
