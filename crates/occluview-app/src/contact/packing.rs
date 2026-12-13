use occluview_align::Soup;

pub(crate) const CONTACT_FIELD_TEXTURE_WIDTH: u32 = 1024;

/// Texture width for `vertex_count` vertices, capped by `device_limit`.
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
