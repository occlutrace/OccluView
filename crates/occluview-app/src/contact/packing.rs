use occluview_align::Soup;

/// Preferred field texture width in texels.
pub(crate) const CONTACT_FIELD_TEXTURE_WIDTH: u32 = 1024;

/// Field texture width for `vertex_count` vertices, at most `device_limit`.
///
/// The width starts at `CONTACT_FIELD_TEXTURE_WIDTH` capped by the count and
/// the limit, and grows up to the limit when the vertices do not fit
/// `device_limit` rows at that width; the packed height is then at most
/// `device_limit`. `None` when the count is zero, the limit is zero, or no
/// width up to the limit can hold the vertices.
#[must_use]
pub(crate) fn contact_field_width(vertex_count: usize, device_limit: u32) -> Option<u32> {
    let count = u32::try_from(vertex_count).ok()?;
    if count == 0 || device_limit == 0 {
        return None;
    }
    let preferred_width = CONTACT_FIELD_TEXTURE_WIDTH.min(device_limit);
    if count <= preferred_width.saturating_mul(device_limit) {
        return Some(preferred_width.min(count));
    }
    let width = count.div_ceil(device_limit);
    (width <= device_limit).then_some(width)
}

/// Build an unmasked world-space surface for contact measurement.
#[must_use]
pub(crate) fn world_soup<'a>(positions: &'a [f32], indices: &'a [u32]) -> Soup<'a> {
    Soup {
        positions,
        indices,
        mask: None,
    }
}

#[cfg(test)]
#[path = "packing_tests.rs"]
mod tests;
