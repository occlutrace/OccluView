//! Binary STL files too large to load as triangle soup: read in pieces, corners welded by
//! exact position on the way, so the file bytes and the three vertices per triangle never
//! exist in memory. Smaller files take the ordinary path.

use std::collections::HashMap;
use std::fs::File;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::Read;
use std::path::Path;

use occluview_core::{Mesh, WeldedFacets};

use super::ESTIMATED_BYTES_PER_TRIANGLE;
use super::binary::{FIRST_TRIANGLE_OFFSET, FORMAT_NAME, TRIANGLE_SIZE, decode_triangle_record};
use crate::error::FormatError;
use crate::support::memory::{check_estimate, scene_import_memory_budget_bytes};

/// Largest binary STL read this way (3 GiB, about 64 million triangles).
pub(crate) const MAX_STREAMED_STL_BYTES: u64 = 3 << 30;
/// Peak of this path per triangle of a closed surface, where a position serves six corners.
const WELDED_BYTES_PER_TRIANGLE: u64 = 80;
const RECORDS_PER_READ: usize = 1 << 16;

/// The triangle count of `path` when it must be read welded: a binary STL that the soup path
/// would refuse, for its size or for the memory already taken by `reserved_bytes`.
pub(crate) fn oversized(path: &Path, reserved_bytes: u64, soup_file_limit: u64) -> Option<u32> {
    let stl = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("stl"));
    if !stl {
        return None;
    }
    let metadata = std::fs::metadata(path).ok()?;
    let length = metadata.len();
    if !metadata.is_file() || length > MAX_STREAMED_STL_BYTES {
        return None;
    }
    // Reading soup must fit, and so must the scene it becomes.
    let soup_estimate = |count: u32| {
        let triangles = count as usize;
        u64::from(count)
            .saturating_mul(ESTIMATED_BYTES_PER_TRIANGLE)
            .saturating_add(length)
            .max(Mesh::estimated_scene_bytes_for(
                triangles,
                triangles.saturating_mul(3),
            ))
            .saturating_add(reserved_bytes)
    };
    // The cheap test first, so an ordinary file is not opened twice.
    let count = u32::try_from((length.checked_sub(84)?) / 50).ok()?;
    if length <= soup_file_limit && soup_estimate(count) <= scene_import_memory_budget_bytes() {
        return None;
    }
    let mut header = [0_u8; FIRST_TRIANGLE_OFFSET];
    File::open(path).ok()?.read_exact(&mut header).ok()?;
    let declared = u32::from_le_bytes(header[FIRST_TRIANGLE_OFFSET - 4..].try_into().ok()?);
    let size = FIRST_TRIANGLE_OFFSET as u64 + u64::from(declared) * TRIANGLE_SIZE as u64;
    (declared == count && size == length && count.checked_mul(3).is_some()).then_some(count)
}

/// Read `count` triangles of the binary STL at `path` into a welded mesh.
pub(crate) fn read(path: &Path, count: u32, reserved_bytes: u64) -> Result<Mesh, FormatError> {
    let triangles = count as usize;
    // Both the read and the scene it ends in are admitted here, before the file is opened.
    // A scanned surface has about half as many positions as triangles.
    let reading = u64::from(count).saturating_mul(WELDED_BYTES_PER_TRIANGLE);
    let scene = Mesh::estimated_scene_bytes_for(triangles, triangles / 20 * 11);
    check_estimate(reserved_bytes.saturating_add(reading.max(scene)))?;
    let mut file = File::open(path)?;
    file.read_exact(&mut [0_u8; FIRST_TRIANGLE_OFFSET])?;

    let mut facets = WeldedFacets {
        positions: Vec::with_capacity(triangles / 2),
        corners: Vec::with_capacity(triangles * 3),
        normals: Vec::with_capacity(triangles),
    };
    let mut ids: HashMap<[u32; 3], u32, Mix> =
        HashMap::with_capacity_and_hasher(triangles / 2 + triangles / 16, Mix::seeded());
    let mut buffer = vec![0_u8; RECORDS_PER_READ * TRIANGLE_SIZE];
    let mut left = triangles;
    while left > 0 {
        let records = left.min(RECORDS_PER_READ);
        let bytes = &mut buffer[..records * TRIANGLE_SIZE];
        file.read_exact(bytes)?;
        for record in 0..records {
            let (normal, corners) = decode_triangle_record(bytes, record * TRIANGLE_SIZE)?;
            facets.normals.push(normal.to_array());
            for corner in corners {
                let position = corner.to_array();
                let next = facets.positions.len();
                let id = *ids.entry(position.map(f32::to_bits)).or_insert_with(|| {
                    facets.positions.push(position);
                    u32::try_from(next).unwrap_or(u32::MAX)
                });
                facets.corners.push(id);
            }
        }
        // Past one position per triangle nothing is shared and the estimate does not hold.
        if facets.positions.len() > triangles.saturating_add(2 * RECORDS_PER_READ) {
            return Err(FormatError::MemoryBudgetExceeded {
                estimated_bytes: u64::from(count).saturating_mul(ESTIMATED_BYTES_PER_TRIANGLE),
                limit: scene_import_memory_budget_bytes(),
            });
        }
        left -= records;
    }
    drop((ids, buffer));
    Mesh::from_welded_facets(Some(FORMAT_NAME[..3].to_string()), facets).map_err(FormatError::Core)
}

/// A multiply hash of the three coordinate words with a per-process seed: the standard hasher
/// costs seconds over the 150 million corners of a large file.
#[derive(Clone, Copy)]
struct Mix(u64);

impl Mix {
    fn seeded() -> Self {
        Self(RandomState::new().hash_one(0_u8))
    }
}

impl BuildHasher for Mix {
    type Hasher = Mix;

    fn build_hasher(&self) -> Mix {
        *self
    }
}

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0_u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.0 = (self.0 ^ u64::from_le_bytes(word)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            self.0 ^= self.0 >> 29;
        }
    }

    fn finish(&self) -> u64 {
        let mixed = self.0.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed ^ (mixed >> 31)
    }
}

#[cfg(test)]
mod tests;
