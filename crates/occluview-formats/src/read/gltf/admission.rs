//! Peak-memory admission estimates for glTF documents before decoding.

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

pub(super) fn decoded_element_bytes(channel: DecodedChannel) -> usize {
    match channel {
        DecodedChannel::Position | DecodedChannel::Normal => size_of::<[f32; 3]>(),
        DecodedChannel::Color => size_of::<[u8; 4]>(),
        DecodedChannel::TexCoord => size_of::<[f32; 2]>(),
        DecodedChannel::Index => size_of::<u32>(),
    }
}

fn packed_element_bytes(channel: DecodedChannel, accessor: &schema::Accessor) -> usize {
    match channel {
        DecodedChannel::Position | DecodedChannel::Normal => {
            if accessor.component_type == 5126 && accessor.element_type == "VEC3" {
                size_of::<[f32; 3]>()
            } else {
                0
            }
        }
        DecodedChannel::Color => {
            let width = match accessor.element_type.as_str() {
                "VEC3" => 3,
                "VEC4" => 4,
                _ => return 0,
            };
            match accessor.component_type {
                5126 => width * size_of::<f32>(),
                5121 => width * size_of::<u8>(),
                5123 if accessor.normalized == Some(true) => width * size_of::<u16>(),
                _ => 0,
            }
        }
        DecodedChannel::TexCoord => {
            if accessor.element_type != "VEC2"
                || (matches!(accessor.component_type, 5121 | 5123)
                    && accessor.normalized != Some(true))
            {
                return 0;
            }
            match accessor.component_type {
                5126 => size_of::<[f32; 2]>(),
                5121 => size_of::<[u8; 2]>(),
                5123 => size_of::<[u16; 2]>(),
                _ => 0,
            }
        }
        DecodedChannel::Index => {
            if accessor.element_type != "SCALAR" {
                return 0;
            }
            match accessor.component_type {
                5125 => size_of::<u32>(),
                5123 => size_of::<u16>(),
                5121 => size_of::<u8>(),
                _ => 0,
            }
        }
    }
}

fn largest_primitive_bytes(doc: &schema::Document) -> u64 {
    doc.meshes
        .iter()
        .flat_map(|mesh| &mesh.primitives)
        .fold(0_u64, |largest, primitive| {
            largest.max(primitive_stream_bytes(doc, primitive))
        })
}

fn primitive_stream_bytes(doc: &schema::Document, primitive: &schema::Primitive) -> u64 {
    [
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
                let count = u64::try_from(accessor.count).unwrap_or(u64::MAX);
                let decoded = u64::try_from(decoded_element_bytes(channel)).unwrap_or(u64::MAX);
                let packed =
                    u64::try_from(packed_element_bytes(channel, accessor)).unwrap_or(u64::MAX);
                total
                    .saturating_add(count.saturating_mul(decoded))
                    .saturating_add(count.saturating_mul(packed))
            })
    })
}

/// Estimated peak bytes for a GLB's source, metadata and largest decoded primitive.
/// `reserved_bytes` counts against the budget and error totals, not the result.
///
/// # Errors
/// GLB split or JSON scan errors, and [`FormatError::MemoryBudgetExceeded`] over budget.
pub(crate) fn estimate_peak_bytes(bytes: &[u8], reserved_bytes: u64) -> Result<u64, FormatError> {
    estimate_peak_bytes_with_limit(
        bytes,
        reserved_bytes,
        crate::support::memory::scene_import_memory_budget_bytes(),
    )
}

pub(super) fn estimate_peak_bytes_with_limit(
    bytes: &[u8],
    reserved_bytes: u64,
    budget_limit: u64,
) -> Result<u64, FormatError> {
    if !bytes.starts_with(b"glTF") {
        let estimate = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        check_estimate_with_limit(reserved_bytes.saturating_add(estimate), budget_limit)?;
        return Ok(estimate);
    }
    let (json_chunk, bin_chunk) = glb::split(bytes)?;
    let source_bytes = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let json_bytes = u64::try_from(json_chunk.len()).unwrap_or(u64::MAX);
    let bin_bytes = u64::try_from(bin_chunk.len()).unwrap_or(u64::MAX);
    // Builder cap is 12 bytes per BIN byte; `json * 4` is a parse allowance; metadata scan follows.
    let base_estimate = source_bytes
        .saturating_add(json_bytes.saturating_mul(4))
        .saturating_add(bin_bytes.saturating_mul(12));
    check_estimate_with_limit(reserved_bytes.saturating_add(base_estimate), budget_limit)?;

    // Walk the JSON before deserializing so metadata must fit before typed allocation.
    let available_metadata_bytes =
        budget_limit.saturating_sub(reserved_bytes.saturating_add(base_estimate));
    let metadata_bytes =
        match retained_bytes::estimate_heap_bytes(json_chunk, available_metadata_bytes) {
            Ok(bytes) => bytes,
            Err(retained_bytes::MetadataAdmissionError::BudgetExceeded(metadata_bytes)) => {
                return Err(FormatError::MemoryBudgetExceeded {
                    estimated_bytes: reserved_bytes
                        .saturating_add(base_estimate)
                        .saturating_add(metadata_bytes),
                    limit: budget_limit,
                });
            }
            Err(retained_bytes::MetadataAdmissionError::Json) => {
                return Err(malformed("invalid JSON"));
            }
            Err(retained_bytes::MetadataAdmissionError::PositionalRecord) => {
                return Err(malformed(retained_bytes::POSITIONAL_RECORD_MESSAGE));
            }
        };

    let doc: schema::Document =
        serde_json::from_slice(json_chunk).map_err(|_| malformed("invalid JSON"))?;
    let largest_primitive = largest_primitive_bytes(&doc);
    let estimate = base_estimate
        .saturating_add(metadata_bytes)
        .saturating_add(largest_primitive);
    check_estimate_with_limit(reserved_bytes.saturating_add(estimate), budget_limit)?;
    Ok(estimate)
}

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
mod tests;
