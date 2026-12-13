use super::glb;
use super::retained_bytes;
use super::schema;
use crate::error::FormatError;

/// A channel the reader decodes into the built mesh.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum DecodedChannel {
    Position,
    Normal,
    Color,
    TexCoord,
    Index,
}

/// Bytes one decoded element occupies: 12 for position or normal, 4 for
/// colour, 8 for texcoord, 4 for index. Source encoding is counted
/// separately by `source_bytes`.
pub(super) fn decoded_element_bytes(channel: DecodedChannel) -> usize {
    match channel {
        DecodedChannel::Position | DecodedChannel::Normal => size_of::<[f32; 3]>(),
        DecodedChannel::Color => size_of::<[u8; 4]>(),
        DecodedChannel::TexCoord => size_of::<[f32; 2]>(),
        DecodedChannel::Index => size_of::<u32>(),
    }
}

/// Estimate peak bytes for the GLB source, typed metadata, and the largest
/// decoded primitive. This is an admission estimate, not an exact RSS bound;
/// allocator overhead and parser scratch are excluded.
pub(crate) fn estimate_peak_bytes(bytes: &[u8], reserved_bytes: u64) -> Result<u64, FormatError> {
    estimate_peak_bytes_with_limit(
        bytes,
        reserved_bytes,
        crate::memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES,
    )
}

pub(super) fn estimate_peak_bytes_with_limit(
    bytes: &[u8],
    reserved_bytes: u64,
    budget_limit: u64,
) -> Result<u64, FormatError> {
    if !bytes.starts_with(b"glTF") {
        // Non-GLB input is measured as its raw length; `read` checks the
        // signature again and rejects it.
        return Ok(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
    }
    let (json_chunk, bin_chunk) = glb::split(bytes)?;
    let source_bytes = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let json_bytes = u64::try_from(json_chunk.len()).unwrap_or(u64::MAX);
    let bin_bytes = u64::try_from(bin_chunk.len()).unwrap_or(u64::MAX);
    let base_estimate = source_bytes
        .saturating_add(json_bytes.saturating_mul(4))
        .saturating_add(bin_bytes.saturating_mul(12));
    check_estimate_with_limit(reserved_bytes.saturating_add(base_estimate), budget_limit)?;

    // Deserializing below allocates every typed `Vec` in the document. Walk
    // the JSON first so compact record arrays such as `nodes: [{}, ...]` must
    // fit before that allocation begins.
    let available_metadata_bytes = budget_limit.saturating_sub(
        reserved_bytes.saturating_add(base_estimate),
    );
    let metadata_bytes = match retained_bytes::estimate_heap_bytes(
        &json_chunk,
        available_metadata_bytes,
    ) {
        Ok(bytes) => bytes,
        Err(retained_bytes::MetadataAdmissionError::BudgetExceeded(metadata_bytes)) => {
            return Err(FormatError::MemoryBudgetExceeded {
                estimated_bytes: reserved_bytes
                    .saturating_add(base_estimate)
                    .saturating_add(metadata_bytes),
                limit: budget_limit,
            });
        }
        Err(retained_bytes::MetadataAdmissionError::Json(error)) => {
            return Err(FormatError::Malformed {
                format: "glTF",
                offset: 0,
                reason: format!("invalid JSON: {error}"),
            });
        }
    };
    check_estimate_with_limit(
        reserved_bytes
            .saturating_add(base_estimate)
            .saturating_add(metadata_bytes),
        budget_limit,
    )?;

    let doc: schema::Document =
        serde_json::from_slice(&json_chunk).map_err(|error| FormatError::Malformed {
            format: "glTF",
            offset: 0,
            reason: format!("invalid JSON: {error}"),
        })?;
    let largest_primitive =
        doc.meshes
            .iter()
            .flat_map(|mesh| &mesh.primitives)
            .fold(0_u64, |largest, primitive| {
                let stream_bytes = [
                    (primitive.attributes.position, DecodedChannel::Position),
                    (primitive.attributes.normal, DecodedChannel::Normal),
                    (primitive.attributes.color_0, DecodedChannel::Color),
                    (primitive.attributes.texcoord_0, DecodedChannel::TexCoord),
                    (primitive.indices, DecodedChannel::Index),
                ]
                .into_iter()
                .fold(0_u64, |total, (accessor, channel)| {
                    accessor
                        .and_then(|index| doc.accessors.get(index))
                        .map_or(total, |accessor| {
                            total.saturating_add(
                                u64::try_from(accessor.count)
                                    .unwrap_or(u64::MAX)
                                    .saturating_mul(
                                        u64::try_from(decoded_element_bytes(channel))
                                            .unwrap_or(u64::MAX),
                                    ),
                            )
                        })
                });
                largest.max(stream_bytes)
            });
    Ok(base_estimate
        .saturating_add(metadata_bytes)
        .saturating_add(largest_primitive))
}

/// Error when `estimated_bytes` exceeds `limit`.
fn check_estimate_with_limit(estimated_bytes: u64, limit: u64) -> Result<(), FormatError> {
    if estimated_bytes > limit {
        return Err(FormatError::MemoryBudgetExceeded {
            estimated_bytes,
            limit,
        });
    }
    Ok(())
}
