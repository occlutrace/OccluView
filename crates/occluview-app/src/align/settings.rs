use occluview_align::{DeviationSettings, Orientation, RampMode, RampSettings};

/// Upper limit of the heatmap display range, in millimeters.
pub(in crate::align) const DISPLAY_MAX_MM: f64 = 0.10;
const DISPLAY_MIN_MM: f64 = 0.0;
/// Lowest display range the panel accepts, in millimeters.
pub(in crate::align) const WORKING_SCALE_MIN_MM: f64 = 0.0;
/// Default tolerance band for the deviation statistics, in millimeters.
const DEFAULT_TOLERANCE_MM: f64 = 0.01;

/// Align Scans settings; distances in millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AlignSettings {
    pub(crate) influence_radius_mm: f64,
    pub(crate) orientation: Orientation,
    pub(crate) scale_mm: f64,
    pub(crate) min_display_mm: f64,
    /// Tolerance band the statistics report, in millimeters.
    pub(crate) tolerance_mm: f64,
    pub(crate) ramp_mode: RampMode,
    pub(crate) show_deviation: bool,
}

impl Default for AlignSettings {
    fn default() -> Self {
        Self {
            influence_radius_mm: 2.0,
            orientation: Orientation::Match,
            scale_mm: DISPLAY_MAX_MM,
            min_display_mm: DISPLAY_MIN_MM,
            tolerance_mm: DEFAULT_TOLERANCE_MM,
            ramp_mode: RampMode::Magnitude,
            show_deviation: true,
        }
    }
}

impl AlignSettings {
    /// Best-fit search settings with the normal policy implied by `orientation`.
    pub(in crate::align) fn search(self) -> occluview_align::SearchSettings {
        use occluview_align::{NormalPolicy, SearchSettings};
        SearchSettings {
            normal_policy: match self.orientation {
                Orientation::Match => NormalPolicy::Match,
                Orientation::Inverted => NormalPolicy::Opposed,
                Orientation::Ignored => NormalPolicy::Unsigned,
            },
            ..SearchSettings::default()
        }
    }

    /// Deviation settings from the influence radius and orientation.
    pub(in crate::align) fn deviation(self) -> DeviationSettings {
        DeviationSettings {
            influence_radius_mm: self.influence_radius_mm,
            orientation: self.orientation,
        }
    }

    /// Display range (min, max) in millimeters, clamped within the working bounds; NaN uses the default.
    pub(in crate::align) fn display_limits(self) -> (f64, f64) {
        let scale_mm = if self.scale_mm.is_nan() {
            DISPLAY_MAX_MM
        } else {
            self.scale_mm
        }
        .clamp(WORKING_SCALE_MIN_MM, DISPLAY_MAX_MM);
        let min_mm = if self.min_display_mm.is_nan() {
            DISPLAY_MIN_MM
        } else {
            self.min_display_mm
        }
        .clamp(WORKING_SCALE_MIN_MM, scale_mm);
        (min_mm, scale_mm)
    }

    /// Heatmap color ramp from the clamped display range, tolerance, and ramp mode.
    pub(in crate::align) fn ramp(self) -> RampSettings {
        let (min_mm, scale_mm) = self.display_limits();
        RampSettings {
            min_mm,
            scale_mm,
            tolerance_mm: self.tolerance_mm,
            bands: None,
            mode: self.ramp_mode,
        }
    }
}

/// Whether the influence radius or orientation changed; a landed fit and its map are then stale.
pub(crate) fn fit_inputs_changed(before: AlignSettings, after: AlignSettings) -> bool {
    before.influence_radius_mm.to_bits() != after.influence_radius_mm.to_bits()
        || before.orientation != after.orientation
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
