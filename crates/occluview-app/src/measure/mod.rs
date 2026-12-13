//! Measuring the scene: rulers, angles, and wall thickness.
//!
//! One child per concern: `tool` holds tool state and geometry, `ruler`
//! resolves rulers into drawable segments, `overlay` paints them, and `draw`
//! holds the paint primitives shared by that overlay and the Section-panel
//! ruler.

pub(crate) mod draw;
pub(crate) mod overlay;
pub(crate) mod ruler;
pub(crate) mod tool;

pub(crate) use self::draw as measure_draw;
pub(crate) use self::overlay as measure_overlay;
pub(crate) use self::ruler as measure_ruler;
pub(crate) use self::tool as measure_tool;
