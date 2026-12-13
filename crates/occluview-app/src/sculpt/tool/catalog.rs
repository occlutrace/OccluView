use crate::sculpt::sculpt_kernel::BrushMode;

/// Exponent of the Smooth Shift dose curve, applied as 1 - (1 - strength)^N.
const SHIFT_STRENGTH_CURVE_POWER: i32 = 3;
/// Multiplier applied to the radius on each wheel detent.
const RADIUS_DETENT_RATIO: f64 = 1.2;
/// Multiplier applied to the strength on each wheel detent.
const STRENGTH_DETENT_RATIO: f64 = 1.3;

/// The available sculpt tools.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SculptToolKind {
    /// Shape material, or carve it away with Shift held.
    #[default]
    AddRemove,
    /// Relaxer: flatten/even the surface; Shift boosts the selected strength.
    Smooth,
}

impl SculptToolKind {
    /// Strength range for this mode, in the kernel's 0..1 units. The slider and
    /// persisted values use the same physical scale.
    pub(crate) const fn strength_range(self) -> (f32, f32) {
        match self {
            Self::AddRemove => (0.05, 1.0),
            Self::Smooth => (0.01, 1.0),
        }
    }

    pub(crate) const fn default_strength(self) -> f32 {
        match self {
            Self::AddRemove => 0.35,
            Self::Smooth => 0.15,
        }
    }

    pub(crate) const fn strength_step(self) -> f32 {
        match self {
            Self::AddRemove => 0.05,
            Self::Smooth => 0.01,
        }
    }

    /// Step strength by the 1.3 wheel ratio, snapped to the slider step, with
    /// at least one step of progress at the range edge.
    pub(crate) fn step_strength(self, current: f32, direction: f32) -> f32 {
        let (min, max) = self.strength_range();
        snap_detent_by_ratio(
            current,
            DetentCatalog {
                min,
                max,
                default: self.default_strength(),
                step: self.strength_step(),
            },
            direction,
            STRENGTH_DETENT_RATIO,
        )
    }

    /// Resolve a dab's mode from the active tool and held modifiers.
    pub(crate) fn brush_mode(self, shift: bool, command: bool) -> BrushMode {
        match self {
            Self::AddRemove if shift && command => BrushMode::Relax,
            Self::AddRemove if shift => BrushMode::Remove,
            Self::AddRemove => BrushMode::Add,
            Self::Smooth => BrushMode::Smooth,
        }
    }

    /// Kernel strength for one dab. Smooth with Shift applies the dose curve;
    /// every other case returns the clamped slider value.
    pub(crate) fn dab_strength(self, intensity01: f32, shift: bool) -> f32 {
        let strength = intensity01.clamp(0.0, 1.0);
        match self {
            Self::Smooth if shift => 1.0 - (1.0 - strength).powi(SHIFT_STRENGTH_CURVE_POWER),
            _ => strength,
        }
    }
}

/// One catalog wheel detent. Canonicalise the decimal value before clamping so
/// repeated notches do not accumulate binary-float drift.
#[derive(Clone, Copy)]
struct DetentCatalog {
    min: f32,
    max: f32,
    default: f32,
    step: f32,
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "The value is clamped to the catalog's f32 bounds before conversion."
)]
fn snap_detent_by_ratio(value: f32, catalog: DetentCatalog, direction: f32, ratio: f64) -> f32 {
    let DetentCatalog {
        min,
        max,
        default,
        step,
    } = catalog;
    // Snap catalog values to six decimals in f64 so ratio and step arithmetic
    // do not accumulate f32 noise.
    let catalog_decimal = |value: f32| (f64::from(value) * 1_000_000.0).round() / 1_000_000.0;
    let min = catalog_decimal(min);
    let max = catalog_decimal(max);
    let step = catalog_decimal(step);
    let current = if value.is_finite() {
        catalog_decimal(value).clamp(min, max)
    } else {
        catalog_decimal(default).clamp(min, max)
    };
    let snap = |candidate: f64| {
        let stepped = (candidate / step).round() * step;
        (stepped * 1_000_000.0).round() / 1_000_000.0
    };
    let scaled = snap(if direction > 0.0 {
        current * ratio
    } else {
        current / ratio
    });
    let minimum_move = snap(if direction > 0.0 {
        current + step
    } else {
        current - step
    });
    let next = if direction > 0.0 {
        minimum_move.max(scaled)
    } else {
        minimum_move.min(scaled)
    };
    next.clamp(min, max) as f32
}

/// The brush tip a dab is stamped with. `kernel_stamp` returns the numeric tag
/// defined by `occluview_geometry::TipStamp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SculptTip {
    /// Spherical falloff: the all-round shaping stamp.
    #[default]
    Ball,
    /// Narrow, travel-aligned blade with a blended transverse shoulder.
    Knife,
    /// Flat plateau with a soft rim, for levelling one face.
    Cylinder,
}

impl SculptTip {
    /// Every tip, in the order the Sculpt panel offers them.
    pub(crate) const ALL: [Self; 3] = [Self::Ball, Self::Knife, Self::Cylinder];

    /// Catalog radius range in physical millimetres.
    pub(crate) const fn radius_range_mm(self) -> (f32, f32) {
        match self {
            Self::Ball => (0.25, 4.0),
            Self::Knife => (0.25, 2.5),
            Self::Cylinder => (0.25, 2.0),
        }
    }

    pub(crate) const fn default_radius_mm(self) -> f32 {
        match self {
            Self::Ball => 0.75,
            Self::Knife | Self::Cylinder => 0.5,
        }
    }

    pub(crate) const fn radius_step_mm() -> f32 {
        0.05
    }

    /// Step the radius by the 1.2 wheel ratio within the tip's physical range.
    pub(crate) fn step_radius_mm(self, current: f32, direction: f32) -> f32 {
        let (min, max) = self.radius_range_mm();
        snap_detent_by_ratio(
            current,
            DetentCatalog {
                min,
                max,
                default: self.default_radius_mm(),
                step: Self::radius_step_mm(),
            },
            direction,
            RADIUS_DETENT_RATIO,
        )
    }

    /// The kernel's tip discriminant.
    pub(crate) fn kernel_stamp(self) -> u32 {
        match self {
            Self::Ball => 0,
            Self::Knife => 1,
            Self::Cylinder => 2,
        }
    }

    /// Localization key for the tip's name.
    pub(crate) fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Ball => crate::i18n::message_id!("meshedit-sculpt-tip-ball"),
            Self::Knife => crate::i18n::message_id!("meshedit-sculpt-tip-knife"),
            Self::Cylinder => crate::i18n::message_id!("meshedit-sculpt-tip-cylinder"),
        }
    }

    /// Localization key for the tip's explanation.
    pub(crate) fn hint_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Ball => crate::i18n::message_id!("meshedit-sculpt-tip-ball-hint"),
            Self::Knife => crate::i18n::message_id!("meshedit-sculpt-tip-knife-hint"),
            Self::Cylinder => crate::i18n::message_id!("meshedit-sculpt-tip-cylinder-hint"),
        }
    }
}

