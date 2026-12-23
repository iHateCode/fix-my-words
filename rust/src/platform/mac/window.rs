//! The windows. These functions run on the window thread.

use std::cell::Cell;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSScreen, NSView, NSWindow, NSWindowCollectionBehavior};
use objc2_foundation::NSRect;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::winit::event_loop::EventLoop;
use slint::winit_030::winit::platform::macos::{
    ActivationPolicy, EventLoopBuilderExtMacOS, WindowAttributesExtMacOS,
};
use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{LogicalPosition, LogicalSize};

use crate::types::Rect;

thread_local! {
    /// Slint asks how to make a window before the window has a name, so this says which one it is.
    static MAKING_PANEL: Cell<bool> = const { Cell::new(false) };
}

pub fn init_backend() -> Result<(), slint::PlatformError> {
    let mut events = EventLoop::with_user_event();
    events
        .with_activation_policy(ActivationPolicy::Accessory)
        .with_activate_ignoring_other_apps(false)
        // Its hidden Cmd+Q would end the app at once, in the middle of a paste too.
        .with_default_menu(false);
    // Built here, not with `slint::BackendSelector`: on activation Slint adds its own menu bar, whose Cmd+Q
    // and Cmd+H pass by our Quit, and only the internal backend crate can switch it off. When Slint is
    // updated, compare this with `BackendSelector::select` and see that the switch still works.
    let config = std::env::var("SLINT_BACKEND").unwrap_or_default();
    let mut builder = i_slint_backend_winit::Backend::builder()
        .with_default_menu_bar(false)
        .with_event_loop_builder(events)
        .with_window_attributes_hook(|attributes| attributes.with_panel(MAKING_PANEL.get()));
    if let Some(renderer) = renderer_in(&config.to_lowercase())? {
        builder = builder.with_renderer_name(renderer);
    }
    slint::platform::set_platform(Box::new(builder.build()?))
        .map_err(slint::PlatformError::SetPlatformError)
}

/// The renderer that `SLINT_BACKEND` names, read as `BackendSelector` reads it. The tests on screen use it.
fn renderer_in(config: &str) -> Result<Option<&str>, slint::PlatformError> {
    let (backend, renderer) = config.split_once('-').unwrap_or(match config {
        "gl" | "winit" => ("winit", ""),
        "femtovg" | "skia" | "vello" => ("winit", config),
        "sw" | "software" => ("winit", "software"),
        other => (other, ""),
    });
    if !matches!(backend, "" | "winit") {
        return Err(format!("{backend} backend requested but it is not available").into());
    }
    Ok(Some(renderer).filter(|renderer| !renderer.is_empty()))
}

/// Runs `create` so that the window it makes is the floating panel. Window thread.
pub fn as_panel<T>(create: impl FnOnce() -> T) -> T {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            MAKING_PANEL.set(false);
        }
    }
    let _clear = Clear; // runs even if `create` panics
    MAKING_PANEL.set(true);
    create()
}

/// The usable part of the screen that holds the anchor.
pub fn visible_area(anchor: Rect) -> Rect {
    let Some(main_thread) = MainThreadMarker::new() else {
        return anchor;
    };
    let screens = NSScreen::screens(main_thread);
    // The first screen is the main one. AppKit counts up from its bottom edge, and we count down from its top.
    let Some(main) = screens.firstObject() else {
        return anchor;
    };
    let height = main.frame().size.height;
    let centre = (
        anchor.x.saturating_add(anchor.width / 2),
        anchor.y.saturating_add(anchor.height / 2),
    );
    let screen = screens
        .iter()
        .find(|screen| holds(from_top(screen.frame(), height), centre))
        .unwrap_or(main);
    from_top(screen.visibleFrame(), height)
}

fn from_top(rect: NSRect, main_height: f64) -> Rect {
    Rect {
        x: rect.origin.x.round() as i32,
        y: (main_height - rect.origin.y - rect.size.height).round() as i32,
        width: rect.size.width.round() as i32,
        height: rect.size.height.round() as i32,
    }
}

fn holds(rect: Rect, (x, y): (i32, i32)) -> bool {
    (rect.x..rect.x.saturating_add(rect.width)).contains(&x)
        && (rect.y..rect.y.saturating_add(rect.height)).contains(&y)
}

/// Without `take_keyboard` the other app keeps the keys until the person clicks the panel. A panel that
/// already has them keeps them.
pub fn show_panel(
    window: &slint::Window,
    at: Rect,
    take_keyboard: bool,
) -> Result<(), slint::PlatformError> {
    window.set_size(LogicalSize::new(at.width as f32, at.height as f32));
    window.set_position(LogicalPosition::new(at.x as f32, at.y as f32));
    window.show()?;
    window.with_winit_window(|window| {
        if let Some(ns_window) = ns_window(window) {
            ns_window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary,
            );
        }
        if take_keyboard {
            // Showing an open window again does nothing, so ask on every call. Our winit patch keeps this
            // from activating the app, and makes the panel refuse the keys until this call or a click.
            window.focus_window();
        }
    });
    Ok(())
}

/// Brings an ordinary window of ours to the front, with the keyboard.
pub fn focus_window(window: &slint::Window) {
    window.with_winit_window(|window| window.focus_window());
}

pub fn hide_panel(window: &slint::Window) -> Result<(), slint::PlatformError> {
    window.hide()
}

pub fn has_keyboard(window: &slint::Window) -> bool {
    window
        .with_winit_window(ns_window)
        .flatten()
        .is_some_and(|window| window.isKeyWindow())
}

fn ns_window(window: &winit::window::Window) -> Option<Retained<NSWindow>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: winit's handle points at the live content view, and winit gives it only on the main thread.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    view.window()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_window_made_inside_as_panel_is_a_panel() {
        assert!(as_panel(|| MAKING_PANEL.get()));
        assert!(!MAKING_PANEL.get());
        let _ = std::panic::catch_unwind(|| as_panel(|| panic!()));
        assert!(!MAKING_PANEL.get());
    }

    #[test]
    fn slint_backend_names_the_renderer() {
        let named = |config| renderer_in(config).unwrap();
        assert_eq!(named(""), None);
        assert_eq!(named("winit"), None);
        assert_eq!(named("winit-software"), Some("software"));
        assert_eq!(named("sw"), Some("software"));
        assert_eq!(named("femtovg"), Some("femtovg"));
        assert!(renderer_in("qt").is_err());
    }
}
