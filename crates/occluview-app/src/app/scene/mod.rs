//! Scene lifecycle (install, material update, clear), structural commits,
//! whole-scene export and the empty-viewport context menu.

mod commit;

mod export;

mod lifecycle;

mod menu;

pub(super) use self::commit::reconcile_scene_paths;
