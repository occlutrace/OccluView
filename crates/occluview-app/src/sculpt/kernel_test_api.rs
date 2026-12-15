use std::sync::atomic::{AtomicBool, Ordering};

use glam::DVec3;

use occluview_sculpt::{Dab, TipStamp};

use crate::sculpt::tool::SculptTip;

use super::{kernel_mode, BrushMode, BrushSession, BrushStrokeOutcome, KernelStep};

#[derive(Copy, Clone, Debug)]
pub(crate) struct BrushStroke {
    pub(crate) center: [f32; 3],
    /// Falloff radius in mesh-local millimeters.
    pub(crate) radius_mm: f32,
    pub(crate) strength: f32,
    pub(crate) view_dir: [f32; 3],
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct DabDose {
    /// Repeats the previous position while the button is held.
    pub(crate) hold: bool,
    /// Dwell this dab stands for, in milliseconds, when `hold`.
    pub(crate) elapsed_ms: f32,
}

impl DabDose {
    /// A dab that travelled its own spacing, or the first of a stroke.
    pub(crate) const FULL_DOSE: Self = Self {
        hold: false,
        elapsed_ms: 0.0,
    };

    pub(crate) fn dwell(elapsed_ms: f32) -> Self {
        Self {
            hold: true,
            elapsed_ms,
        }
    }
}

impl BrushSession {
    /// Apply one test dab standing for `dose` of dwell, with the knife along `axis`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_dab(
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
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_dab_cancellable(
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

    #[allow(clippy::too_many_arguments)]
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
        // Project the center onto the surface the kernel floods around.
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
        self.kernel
            .set_brush_tip(TipStamp::from_u32(tip.kernel_stamp()).unwrap_or(TipStamp::Ball));
        let elapsed_ms = if dose.hold {
            f64::from(dose.elapsed_ms)
        } else {
            occluview_sculpt::DWELL_FULL_DOSE_MS
        };
        self.kernel.set_dab_elapsed_ms(elapsed_ms);
        self.kernel.set_preserve_skirt(false);
        self.kernel.set_dab_axis(
            axis.map(|axis| DVec3::new(f64::from(axis[0]), f64::from(axis[1]), f64::from(axis[2]))),
        );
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
