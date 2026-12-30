//! A mask command and the deviation map it revokes.

use crate::align::state::AlignOverlay;
use crate::app::align::test_support::app_with_a_landed_fit;

/// A whole-mesh mask command revokes the fit and its map, so the companion scan must stop
/// being faded with a map that is no longer up.
#[test]
fn mask_command_drops_the_ghosted_companion_with_the_map() {
    let (mut app, _moving, fixed) = app_with_a_landed_fit("align-mask-command-ghost");
    assert!(
        app.active_context()
            .expect("live test scene")
            .apply_deviation_colors(vec![[40, 90, 160, 255]; 3]),
        "fixture: the moving scan carries the deviation map"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Map
    );
    assert_eq!(app.workspace.scenes[0].tools.align.ghosted, vec![fixed]);

    app.active_context()
        .expect("live test scene")
        .apply_align_mask_command(crate::align::markings::MaskCommand::FitNowhere);

    assert!(
        app.workspace.scenes[0].tools.align.fitted.is_none(),
        "a mask command revokes the fit the map described"
    );
    assert!(
        !app.workspace.scenes[0].tools.align.settings.show_deviation,
        "the heatmap toggle must not stay on once the fit is gone"
    );
    assert_ne!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Map
    );
    assert!(
        app.workspace.scenes[0].tools.align.ghosted.is_empty(),
        "the companion scan may only be faded while the map is up"
    );
    assert_eq!(
        app.active_context()
            .expect("live test scene")
            .displayed_opacity(fixed, 1.0),
        1.0,
        "the fixed scan returns to its own opacity with the map gone"
    );
}
