use super::*;

/// A premultiplied 8-bit channel is the straight channel scaled by alpha, so it can never
/// exceed alpha: `straight * alpha / 255 <= alpha` for every `straight <= 255`.
#[test]
fn premultiplied_halos_stay_within_their_alpha() {
    for (name, color) in [
        ("CUT_OVERLAY_HALO", CUT_OVERLAY_HALO),
        ("BRIDGE_SPLIT_DISC_HALO", BRIDGE_SPLIT_DISC_HALO),
    ] {
        let alpha = color.a();
        assert!(
            color.r() <= alpha && color.g() <= alpha && color.b() <= alpha,
            "{name} is documented premultiplied but ({}, {}, {}) exceeds alpha {alpha}",
            color.r(),
            color.g(),
            color.b()
        );
    }
}
