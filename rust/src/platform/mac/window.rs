//! The windows. These functions run on the window thread.

use std::cell::Cell;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSScreen, NSView, NSWindow, NSWindowCollectionBehavior};
use objc2_foundation::NSRect;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::winit::event_loop::EventLoop;
use slint::winit_030::winit::platform::macos::{
    ActivationPolicy, EventLoopBuilderExtMacOS, WindowAttributesExtMacOS,
};
use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{LogicalPosition, LogicalSize};

use crate::types::Rect;
use crate::view::screen_of;

/// As macOS 26 rounds the panel of the Mac app. ui/panel.slint draws an edge with the same corners.
const CORNER: f64 = 16.;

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
    if let Some(renderer) = crate::platform::renderer_in(&config.to_lowercase())? {
        builder = builder.with_renderer_name(renderer);
    }
    slint::platform::set_platform(Box::new(builder.build()?))
        .map_err(slint::PlatformError::SetPlatformError)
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

#[cfg(test)]
pub fn making_panel() -> bool {
    MAKING_PANEL.get()
}

/// The usable part of the screen that holds the anchor.
pub fn visible_area(anchor: Rect) -> Rect {
    let Some(main_thread) = MainThreadMarker::new() else {
        return anchor;
    };
    // The first screen is the main one. AppKit counts up from its bottom edge, and we count down from its top.
    let screens: Vec<_> = NSScreen::screens(main_thread).iter().collect();
    let Some(main) = screens.first() else {
        return anchor;
    };
    let height = main.frame().size.height;
    let frames: Vec<_> = screens
        .iter()
        .map(|screen| from_top(screen.frame(), height))
        .collect();
    let screen = screen_of(anchor, &frames).map_or(main, |number| &screens[number]);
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
            join_all_spaces(&ns_window);
            round_corners(&ns_window);
        }
        if take_keyboard {
            // Showing an open window again does nothing, so ask on every call. Our winit patch keeps this
            // from activating the app, and makes the panel refuse the keys until this call or a click.
            window.focus_window();
        }
    });
    Ok(())
}

/// Software drawing paints every pixel solid, so the window's own layer cuts the corners off. The window is
/// see-through behind them, because Slint asks for that when a window has no frame.
fn round_corners(window: &NSWindow) {
    if let Some(layer) = window.contentView().and_then(|view| view.layer()) {
        layer.setCornerRadius(CORNER);
        layer.setMasksToBounds(true);
    }
}

/// Makes macOS work out the shadow again from what the window shows now.
pub fn refresh_shadow(window: &slint::Window) {
    window.with_winit_window(|window| {
        if let Some(window) = ns_window(window) {
            window.invalidateShadow();
        }
    });
}

/// Hands the window to the window server, which moves it until the button is let go. Call it while the press
/// of the mouse button is handled: AppKit wants that event, and winit passes on the current one.
pub fn drag_window(window: &slint::Window) {
    window.with_winit_window(|window| {
        if window.drag_window().is_err() {
            crate::log::event("panel_drag_failed", &[]);
        }
    });
}

/// Whether the left mouse button is held, in any app.
pub fn mouse_is_down() -> bool {
    NSEvent::pressedMouseButtons() & 1 != 0
}

/// Shows a window made inside `as_panel` and leaves the keyboard where it is. Our winit patch makes the
/// window refuse the keys until the person clicks it.
pub fn show_without_keyboard(window: &slint::Window) -> Result<(), slint::PlatformError> {
    window.show()
}

/// Lets a panel that is shown be seen over another app's full screen. The window must exist, so for one
/// shown before the event loop runs, call this from the loop.
pub fn show_over_full_screen(window: &slint::Window) {
    window.with_winit_window(|window| {
        if let Some(window) = ns_window(window) {
            join_all_spaces(&window);
        }
    });
}

fn join_all_spaces(window: &NSWindow) {
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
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
}
