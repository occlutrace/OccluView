/// Preferred field texture width in texels.
pub(crate) const CONTACT_FIELD_TEXTURE_WIDTH: u32 = 1024;

/// Texture width that packs `vertex_count` vertices into at most `device_limit`
/// rows and columns.
///
/// Starts at `CONTACT_FIELD_TEXTURE_WIDTH` capped by the limit and the count
/// when that fits `device_limit` rows; otherwise widens to
/// `ceil(count / device_limit)`. `None` when the count is zero, the limit is
/// zero, the count exceeds `u32::MAX`, or the vertices do not fit a
/// `device_limit` x `device_limit` texture.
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

#[cfg(test)]
#[path = "packing_tests.rs"]
mod tests;
