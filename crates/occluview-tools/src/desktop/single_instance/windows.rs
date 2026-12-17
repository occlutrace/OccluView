//! Windows single-instance ownership: named mutex, pipe listener and client.

use std::sync::mpsc;
use std::thread;

use eframe::egui;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_MORE_DATA, ERROR_PIPE_CONNECTED, ERROR_SUCCESS,
    GetLastError, HANDLE, SetLastError,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_WRITE,
    FILE_SHARE_MODE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION,
    SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_MESSAGE,
    PIPE_TYPE_MESSAGE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PCWSTR};

/// FNV-1a 64-bit offset basis, used only to shorten the object name.
const FNV_OFFSET_BASIS: u64 = 14_695_981_039_346_656_037;

/// FNV-1a 64-bit prime, used only to shorten the object name.
const FNV_PRIME: u64 = 1_099_511_628_211;

use super::protocol::{MAX_REQUEST_BYTES, parse_request, serialize_request};
use super::{
    Context as _, FALLBACK_POLL_INTERVAL, OpenRequest, Result, SingleInstance, SingleInstanceError,
};

macro_rules! request_error {
    ($($arg:tt)*) => {
        return Err(SingleInstanceError::request(format!($($arg)*)))
    };
}

const PIPE_BUFFER_BYTES: u32 = 256 * 1024;

const PIPE_WAIT_TIMEOUT_MS: u32 = 150;

const MAX_CONSECUTIVE_PIPE_FAILURES: u32 = 5;

const PIPE_NAME: &str = "OccluTrace.OccluView.OpenRequests";

fn current_user_sid_string() -> Option<String> {
    let mut token = HANDLE::default();
    // SAFETY: `token` is an out-parameter this function owns and closes below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.is_err() {
        return None;
    }
    let sid_text = read_token_user_sid(token);
    // Win32 cleanup return intentionally ignored.
    // SAFETY: `token` came from OpenProcessToken and is owned here.
    let _ = unsafe { CloseHandle(token) };
    sid_text
}

fn read_token_user_sid(token: HANDLE) -> Option<String> {
    let mut needed = 0u32;
    // The probing call is expected to fail; `needed` is its useful output.
    // SAFETY: the probing call is documented to fail with the required size.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &raw mut needed) };
    if needed == 0 {
        return None;
    }
    // `TOKEN_USER` is 8-aligned; a byte vector would be a misaligned read.
    let mut buffer = vec![0_u64; (needed as usize).div_ceil(size_of::<u64>())];
    // SAFETY: `buffer` is at least `needed` bytes, 8-aligned, and writable for the call.
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &raw mut needed,
        )
    }
    .ok()?;

    // SAFETY: on success the buffer holds a `TOKEN_USER` that outlives the borrow.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut sid_text = windows::core::PWSTR::null();
    // SAFETY: `sid` is a valid token SID; `sid_text` receives a LocalAlloc'd string freed below.
    unsafe { ConvertSidToStringSidW(sid, &raw mut sid_text) }.ok()?;
    // SAFETY: `sid_text` is the NUL-terminated string just produced.
    let owned = unsafe { sid_text.to_string() }.ok();
    // Win32 cleanup return intentionally ignored.
    // SAFETY: `sid_text` was allocated by ConvertSidToStringSidW.
    let _ = unsafe {
        windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(
            sid_text.0.cast(),
        )))
    };
    owned
}

fn user_sid_suffix() -> Option<String> {
    let sid = current_user_sid_string()?;
    // FNV-1a, only to keep the object names short; the DACL is the security boundary.
    let mut hash: u64 = FNV_OFFSET_BASIS;
    for byte in sid.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    Some(format!("{hash:016x}"))
}

fn owner_only_security_descriptor() -> Option<PSECURITY_DESCRIPTOR> {
    let sid = current_user_sid_string()?;
    // D: a DACL; P: protected, so no inherited ACE widens it; GA to that SID only.
    let sddl = HSTRING::from(format!("D:P(A;;GA;;;{sid})"));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `sddl` is NUL-terminated and alive across the call; `descriptor` is freed by
    // the caller.
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl,
            SDDL_REVISION_1,
            &raw mut descriptor,
            None,
        )
    };
    converted.ok().map(|()| descriptor)
}

fn mutex_name() -> Option<HSTRING> {
    Some(HSTRING::from(format!(
        "Local\\OccluTrace.OccluView.SingleInstance.{}",
        user_sid_suffix()?
    )))
}

fn pipe_name_wide() -> Option<Vec<u16>> {
    let name = format!("\\\\.\\pipe\\{PIPE_NAME}.{}", user_sid_suffix()?);
    Some(name.encode_utf16().chain(std::iter::once(0)).collect())
}

/// Claim the per-user mutex; when the user SID cannot be read, the process
/// starts as primary without single-instance protection.
pub(super) fn acquire() -> Result<SingleInstance> {
    let Some(name) = mutex_name() else {
        return Ok(SingleInstance {
            handle: None,
            secondary: false,
        });
    };
    // SAFETY: clears the thread error so a new mutex cannot inherit a stale ERROR_ALREADY_EXISTS.
    unsafe { SetLastError(ERROR_SUCCESS) };
    // SAFETY: Passing no custom security attributes and a valid named mutex string.
    let handle = unsafe { CreateMutexW(None, false, &name) }
        .context("creating OccluView single-instance mutex")?;
    // SAFETY: GetLastError reads the calling thread's last Win32 error.
    let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    Ok(SingleInstance {
        handle: Some(handle),
        secondary: already_exists,
    })
}

/// Serve pipe requests on a background thread until the receiver is gone or repeated
/// failures stop it.
pub(super) fn spawn_pipe_listener(sender: mpsc::Sender<OpenRequest>, repaint_ctx: egui::Context) {
    thread::spawn(move || {
        let mut failures = 0_u32;
        loop {
            match serve_one_pipe_request() {
                Ok(Some(request)) => {
                    failures = 0;
                    if sender.send(request).is_err() {
                        return;
                    }
                    super::request_open_handoff_repaint(&repaint_ctx);
                }
                Ok(None) => failures = 0,
                Err(error) => {
                    failures += 1;
                    if failures >= MAX_CONSECUTIVE_PIPE_FAILURES {
                        tracing::warn!(
                            ?error,
                            failures,
                            "single-instance pipe listener stopping; hand-off continues \
                             over the disk fallback"
                        );
                        return;
                    }
                    tracing::warn!(?error, "single-instance pipe receive failed");
                    thread::sleep(FALLBACK_POLL_INTERVAL);
                }
            }
        }
    });
}

/// Send an unacknowledged request over the per-user named pipe.
pub(super) fn send_pipe_open_request(request: &OpenRequest) -> Result<()> {
    if request.paths.is_empty() {
        return Ok(());
    }
    let payload = serialize_request(request)?;

    let Some(pipe_wide) = pipe_name_wide() else {
        request_error!("refusing to send an open request to a pipe name that is not per-user");
    };
    let pipe_name = PCWSTR(pipe_wide.as_ptr());
    // SAFETY: pipe_name is a valid NUL-terminated wide string.
    if unsafe { WaitNamedPipeW(pipe_name, PIPE_WAIT_TIMEOUT_MS) }.0 == 0 {
        request_error!("single-instance pipe was not ready");
    }

    // Identification level stops the server impersonating this user.
    // SAFETY: Opening an existing named pipe with a valid constant path.
    let pipe = unsafe {
        CreateFileW(
            pipe_name,
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_MODE(0),
            None,
            OPEN_EXISTING,
            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
            None,
        )
    }
    .context("opening single-instance pipe")?;

    let mut bytes_written = 0u32;
    // SAFETY: `pipe` is a valid HANDLE from CreateFileW and payload lives for the call.
    let write_result = unsafe {
        WriteFile(
            pipe,
            Some(payload.as_slice()),
            Some(&raw mut bytes_written),
            None,
        )
    };
    // Win32 cleanup return intentionally ignored.
    // SAFETY: `pipe` was returned by CreateFileW and is owned here.
    let _ = unsafe { CloseHandle(pipe) };
    write_result.context("writing single-instance pipe request")?;
    if usize::try_from(bytes_written).ok() != Some(payload.len()) {
        request_error!(
            "single-instance pipe wrote {} of {} bytes",
            bytes_written,
            payload.len()
        );
    }
    Ok(())
}

fn serve_one_pipe_request() -> Result<Option<OpenRequest>> {
    let Some(pipe_wide) = pipe_name_wide() else {
        request_error!("refusing to listen on a pipe name that is not per-user");
    };
    let pipe_name = PCWSTR(pipe_wide.as_ptr());

    // Without an owner-only DACL the pipe inherits the process default, so decline.
    let Some(descriptor) = owner_only_security_descriptor() else {
        request_error!("refusing to create the single-instance pipe without an owner-only DACL");
    };
    let attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    let attributes_ptr = Some(std::ptr::addr_of!(attributes));

    // SAFETY: `pipe_name` is NUL-terminated; `attributes` points at a live struct freed below.
    let pipe = unsafe {
        CreateNamedPipeW(
            pipe_name,
            PIPE_ACCESS_DUPLEX | FILE_FLAGS_AND_ATTRIBUTES(FILE_FLAG_FIRST_PIPE_INSTANCE.0),
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
            PIPE_UNLIMITED_INSTANCES,
            PIPE_BUFFER_BYTES,
            PIPE_BUFFER_BYTES,
            0,
            attributes_ptr,
        )
    };
    // Win32 cleanup return intentionally ignored.
    // SAFETY: LocalAlloc'd by the SDDL conversion; CreateNamedPipeW has copied what it needs.
    let _ = unsafe {
        windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(
            descriptor.0,
        )))
    };
    if pipe.is_invalid() {
        request_error!("creating single-instance pipe failed (name already claimed?)");
    }

    // SAFETY: Waiting for a client to connect on a valid named-pipe handle.
    let connect_result = unsafe { ConnectNamedPipe(pipe, None) };
    if let Err(error) = connect_result {
        // SAFETY: GetLastError reads the calling thread's last Win32 error.
        if unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
            // Win32 cleanup return intentionally ignored.
            // SAFETY: `pipe` is valid and owned here.
            let _ = unsafe { CloseHandle(pipe) };
            return Err(error).context("connecting single-instance pipe");
        }
    }

    let read_result = read_pipe_message(pipe);
    // Win32 cleanup return intentionally ignored.
    // SAFETY: `pipe` is valid and owned here.
    let _ = unsafe { DisconnectNamedPipe(pipe) };
    // Win32 cleanup return intentionally ignored.
    // SAFETY: `pipe` is valid and owned here.
    let _ = unsafe { CloseHandle(pipe) };
    let buffer = read_result.context("reading single-instance pipe request")?;
    if buffer.is_empty() {
        return Ok(None);
    }
    let request = parse_request(&buffer)?;
    if request.paths.is_empty() {
        return Ok(None);
    }
    Ok(Some(request))
}

fn read_pipe_message(pipe: HANDLE) -> Result<Vec<u8>> {
    let mut message = Vec::new();

    loop {
        if message.len() >= MAX_REQUEST_BYTES {
            request_error!(
                "single-instance pipe request exceeds max size of {MAX_REQUEST_BYTES} bytes"
            );
        }

        let remaining = MAX_REQUEST_BYTES - message.len();
        let chunk_len = remaining.min(PIPE_BUFFER_BYTES as usize);
        let mut chunk = vec![0u8; chunk_len];
        let mut bytes_read = 0u32;
        // SAFETY: `pipe` is a valid connected named pipe and chunk is writable for the call.
        let read_result = unsafe {
            ReadFile(
                pipe,
                Some(chunk.as_mut_slice()),
                Some(&raw mut bytes_read),
                None,
            )
        };
        // SAFETY: GetLastError reads the calling thread's last Win32 error.
        let last_error = unsafe { GetLastError() };

        if bytes_read > 0 {
            chunk.truncate(bytes_read as usize);
            message.extend_from_slice(&chunk);
        }

        match read_result {
            Ok(()) => return Ok(message),
            Err(_error) if last_error == ERROR_MORE_DATA => {}
            Err(error) => return Err(error).context("ReadFile for single-instance pipe failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::protocol::MAX_REQUEST_PATHS;
    use super::*;

    #[test]
    fn invalid_request_fails_before_opening_the_pipe() {
        let request = OpenRequest {
            paths: vec![std::path::PathBuf::from("x"); MAX_REQUEST_PATHS + 1],
            activation_token: None,
        };
        let error = send_pipe_open_request(&request)
            .expect_err("a request above the path limit must fail")
            .to_string();
        assert!(error.contains("max is 128"), "unexpected error: {error}");
    }
}
