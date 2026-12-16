//! In-slice measuring ruler and the docked Section panel.

mod model;

mod panel;

pub(crate) use model::{CursorZoom, CutRuler, SliceBasis, SliceCam, SlicePlaneMap};
pub(crate) use panel::{
    SectionDisplay, SectionPanelCommand, SectionPanelInput, SectionRender, SliceMeasureMode,
    section_image_rect_for, section_panel_contains, section_panel_rect,
    show_section_panel_with_basis,
};
