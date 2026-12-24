//! Fix My Words in Rust, a proof of concept: one app for Mac and Windows.

/// The crate's version and the commit: see `build_version.rs`.
pub const VERSION: &str = env!("FMW_VERSION");

pub mod app;
pub mod changes;
pub mod commands_tab;
pub mod commands_window;
pub mod controller;
pub mod core;
pub mod diagnostics;
pub mod history;
pub mod history_window;
pub mod key_store;
pub mod list;
pub mod log;
pub mod platform;
pub mod settings;
pub mod settings_window;
pub mod shortcuts;
pub mod shortcuts_window;
pub mod spot;
pub mod start;
pub mod start_window;
pub mod store;
pub mod text_flow;
pub mod types;
pub mod view;
pub mod winit_keys;

/// The windows and the tray, generated from `ui/app.slint`.
pub mod ui {
    slint::include_modules!();
}
