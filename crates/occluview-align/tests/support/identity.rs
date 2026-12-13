//! Content identity of a solver request, used by the large-scan benchmark.

use occluview_align::{AlignmentInput, MeshInput};
use sha2::{Digest, Sha256};

/// Length-prefixed update, big-endian, so adjacent fields cannot be re-segmented
/// into the same digest.
fn update_len(hasher: &mut Sha256, value: u64) {
    hasher.update(value.to_be_bytes());
}

/// Hash `bytes` prefixed by its length.
fn update_bytes(hasher: &mut Sha256, bytes: &[u8]) {
    update_len(hasher, bytes.len() as u64);
    hasher.update(bytes);
}

/// Hash an `f64` slice, length-prefixed, little-endian.
fn update_f64(hasher: &mut Sha256, values: &[f64]) {
    update_len(hasher, values.len() as u64);
    for value in values {
        hasher.update(value.to_le_bytes());
    }
}

/// One mesh field of the solver request: authored pose, revision, mask, and the
/// actual positions and indices the search reads.
fn update_mesh(hasher: &mut Sha256, tag: &[u8], mesh: &MeshInput<'_>) {
    update_bytes(hasher, tag);
    update_f64(hasher, &mesh.world_from_local.to_cols_array());
    update_len(hasher, mesh.revision);
    match mesh.soup.mask {
        Some(mask) => {
            hasher.update([1_u8]);
            update_bytes(hasher, mask);
        }
        None => hasher.update([0_u8]),
    }
    update_len(hasher, mesh.soup.positions.len() as u64);
    for position in mesh.soup.positions {
        hasher.update(position.to_le_bytes());
    }
    update_len(hasher, mesh.soup.indices.len() as u64);
    for &index in mesh.soup.indices {
        hasher.update(index.to_le_bytes());
    }
}

/// Content identity of the whole solver request: meshes, poses, revisions, masks,
/// landmarks and seeds. It is independent of any file or case name.
pub fn request_sha256(input: &AlignmentInput<'_>) -> String {
    let mut hasher = Sha256::new();
    update_mesh(&mut hasher, b"moving", &input.moving);
    update_mesh(&mut hasher, b"fixed", &input.fixed);
    update_len(&mut hasher, input.landmarks.len() as u64);
    for pair in input.landmarks {
        update_f64(&mut hasher, &pair.moving_local.to_array());
        update_f64(&mut hasher, &pair.fixed_local.to_array());
        match pair.normals_local {
            Some(normals) => {
                hasher.update([1_u8]);
                update_f64(&mut hasher, &normals[0].to_array());
                update_f64(&mut hasher, &normals[1].to_array());
            }
            None => hasher.update([0_u8]),
        }
    }
    update_len(&mut hasher, input.seeds.len() as u64);
    for seed in input.seeds {
        update_f64(&mut hasher, &seed.rotation.to_array());
        update_f64(&mut hasher, &seed.translation.to_array());
    }
    hex_digest(&hasher.finalize())
}

/// Lowercase hexadecimal of a digest.
fn hex_digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(*byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(*byte & 0x0f)]));
    }
    encoded
}
