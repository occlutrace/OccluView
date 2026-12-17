//! Desktop integration: shell surfaces, recent files, state paths, graphics
//! info, single instance and updates. Startup stays at the crate root.

#[cfg(not(any(test, feature = "test-support")))]
#[path = "paths/production.rs"]
pub mod paths;

#[cfg(any(test, feature = "test-support"))]
#[path = "paths/test_support.rs"]
pub mod paths;

pub mod graphics_info;

#[cfg(windows)]
pub mod jump_list;

#[cfg(any(windows, test))]
mod jump_list_model;

pub mod recent_files;

#[cfg(windows)]
pub mod shell_refresh;

pub mod single_instance;

pub mod update_notice;
