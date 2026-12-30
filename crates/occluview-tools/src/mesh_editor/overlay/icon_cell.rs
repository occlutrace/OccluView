//! Icon-and-word cell shared by the mesh editor panels.

use eframe::egui::{Response, Ui, Vec2};

use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, Segment};

/// Content and state of one icon cell.
pub(super) struct IconCell<'a> {
    pub(super) icon: AppIcon,
    pub(super) label: &'a str,
    pub(super) tooltip: &'a str,
    pub(super) enabled: bool,
    pub(super) active: bool,
}

pub(super) fn icon_button(ui: &mut Ui, size: Vec2, cell: IconCell<'_>) -> Response {
    let segment = Segment {
        icon: Some(cell.icon),
        label: cell.label,
        tooltip: Some(cell.tooltip),
        enabled: cell.enabled,
        active: cell.active,
    };
    theme::segment_cell(ui, size, &segment)
}

#[cfg(test)]
mod tests;
