//! Content identity of a solver request, used by the large-scan benchmark.

use sha2::{Digest, Sha256};

use occluview_align::{AlignmentInput, MeshInput};

/// Hash a length as 8 big-endian bytes.
fn update_len(hasher: &mut Sha256, value: u64) {
    hasher.update(value.to_be_bytes());
}

fn update_bytes(hasher: &mut Sha256, bytes: &[u8]) {
    update_len(hasher, bytes.len() as u64);
    hasher.update(bytes);
}

/// Hash a length-prefixed slice of f64 values, little-endian per value.
fn update_f64(hasher: &mut Sha256, values: &[f64]) {
    update_len(hasher, values.len() as u64);
    for value in values {
        hasher.update(value.to_le_bytes());
    }
}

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

/// Stable identity of every field of `input`: SHA-256 over length-prefixed
/// tags, frames, revisions, masks, positions, indices, landmarks and seeds.
/// Bit-identical requests give equal digests. The encoding is not canonical
/// across float representations: `-0.0` and `0.0` hash differently.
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

fn hex_digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(*byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(*byte & 0x0f)]));
    }
    encoded
}
