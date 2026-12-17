//! Sculpt tool catalog: tool kinds, brush modes, tips, strength curves and detents.

use crate::sculpt::kernel::BrushMode;

const SHIFT_STRENGTH_CURVE_POWER: i32 = 3;

const RADIUS_DETENT_RATIO: f64 = 1.2;

const STRENGTH_DETENT_RATIO: f64 = 1.3;

/// Minimum strength for the add/remove tool.
const ADD_REMOVE_MIN_STRENGTH: f32 = 0.05;

/// Minimum strength for the smooth tool.
const SMOOTH_MIN_STRENGTH: f32 = 0.01;

/// Default strength for the add/remove tool.
const ADD_REMOVE_DEFAULT_STRENGTH: f32 = 0.35;

/// Default strength for the smooth tool.
const SMOOTH_DEFAULT_STRENGTH: f32 = 0.15;

/// Wheel step for the add/remove strength.
const ADD_REMOVE_STRENGTH_STEP: f32 = 0.05;

/// Wheel step for the smooth strength.
const SMOOTH_STRENGTH_STEP: f32 = 0.01;

/// Fixed-point scale used to round catalog values to six decimals.
const CATALOG_DECIMAL_SCALE: f64 = 1_000_000.0;

/// Minimum radius shared by all sculpt tips, in millimeters.
const TIP_MIN_RADIUS_MM: f32 = 0.25;

/// Maximum ball tip radius, in millimeters; a domain value, not a layout step.
const BALL_MAX_RADIUS_MM: f32 = 4.0_f32;

/// Maximum knife tip radius, in millimeters.
const KNIFE_MAX_RADIUS_MM: f32 = 2.5;

/// Default ball tip radius, in millimeters.
const BALL_DEFAULT_RADIUS_MM: f32 = 0.75;

/// Wheel step for sculpt tip radius, in millimeters.
const TIP_RADIUS_STEP_MM: f32 = 0.05;

/// Tool kind for freeform sculpting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SculptToolKind {
    #[default]
    /// Deposit or erode material.
    AddRemove,
    /// Smooth and relax the surface.
    Smooth,
}

impl SculptToolKind {
    /// Allowed `(min, max)` strength range for the tool.
    pub const fn strength_range(self) -> (f32, f32) {
        match self {
            Self::AddRemove => (ADD_REMOVE_MIN_STRENGTH, 1.0),
            Self::Smooth => (SMOOTH_MIN_STRENGTH, 1.0),
        }
    }

    /// Default strength for the tool.
    pub const fn default_strength(self) -> f32 {
        match self {
            Self::AddRemove => ADD_REMOVE_DEFAULT_STRENGTH,
            Self::Smooth => SMOOTH_DEFAULT_STRENGTH,
        }
    }

    /// Wheel step for the tool's strength.
    pub const fn strength_step(self) -> f32 {
        match self {
            Self::AddRemove => ADD_REMOVE_STRENGTH_STEP,
            Self::Smooth => SMOOTH_STRENGTH_STEP,
        }
    }

    /// Step strength one detent in `direction` and snap to the catalog step.
    pub fn step_strength(self, current: f32, direction: f32) -> f32 {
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

    /// Brush mode for the tool with the given modifier keys.
    pub fn brush_mode(self, shift: bool, command: bool) -> BrushMode {
        match self {
            Self::AddRemove if shift && command => BrushMode::Relax,
            Self::AddRemove if shift => BrushMode::Remove,
            Self::AddRemove => BrushMode::Add,
            Self::Smooth => BrushMode::Smooth,
        }
    }

    /// Kernel strength for one dab, clamped to 0..=1; Shift boosts Smooth strength.
    pub fn dab_strength(self, intensity01: f32, shift: bool) -> f32 {
        let strength = if intensity01.is_nan() {
            0.0
        } else {
            intensity01.clamp(0.0, 1.0)
        };
        match self {
            Self::Smooth if shift => 1.0 - (1.0 - strength).powi(SHIFT_STRENGTH_CURVE_POWER),
            _ => strength,
        }
    }
}

#[derive(Clone, Copy)]
struct DetentCatalog {
    min: f32,
    max: f32,
    default: f32,
    step: f32,
}

/// Step one wheel notch inward or outward and snap to the catalog step, within `min..=max`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "Catalog arithmetic uses f64 decimals; the clamped six-decimal result is stored as the nearest f32 UI value."
)]
fn snap_detent_by_ratio(value: f32, catalog: DetentCatalog, direction: f32, ratio: f64) -> f32 {
    let DetentCatalog {
        min,
        max,
        default,
        step,
    } = catalog;
    // Six decimals in f64 so ratio and step arithmetic do not accumulate f32 noise.
    let catalog_decimal =
        |value: f32| (f64::from(value) * CATALOG_DECIMAL_SCALE).round() / CATALOG_DECIMAL_SCALE;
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
        (stepped * CATALOG_DECIMAL_SCALE).round() / CATALOG_DECIMAL_SCALE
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

/// Tip shape of the sculpt brush.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SculptTip {
    #[default]
    /// Spherical tip.
    Ball,
    /// Knife-edge tip.
    Knife,
    /// Flat cylindrical tip.
    Cylinder,
}

impl SculptTip {
    /// All tips in display order.
    pub const ALL: [Self; 3] = [Self::Ball, Self::Knife, Self::Cylinder];

    /// Allowed `(min, max)` radius range for the tip, in millimeters.
    pub const fn radius_range_mm(self) -> (f32, f32) {
        match self {
            Self::Ball => (TIP_MIN_RADIUS_MM, BALL_MAX_RADIUS_MM),
            Self::Knife => (TIP_MIN_RADIUS_MM, KNIFE_MAX_RADIUS_MM),
            Self::Cylinder => (TIP_MIN_RADIUS_MM, 2.0),
        }
    }

    /// Default radius for the tip, in millimeters.
    pub const fn default_radius_mm(self) -> f32 {
        match self {
            Self::Ball => BALL_DEFAULT_RADIUS_MM,
            Self::Knife | Self::Cylinder => 0.5,
        }
    }

    /// Wheel step for tip radius in millimeters.
    pub const fn radius_step_mm() -> f32 {
        TIP_RADIUS_STEP_MM
    }

    /// Step radius one detent in `direction` and snap to the catalog step.
    pub fn step_radius_mm(self, current: f32, direction: f32) -> f32 {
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

    /// Tip id expected by `occluview_sculpt::TipStamp::from_u32`.
    pub(in crate::sculpt) fn kernel_stamp(self) -> u32 {
        match self {
            Self::Ball => 0,
            Self::Knife => 1,
            Self::Cylinder => 2,
        }
    }

    /// Localized label message id for the tip.
    pub fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Ball => crate::i18n::message_id!("meshedit-sculpt-tip-ball"),
            Self::Knife => crate::i18n::message_id!("meshedit-sculpt-tip-knife"),
            Self::Cylinder => crate::i18n::message_id!("meshedit-sculpt-tip-cylinder"),
        }
    }

    /// Localized hint message id for the tip.
    pub fn hint_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Ball => crate::i18n::message_id!("meshedit-sculpt-tip-ball-hint"),
            Self::Knife => crate::i18n::message_id!("meshedit-sculpt-tip-knife-hint"),
            Self::Cylinder => crate::i18n::message_id!("meshedit-sculpt-tip-cylinder-hint"),
        }
    }
}
