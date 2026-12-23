// No console window on Windows: it would open in front of the user's app.
#![windows_subsystem = "windows"]

use std::process::ExitCode;

use fix_my_words_poc::{app, log};

fn main() -> ExitCode {
    log::hide_panic_messages();
    match app::run() {
        Ok(()) => ExitCode::SUCCESS,
        // The error's own words are not printed: they could quote the user's text.
        Err(_) => {
            log::event("app.failed", &[]);
            ExitCode::FAILURE
        }
    }
}
