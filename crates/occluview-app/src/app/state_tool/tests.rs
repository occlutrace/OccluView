use super::*;

#[test]
fn tools_start_idle_with_no_modal_tool_armed() {
    let tools = ToolState::new();

    assert!(!tools.bridge_split_active());
    assert!(tools.sculpt.armed.is_none());
    assert!(!tools.bridge_split_disc.is_active());
    assert!(!tools.cut_view.is_active());
    assert!(!tools.measure.is_active());
    assert!(!tools.align.tool.is_armed());
}
