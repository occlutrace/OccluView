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
        crate::memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES,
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
            Err(retained_bytes::MetadataAdmissionError::Json(error)) => {
                return Err(malformed(&format!("invalid JSON: {error}")));
            }
        };

    let doc: schema::Document = serde_json::from_slice(json_chunk)
        .map_err(|error| malformed(&format!("invalid JSON: {error}")))?;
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
mod tests {
    use super::*;

    #[test]
    fn a_decoded_primitive_over_the_budget_is_refused() {
        let json = br#"{"accessors":[{"bufferView":0,"count":100000000,"type":"VEC3","componentType":5126}],"bufferViews":[{"buffer":0,"byteLength":12}],"buffers":[{"byteLength":12}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}]}"#;
        let glb = glb::build_glb(json, &[0; 12]);
        let error = estimate_peak_bytes_with_limit(&glb, 0, 64 * 1024)
            .expect_err("a decoded primitive larger than the budget must be refused");
        assert!(matches!(error, FormatError::MemoryBudgetExceeded { .. }));
    }

    #[test]
    fn invalid_json_in_a_glb_is_malformed() {
        let glb = glb::build_glb(b"{", &[]);
        let error = estimate_peak_bytes_with_limit(&glb, 0, 1024)
            .expect_err("invalid JSON must be refused");
        assert!(matches!(error, FormatError::Malformed { .. }), "{error}");
        assert!(error.to_string().contains("invalid JSON"), "{error}");
    }

    #[test]
    fn reserved_bytes_count_toward_the_budget() {
        let glb = glb::build_glb(b"{}", &[]);
        let error = estimate_peak_bytes_with_limit(&glb, 1023, 1024)
            .expect_err("reserved bytes must count toward the limit");
        assert!(matches!(
            error,
            FormatError::MemoryBudgetExceeded { limit: 1024, .. }
        ));
    }

    #[test]
    fn reserved_bytes_stay_out_of_the_returned_estimate() {
        let glb = glb::build_glb(b"{}", &[]);
        let unreserved = estimate_peak_bytes_with_limit(&glb, 0, 1024).expect("fits");
        let reserved =
            estimate_peak_bytes_with_limit(&glb, 512, 1024).expect("fits with reserved bytes");
        assert_eq!(reserved, unreserved);
    }

    #[test]
    fn packed_accessor_copy_counts_toward_the_budget() {
        let json = br#"{"accessors":[{"bufferView":0,"count":10000,"type":"VEC4","componentType":5126}],"bufferViews":[{"buffer":0,"byteLength":12}],"buffers":[{"byteLength":12}],"meshes":[{"primitives":[{"attributes":{"COLOR_0":0}}]}]}"#;
        let glb = glb::build_glb(json, &[0; 12]);
        let error = estimate_peak_bytes_with_limit(&glb, 0, 64 * 1024)
            .expect_err("the packed copy of a float COLOR_0 accessor must be counted");
        assert!(matches!(error, FormatError::MemoryBudgetExceeded { .. }));
    }

    #[test]
    fn non_glb_input_checks_reserved_bytes_against_the_budget() {
        let error = estimate_peak_bytes_with_limit(b"not a glb", 4096, 4096)
            .expect_err("reserved bytes must count for non-GLB input");
        assert!(
            matches!(error, FormatError::MemoryBudgetExceeded { limit: 4096, .. }),
            "{error}"
        );
    }

    fn assert_position_and_normal_widths(
        width: &impl Fn(DecodedChannel, &str, u32, Option<bool>) -> usize,
    ) {
        assert_eq!(width(DecodedChannel::Position, "VEC3", 5126, None), 12);
        assert_eq!(width(DecodedChannel::Normal, "VEC3", 5126, None), 12);
        assert_eq!(width(DecodedChannel::Position, "VEC3", 5123, None), 0);
    }

    fn assert_color_widths(width: &impl Fn(DecodedChannel, &str, u32, Option<bool>) -> usize) {
        assert_eq!(width(DecodedChannel::Color, "VEC3", 5126, None), 12);
        assert_eq!(width(DecodedChannel::Color, "VEC4", 5126, None), 16);
        assert_eq!(width(DecodedChannel::Color, "VEC3", 5121, None), 3);
        assert_eq!(width(DecodedChannel::Color, "VEC4", 5121, None), 4);
        assert_eq!(width(DecodedChannel::Color, "VEC2", 5121, None), 0);
        assert_eq!(width(DecodedChannel::Color, "VEC3", 5123, None), 0);
    }

    fn assert_texcoord_widths(width: &impl Fn(DecodedChannel, &str, u32, Option<bool>) -> usize) {
        assert_eq!(width(DecodedChannel::TexCoord, "VEC2", 5126, None), 8);
        assert_eq!(width(DecodedChannel::TexCoord, "VEC2", 5121, Some(true)), 2);
        assert_eq!(width(DecodedChannel::TexCoord, "VEC2", 5123, Some(true)), 4);
        assert_eq!(
            width(DecodedChannel::TexCoord, "VEC2", 5121, Some(false)),
            0
        );
        assert_eq!(width(DecodedChannel::TexCoord, "VEC2", 5123, None), 0);
        assert_eq!(width(DecodedChannel::TexCoord, "VEC3", 5126, None), 0);
    }

    fn assert_index_widths(width: &impl Fn(DecodedChannel, &str, u32, Option<bool>) -> usize) {
        assert_eq!(width(DecodedChannel::Index, "SCALAR", 5125, None), 4);
        assert_eq!(width(DecodedChannel::Index, "SCALAR", 5123, None), 2);
        assert_eq!(width(DecodedChannel::Index, "SCALAR", 5121, None), 1);
        assert_eq!(width(DecodedChannel::Index, "VEC2", 5125, None), 0);
        assert_eq!(width(DecodedChannel::Index, "SCALAR", 5126, None), 0);
    }

    #[test]
    fn packed_element_widths_match_the_supported_accessor_layouts() {
        let accessor =
            |element_type: &str, component_type: u32, normalized: Option<bool>| schema::Accessor {
                sparse: None,
                buffer_view: None,
                byte_offset: None,
                count: 1,
                element_type: element_type.to_string(),
                component_type,
                normalized,
            };
        let width = |channel: DecodedChannel,
                     element_type: &str,
                     component_type: u32,
                     normalized: Option<bool>| {
            packed_element_bytes(channel, &accessor(element_type, component_type, normalized))
        };
        assert_position_and_normal_widths(&width);
        assert_color_widths(&width);
        assert_texcoord_widths(&width);
        assert_index_widths(&width);
    }
}
