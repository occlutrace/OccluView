//! Peak-memory estimates and admission checks for format imports.

use std::sync::OnceLock;

use crate::error::FormatError;
use crate::probe::FormatKind;

const MIN_BUDGET_BYTES: u64 = 2 << 30;
const MAX_BUDGET_BYTES: u64 = 8 << 30;

/// Maximum estimated bytes for a scene and its active import: half of the computer's memory,
/// from 2 GiB to 8 GiB, and 2 GiB when the memory size cannot be read.
#[must_use]
pub fn scene_import_memory_budget_bytes() -> u64 {
    static BUDGET: OnceLock<u64> = OnceLock::new();
    *BUDGET.get_or_init(|| budget_for(physical_memory_bytes()))
}

/// The smallest common memory size, in gigabytes, whose budget admits `estimated_bytes`, or
/// `None` when no computer's budget does or this computer's memory size is unknown: it could
/// already have the size named.
#[must_use]
pub fn memory_size_for(estimated_bytes: u64) -> Option<u32> {
    larger_size_for(estimated_bytes, physical_memory_bytes())
}

fn larger_size_for(estimated_bytes: u64, physical_bytes: Option<u64>) -> Option<u32> {
    physical_bytes?;
    // A computer reports a few percent less than the size it is sold as.
    [4_u32, 8, 16, 32].into_iter().find(|&size| {
        let reported = (u64::from(size) << 30) / 20 * 19;
        estimated_bytes <= budget_for(Some(reported))
    })
}

fn budget_for(physical_bytes: Option<u64>) -> u64 {
    physical_bytes.map_or(MIN_BUDGET_BYTES, |total| {
        (total / 2).clamp(MIN_BUDGET_BYTES, MAX_BUDGET_BYTES)
    })
}

#[cfg(target_os = "linux")]
fn physical_memory_bytes() -> Option<u64> {
    meminfo_total_bytes(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

#[cfg(any(target_os = "linux", test))]
fn meminfo_total_bytes(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
    let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kib.checked_mul(1024)
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "the memory size has no safe std API on Windows")]
fn physical_memory_bytes() -> Option<u64> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).ok()?,
        ..MEMORYSTATUSEX::default()
    };
    // SAFETY: `status` is a valid, writable structure with its length field set.
    unsafe { GlobalMemoryStatusEx(&raw mut status) }.ok()?;
    Some(status.ullTotalPhys)
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code, reason = "the memory size has no safe std API on macOS")]
fn physical_memory_bytes() -> Option<u64> {
    let mut total = 0_u64;
    let mut length = size_of::<u64>();
    // SAFETY: the name is NUL terminated, `total` has `length` writable bytes, and no new
    // value is passed in.
    let status = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            (&raw mut total).cast(),
            &raw mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    (status == 0 && length == size_of::<u64>()).then_some(total)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn physical_memory_bytes() -> Option<u64> {
    None
}

pub(crate) fn estimate_file_peak_bytes(
    kind: FormatKind,
    bytes: &[u8],
    reserved_bytes: u64,
) -> Result<u64, FormatError> {
    let source_bytes = byte_count(bytes.len());
    let geometry_limit = occluview_core::MeshBuilder::MAX_GEOMETRY_BYTES_PER_INPUT_BYTE;
    let parser_bytes = match kind {
        FormatKind::Stl => crate::stl::estimate_peak_bytes(bytes)?,
        FormatKind::Ply => {
            let input_growth = source_bytes.saturating_mul(geometry_limit.saturating_add(2));
            check_estimate(reserved_bytes.saturating_add(input_growth))?;
            let declared = crate::ply::estimate_declared_bytes(bytes).unwrap_or(0);
            input_growth.max(source_bytes.saturating_add(declared))
        }
        FormatKind::Obj => crate::obj::estimate_peak_bytes(bytes),
        FormatKind::Off => source_bytes
            .saturating_mul(geometry_limit.saturating_add(2))
            .saturating_add(crate::off::triangulation_workspace_bytes(bytes)),
        FormatKind::Gltf => crate::gltf::estimate_peak_bytes(bytes, reserved_bytes)?,

        FormatKind::Threemf => source_bytes,
    };
    let texture_bytes = if may_decode_texture(kind, bytes) {
        crate::support::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2)
    } else {
        0
    };
    Ok(parser_bytes.saturating_add(texture_bytes))
}

pub(crate) fn estimate_companion_peak_bytes(sidecar_present: bool) -> u64 {
    if sidecar_present {
        crate::support::companions::MAX_COMPANION_IMAGE_BYTES.saturating_add(
            crate::support::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2),
        )
    } else {
        0
    }
}

pub(crate) fn check_estimate(estimated_bytes: u64) -> Result<(), FormatError> {
    let limit = scene_import_memory_budget_bytes();
    if estimated_bytes > limit {
        return Err(FormatError::MemoryBudgetExceeded {
            estimated_bytes,
            limit,
        });
    }
    Ok(())
}

fn may_decode_texture(kind: FormatKind, bytes: &[u8]) -> bool {
    match kind {
        FormatKind::Stl | FormatKind::Off | FormatKind::Threemf | FormatKind::Obj => false,
        FormatKind::Ply => {
            contains_ignore_ascii_case(bytes, b"OccluViewTexture")
                && crate::ply::may_have_uvs(bytes)
        }
        FormatKind::Gltf => {
            let Ok((json, _)) = crate::gltf::glb::split(bytes) else {
                return false;
            };
            contains_json_key(json, &[b"images", b"textures"])
        }
    }
}

#[cfg(test)]
fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

fn contains_ignore_ascii_case(bytes: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && bytes
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
}

fn contains_json_key(bytes: &[u8], keys: &[&[u8]]) -> bool {
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'"' {
            index += 1;
            continue;
        }
        index += 1;
        let Some((decoded, length, too_long)) = decode_json_string(bytes, &mut index) else {
            return false;
        };
        let matches = !too_long
            && keys
                .iter()
                .any(|key| key.len() == length && *key == &decoded[..length]);
        if matches {
            let mut next = index;
            while bytes.get(next).is_some_and(u8::is_ascii_whitespace) {
                next += 1;
            }
            if bytes.get(next) == Some(&b':') {
                return true;
            }
        }
    }
    false
}

fn decode_json_string(bytes: &[u8], index: &mut usize) -> Option<([u8; 16], usize, bool)> {
    let mut decoded = [0_u8; 16];
    let mut length = 0usize;
    let mut too_long = false;
    let mut closed = false;
    while *index < bytes.len() {
        let byte = bytes[*index];
        *index += 1;
        if byte == b'"' {
            closed = true;
            break;
        }
        let value = if byte == b'\\' {
            decode_json_escape(bytes, index)?
        } else {
            byte
        };
        if length < decoded.len() {
            decoded[length] = value;
            length += 1;
        } else {
            too_long = true;
        }
    }
    if !closed {
        return None;
    }
    Some((decoded, length, too_long))
}

fn decode_json_escape(bytes: &[u8], index: &mut usize) -> Option<u8> {
    let &escape = bytes.get(*index)?;
    *index += 1;
    let value = match escape {
        b'"' | b'\\' | b'/' => escape,
        b'b' => 0x08,
        b'f' => 0x0c,
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'u' => {
            let end = (*index).checked_add(4)?;
            let hex = bytes.get(*index..end)?;
            *index = end;
            let mut code = 0_u32;
            for &digit in hex {
                let nibble = hex_nibble(digit)?;
                code = (code << 4) | u32::from(nibble);
            }
            if code <= 0x7f {
                u8::try_from(code).unwrap_or(0xff)
            } else {
                0xff
            }
        }
        _ => return None,
    };
    Some(value)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn byte_count(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn min_non_zero_capacity<T>() -> usize {
    let size = size_of::<T>();
    if size == 1 {
        8
    } else if size <= 1024 {
        4
    } else {
        1
    }
}

/// Capacity of a new `Vec<T>` after pushing `items` values one at a time.
pub(crate) fn vec_capacity_for_pushes<T>(items: usize) -> usize {
    vec_capacity_from::<T>(0, items)
}

/// Capacity of a `Vec<T>` created with `initial_capacity` after pushing `items` values.
pub(crate) fn vec_capacity_from<T>(initial_capacity: usize, items: usize) -> usize {
    let min = min_non_zero_capacity::<T>();
    let mut capacity = initial_capacity;
    while capacity < items {
        let required = capacity.saturating_add(1);
        capacity = capacity.saturating_mul(2).max(required).max(min);
    }
    capacity
}

/// Capacity of a `Vec<T>` after reserving room for `items` values at once.
pub(crate) fn vec_capacity_to_hold<T>(capacity: usize, items: usize) -> usize {
    if items <= capacity {
        capacity
    } else {
        capacity
            .saturating_mul(2)
            .max(items)
            .max(min_non_zero_capacity::<T>())
    }
}

#[cfg(test)]
mod tests;
