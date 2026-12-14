use super::error::malformed;
use super::glb;
use super::retained_bytes;
use super::schema;
use crate::error::FormatError;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum DecodedChannel {
    Position,
    Normal,
    Color,
    TexCoord,
    Index,
}

/// Bytes one decoded element occupies; source encoding is counted separately.
pub(super) fn decoded_element_bytes(channel: DecodedChannel) -> usize {
    match channel {
        DecodedChannel::Position | DecodedChannel::Normal => size_of::<[f32; 3]>(),
        DecodedChannel::Color => size_of::<[u8; 4]>(),
        DecodedChannel::TexCoord => size_of::<[f32; 2]>(),
        DecodedChannel::Index => size_of::<u32>(),
    }
}

/// Estimated peak bytes for the source, metadata and largest decoded primitive.
///
/// `reserved_bytes` is already held by the caller; it is checked against the
/// scene budget but not added to the return value. Non-GLB input returns its raw
/// length without a budget check. A decoded base-color texture is not included.
///
/// # Errors
/// Returns any GLB split or JSON scan error, and [`FormatError::MemoryBudgetExceeded`]
/// when the total exceeds the budget.
pub(crate) fn estimate_peak_bytes(bytes: &[u8], reserved_bytes: u64) -> Result<u64, FormatError> {
    estimate_peak_bytes_with_limit(
        bytes,
        reserved_bytes,
        crate::memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES,
    )
}

/// As estimate_peak_bytes, with an explicit budget limit.
pub(super) fn estimate_peak_bytes_with_limit(
    bytes: &[u8],
    reserved_bytes: u64,
    budget_limit: u64,
) -> Result<u64, FormatError> {
    if !bytes.starts_with(b"glTF") {
        // Non-GLB input is measured raw; `read` rejects it later.
        return Ok(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
    }
    let (json_chunk, bin_chunk) = glb::split(bytes)?;
    let source_bytes = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let json_bytes = u64::try_from(json_chunk.len()).unwrap_or(u64::MAX);
    let bin_bytes = u64::try_from(bin_chunk.len()).unwrap_or(u64::MAX);
    // Peak decode is one primitive's streams plus the mesh, which the builder
    // caps at 12 bytes per BIN byte (`MeshBuilder::MAX_GEOMETRY_BYTES_PER_INPUT_BYTE`);
    // `json * 4` is spare room for the typed document.
    let base_estimate = source_bytes
        .saturating_add(json_bytes.saturating_mul(4))
        .saturating_add(bin_bytes.saturating_mul(12));
    check_estimate_with_limit(reserved_bytes.saturating_add(base_estimate), budget_limit)?;

    // Walk the JSON before deserializing so metadata must fit before typed allocation.
    let available_metadata_bytes = budget_limit.saturating_sub(
        reserved_bytes.saturating_add(base_estimate),
    );
    let metadata_bytes = match retained_bytes::estimate_heap_bytes(
        json_chunk,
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
            return Err(malformed(&format!("invalid JSON: {error}")));
        }
    };
    check_estimate_with_limit(
        reserved_bytes
            .saturating_add(base_estimate)
            .saturating_add(metadata_bytes),
        budget_limit,
    )?;

    let doc: schema::Document = serde_json::from_slice(json_chunk)
        .map_err(|error| malformed(&format!("invalid JSON: {error}")))?;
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
    let estimate = base_estimate
        .saturating_add(metadata_bytes)
        .saturating_add(largest_primitive);
    check_estimate_with_limit(reserved_bytes.saturating_add(estimate), budget_limit)?;
    Ok(estimate)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decoded_primitive_over_the_budget_is_refused() {
        let json = br#"{"accessors":[{"bufferView":0,"count":100000000,"type":"VEC3","componentType":5126}],"bufferViews":[{"buffer":0,"byteLength":12}],"buffers":[{"byteLength":12}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}]}"#;
        let glb = super::glb::build_glb(json, &[0; 12]);
        let error = estimate_peak_bytes_with_limit(&glb, 0, 64 * 1024)
            .expect_err("a decoded primitive larger than the budget must be refused");
        assert!(matches!(error, FormatError::MemoryBudgetExceeded { .. }));
    }

    #[test]
    fn invalid_json_in_a_glb_is_malformed() {
        let glb = super::glb::build_glb(b"{", &[]);
        let error = estimate_peak_bytes_with_limit(&glb, 0, 1024)
            .expect_err("invalid JSON must be refused");
        assert!(matches!(error, FormatError::Malformed { .. }), "{error}");
        assert!(error.to_string().contains("invalid JSON"), "{error}");
    }

    #[test]
    fn reserved_bytes_count_toward_the_budget() {
        let glb = super::glb::build_glb(b"{}", &[]);
        let error = estimate_peak_bytes_with_limit(&glb, 1023, 1024)
            .expect_err("reserved bytes must count toward the limit");
        assert!(matches!(error, FormatError::MemoryBudgetExceeded { limit: 1024, .. }));
    }
}
