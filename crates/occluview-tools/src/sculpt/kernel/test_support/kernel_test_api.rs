//! Test-only kernel API for driving brush strokes, dabs and kernel steps.

use std::sync::atomic::{AtomicBool, Ordering};

use glam::DVec3;

use occluview_sculpt::Dab;

use crate::sculpt::tool::SculptTip;

use crate::sculpt::kernel::{
    BrushMode, BrushSession, BrushStrokeOutcome, KernelStep, kernel_axis, kernel_mode, kernel_tip,
};

/// Test brush stroke described by its center, radius, strength and view direction.
#[derive(Copy, Clone, Debug)]
pub struct BrushStroke {
    /// Brush center in mesh-local millimeters.
    pub center: [f32; 3],
    /// Falloff radius in mesh-local millimeters.
    pub radius_mm: f32,
    /// Brush strength in `0..=1`.
    pub strength: f32,
    /// View direction pointing from the camera toward the surface.
    pub view_dir: [f32; 3],
}

/// Timing and hold state of one test dab.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct DabDose {
    /// Whether the dab repeats a held pointer position.
    pub hold: bool,
    /// Milliseconds elapsed since the previous dab.
    pub elapsed_ms: f32,
}

impl DabDose {
    /// Full-dose dab with no elapsed time and no hold flag.
    pub const FULL_DOSE: Self = Self {
        hold: false,
        elapsed_ms: 0.0,
    };

    /// Held dab carrying the elapsed milliseconds since the previous dab.
    pub fn dwell(elapsed_ms: f32) -> Self {
        Self {
            hold: true,
            elapsed_ms,
        }
    }
}

impl BrushSession {
    #[expect(
        clippy::too_many_arguments,
        reason = "The test API mirrors the sculpt dab parameters."
    )]
    pub(in crate::sculpt) fn apply_dab(
        &mut self,
        stroke: BrushStroke,
        mode: BrushMode,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
        dose: DabDose,
    ) -> BrushStrokeOutcome {
        self.apply_dab_uncancellable(stroke, mode, tip, axis, dose)
    }

    /// Cancellable point dab; discard the session on `None`.
    #[expect(
        clippy::too_many_arguments,
        reason = "The test API mirrors the sculpt dab parameters."
    )]
    pub(in crate::sculpt) fn apply_dab_cancellable(
        &mut self,
        stroke: BrushStroke,
        mode: BrushMode,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
        dose: DabDose,
        cancel: &AtomicBool,
    ) -> Option<BrushStrokeOutcome> {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let outcome = self.apply_dab_uncancellable(stroke, mode, tip, axis, dose);
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        Some(outcome)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The dab helper takes the stroke, mode, tip, axis, and dose."
    )]
    fn apply_dab_uncancellable(
        &mut self,
        stroke: BrushStroke,
        mode: BrushMode,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
        dose: DabDose,
    ) -> BrushStrokeOutcome {
        if !self.stroke_open {
            self.kernel.start_stroke();
            self.stroke_open = true;
        }
        let base_vertex_count = self.vertices.len();
        let base_index_count = self.indices.len();
        let base_revision = self.kernel.topology_revision();
        let radius = f64::from(stroke.radius_mm);
        let view = DVec3::new(
            f64::from(stroke.view_dir[0]),
            f64::from(stroke.view_dir[1]),
            f64::from(stroke.view_dir[2]),
        );
        let mut center = DVec3::new(
            f64::from(stroke.center[0]),
            f64::from(stroke.center[1]),
            f64::from(stroke.center[2]),
        );
        if view.length() > 1e-12 {
            let origin = center - view.normalize_or_zero() * (radius * 2.0 + 1.0);
            if let Some((hit, _)) = self.kernel.raycast(origin, view) {
                center = hit;
            }
        }
        let dab = Dab {
            center,
            radius,
            strength: f64::from(stroke.strength),
            view,
            mode: kernel_mode(mode),
        };
        self.kernel.set_brush_tip(kernel_tip(tip));
        let elapsed_ms = if dose.hold {
            f64::from(dose.elapsed_ms)
        } else {
            occluview_sculpt::DWELL_FULL_DOSE_MS
        };
        self.kernel.set_dab_elapsed_ms(elapsed_ms);
        self.kernel.set_preserve_skirt(false);
        self.kernel.set_dab_axis(kernel_axis(axis));
        let touched = self.kernel.dab(&dab);
        let added = self.kernel.dab_added_parents().to_vec();
        let dirty = self
            .kernel
            .dab_dirty_triangles()
            .iter()
            .map(|&face| face as usize)
            .collect::<Vec<_>>();
        self.finish_kernel_step(KernelStep {
            touched,
            added,
            dirty,
            topology_changed: self.kernel.topology_revision() != base_revision,
            base_vertex_count,
            base_index_count,
        })
    }
}
