//! The tray and its menu.

use super::{App, bring_up, with};
use crate::ui::Tray;
use crate::{history, platform};

pub(super) fn show() -> Result<Tray, Box<dyn std::error::Error>> {
    let tray = Tray::new()?;
    tray.set_picture(platform::tray_picture()?);
    platform::tray_shown();
    tray.set_history_shown(history::AVAILABLE);
    connect(&tray);
    Ok(tray)
}

/// Joins the menu to the app.
pub(super) fn connect(tray: &Tray) {
    tray.on_open_history(with(App::open_history));
    tray.on_open_settings(with(App::open_settings));
    tray.on_open_about(with(|app| bring_up(&app.about)));
    tray.on_pause_toggled(|paused| {
        if let Some(app) = super::app() {
            app.set_paused(paused);
        }
    });
    tray.on_quit(with(App::quit));
}
