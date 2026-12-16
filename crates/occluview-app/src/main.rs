//! `occluview`: the desktop viewer binary. Platform attributes live here;
//! everything else is behind the `occluview_app` library.

#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    occluview_app::main_entry();
}
