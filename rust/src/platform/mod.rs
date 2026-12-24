use crate::log;
use crate::types::*;
use std::time::Duration;

/// Everything the shared code needs from the system. Called only from the worker thread, except that
/// `history::copy_kept` calls `set_clipboard_text` from the window thread, under the clipboard flag.
/// A call that cannot get an answer in time gives the careful answer noted beside it.
pub trait Desktop: Send {
    fn front_target(&self) -> Option<Target>; // None
    /// The bundle id of the app that `target` is in, only to be logged through `log::Safe::app`.
    fn app_id(&self, _target: Target) -> Option<String> {
        None
    }
    fn access(&self, target: Target) -> Access; // Blocked
    fn anchor(&self, target: Target) -> Rect; // selection, caret, or else the pointer
    fn read_direct(&self, target: Target) -> DirectRead; // Password if the box gives no answer (800 ms limit), so nothing is copied
    fn bring_to_front(&self, target: Target);
    fn is_focused(&self, target: Target) -> bool; // false
    fn modifiers_down(&self) -> bool; // true
    fn send(&self, chord: Chord) -> Sent;
    fn clipboard_count(&self) -> u64;
    fn save_clipboard(&self) -> Saved; // Unsafe
    fn clipboard_text(&self) -> Result<Option<String>, Busy>;
    /// `private`: with the marks that make clipboard managers skip it.
    fn set_clipboard_text(&self, text: &str, private: bool) -> Result<(), SetTextError>;
    fn restore_clipboard(&self, saved: &Snapshot) -> Result<(), Busy>;
    fn clear_clipboard(&self) -> Result<(), Busy>; // only to put back Saved::Empty
    fn forget_copy(&self, text: &str); // Windows: delete from Win+V history. Mac: nothing
    fn pause(&self, time: Duration); // tests return at once
}

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(target_os = "windows")]
mod windows;
/// Named here, and not in `windows`, so that its tests also run on the Mac.
#[cfg(any(target_os = "windows", test))]
#[path = "windows/rules.rs"]
mod windows_rules;
#[cfg(target_os = "windows")]
pub use windows::*;

/// The renderer to ask Slint for: the one that `SLINT_BACKEND` names, read as `BackendSelector` reads it,
/// or software drawing when it is unset or empty, because FemtoVG uses more memory. None leaves the
/// choice to Slint. Logs what was asked for, as a fixed word. The tests on screen set the variable.
fn renderer_in(config: &str) -> Result<Option<&str>, slint::PlatformError> {
    let (backend, renderer) = config.split_once('-').unwrap_or(match config {
        "" => ("", "software"),
        "gl" | "winit" => ("winit", ""),
        "femtovg" | "skia" | "vello" => ("winit", config),
        "sw" | "software" => ("winit", "software"),
        other => (other, ""),
    });
    if !matches!(backend, "" | "winit") {
        return Err(format!("{backend} backend requested but it is not available").into());
    }
    log::event(
        match renderer {
            "software" => "renderer.software",
            "femtovg" => "renderer.femtovg",
            "" => "renderer.unnamed",
            _ => "renderer.other",
        },
        &[],
    );
    Ok(Some(renderer).filter(|renderer| !renderer.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_drawing_unless_slint_backend_names_another() {
        let named = |config| renderer_in(config).unwrap();
        assert_eq!(named(""), Some("software"));
        assert_eq!(named("winit"), None);
        assert_eq!(named("winit-software"), Some("software"));
        assert_eq!(named("sw"), Some("software"));
        assert_eq!(named("femtovg"), Some("femtovg"));
        assert_eq!(named("winit-femtovg"), Some("femtovg"));
        assert!(renderer_in("qt").is_err());
    }
}
