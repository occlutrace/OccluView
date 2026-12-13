//! Apartment-local adapter from COM streams to the bounded byte reader.
//!
//! All COM calls stay on the calling apartment.

use crate::stream_read::{
    read_capped_stream, read_capped_stream_until, StreamRead, StreamReadBounds,
};
use occluview_thumbnail::render_thumb::MAX_THUMBNAIL_INPUT_BYTES;
use std::time::Instant;
use windows::Win32::System::Com::{IStream, STATFLAG, STATSTG, STREAM_SEEK_SET};

const MIN_STREAM_BUFFER_BYTES: usize = 16 * 1024;
const STREAM_READ_CHUNK_BYTES: usize = 1024 * 1024;

pub(super) fn rewind(stream: &IStream) -> windows::core::Result<()> {
    // SAFETY: the caller holds a valid COM IStream reference.
    unsafe { stream.Seek(0, STREAM_SEEK_SET, None)? };
    Ok(())
}

/// Read a stream synchronously under the normal size cap, with no time budget.
pub(super) fn read(stream: &IStream) -> windows::core::Result<StreamRead> {
    read_inner(stream, None)
}

/// Read under the caller's absolute budget.
///
/// Checked before `Stat` and between chunks; it cannot interrupt a synchronous
/// COM call.
pub(super) fn read_until(stream: &IStream, deadline: Instant) -> windows::core::Result<StreamRead> {
    if Instant::now() >= deadline {
        return Ok(StreamRead::TimedOut);
    }
    read_inner(stream, Some(deadline))
}

/// Rewind and read under the caller's absolute budget.
///
/// Also checks before `Seek`; a call already in progress is not cancelled.
pub(super) fn rewind_and_read_until(
    stream: &IStream,
    deadline: Instant,
) -> windows::core::Result<StreamRead> {
    if Instant::now() >= deadline {
        return Ok(StreamRead::TimedOut);
    }
    rewind(stream)?;
    read_until(stream, deadline)
}

fn read_inner(stream: &IStream, deadline: Option<Instant>) -> windows::core::Result<StreamRead> {
    // SAFETY: `stat` is a zeroed stack STATSTG; STATFLAG_NONAME avoids an
    // allocation to free.
    let mut stat: STATSTG = unsafe { std::mem::zeroed() };
    // SAFETY: passing a valid pointer to our zeroed STATSTG.
    unsafe { stream.Stat(&mut stat, STATFLAG(1))? };
    let declared = if stat.cbSize > 0 {
        // STATSTG.cbSize is the u64 `_ULARGE_INTEGER` member.
        #[allow(clippy::cast_possible_truncation)]
        let n = stat.cbSize as u64;
        n
    } else {
        0
    };
    let bounds = StreamReadBounds {
        declared_len: (declared != 0).then_some(declared),
        max_bytes: MAX_THUMBNAIL_INPUT_BYTES,
        min_buffer_bytes: MIN_STREAM_BUFFER_BYTES,
        chunk_bytes: STREAM_READ_CHUNK_BYTES,
    };
    let mut read_chunk = |buf: &mut [u8]| {
        let mut read = 0u32;
        // SAFETY: `buf` is a valid write region; `read` is a stack out-param.
        let result = unsafe {
            stream.Read(
                buf.as_mut_ptr() as *mut std::ffi::c_void,
                buf.len() as u32,
                Some(std::ptr::from_mut(&mut read)),
            )
        };
        if result.is_err() {
            tracing::warn!(hresult = ?result, "shell stream read failed");
            return Err(());
        }
        Ok(read as usize)
    };
    Ok(match deadline {
        Some(deadline) => read_capped_stream_until(bounds, deadline, &mut read_chunk),
        None => read_capped_stream(bounds, &mut read_chunk),
    })
}
