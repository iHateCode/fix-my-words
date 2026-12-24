//! Windows panel and backend helpers. Every public function here runs on the window thread.

use std::cell::Cell;
use std::ffi::c_void;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetSystemMetrics, HWND_TOPMOST, IsWindowVisible, SM_CXSCREEN, SM_CYSCREEN,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos,
    ShowWindow,
};

use crate::types::Rect;

thread_local! {
    static CREATING_PANEL: Cell<bool> = const { Cell::new(false) };
}

struct PanelCreateGuard(bool);

impl Drop for PanelCreateGuard {
    fn drop(&mut self) {
        CREATING_PANEL.with(|flag| flag.set(self.0));
    }
}

pub fn init_backend() -> Result<(), slint::PlatformError> {
    let config = std::env::var("SLINT_BACKEND").unwrap_or_default();
    let mut selector =
        slint::BackendSelector::new().with_winit_window_attributes_hook(|attributes| {
            let is_panel = CREATING_PANEL.with(Cell::get);
            if is_panel {
                attributes.with_skip_taskbar(true)
            } else {
                attributes
            }
        });
    if let Some(renderer) = crate::platform::renderer_in(&config.to_lowercase())? {
        selector = selector.renderer_name(renderer.into());
    }
    selector.select()
}

/// Runs `create` so that the window it makes is the floating panel. Window thread.
pub fn as_panel<T>(create: impl FnOnce() -> T) -> T {
    let previous = CREATING_PANEL.with(|flag| flag.replace(true));
    let _guard = PanelCreateGuard(previous);
    create()
}

#[cfg(test)]
pub fn making_panel() -> bool {
    CREATING_PANEL.get()
}

/// The usable part of the screen that holds the anchor, in physical pixels.
pub fn visible_area(anchor: Rect) -> Rect {
    let rect = RECT {
        left: anchor.x,
        top: anchor.y,
        right: anchor.x.saturating_add(anchor.width.max(1)),
        bottom: anchor.y.saturating_add(anchor.height.max(1)),
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `rect` and `info` are valid stack structs with `cbSize` set for `GetMonitorInfoW`.
    let ok = unsafe {
        let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
        !monitor.is_invalid() && GetMonitorInfoW(monitor, &mut info).as_bool()
    };
    if ok {
        return Rect {
            x: info.rcWork.left,
            y: info.rcWork.top,
            width: info.rcWork.right.saturating_sub(info.rcWork.left).max(1),
            height: info.rcWork.bottom.saturating_sub(info.rcWork.top).max(1),
        };
    }
    // SAFETY: `GetSystemMetrics` is a pure read-only query of the primary screen dimensions.
    let (width, height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    Rect {
        x: 0,
        y: 0,
        width: width.max(1),
        height: height.max(1),
    }
}

pub fn show_panel(
    window: &slint::Window,
    at: Rect,
    take_keyboard: bool,
) -> Result<(), slint::PlatformError> {
    let previous_fg = if take_keyboard {
        HWND::default()
    } else {
        // SAFETY: `GetForegroundWindow` is a read-only query with no pointer arguments.
        unsafe { GetForegroundWindow() }
    };

    window.set_position(slint::PhysicalPosition::new(at.x, at.y));
    if at.width > 0 && at.height > 0 {
        window.set_size(slint::PhysicalSize::new(at.width as u32, at.height as u32));
    }
    if take_keyboard || !window.is_visible() {
        window.show()?;
    }

    let Some(hwnd) = window_hwnd(window) else {
        return Ok(());
    };

    let mut flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
    if at.width <= 0 || at.height <= 0 {
        flags |= SWP_NOSIZE;
    }

    // SAFETY: `hwnd` is the live Win32 handle of our own Slint window on the window thread.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            at.x,
            at.y,
            at.width.max(1),
            at.height.max(1),
            flags,
        );
        if take_keyboard {
            come_forward(hwnd);
        } else if !previous_fg.0.is_null() && previous_fg != hwnd {
            let _ = SetForegroundWindow(previous_fg);
        }
    }
    Ok(())
}

/// Shows a window and gives the keyboard straight back to the window that had it.
pub fn show_without_keyboard(window: &slint::Window) -> Result<(), slint::PlatformError> {
    // SAFETY: `GetForegroundWindow` is a read-only query with no pointer arguments.
    let previous = unsafe { GetForegroundWindow() };
    window.show()?;
    if !previous.0.is_null() && window_hwnd(window) != Some(previous) {
        // SAFETY: Windows checks the handle, so a window that has closed meanwhile only makes this fail.
        unsafe {
            let _ = SetForegroundWindow(previous);
        }
    }
    Ok(())
}

/// Brings an ordinary window of ours to the front, with the keyboard.
pub fn focus_window(window: &slint::Window) {
    if let Some(hwnd) = window_hwnd(window) {
        come_forward(hwnd);
    }
}

/// Never call winit's `focus_window()`, which synthesises Alt on Windows.
fn come_forward(hwnd: HWND) {
    // SAFETY: `hwnd` is the live Win32 handle of our own Slint window on the window thread.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn hide_panel(window: &slint::Window) -> Result<(), slint::PlatformError> {
    window.hide()
}

pub fn has_keyboard(window: &slint::Window) -> bool {
    if !window.is_visible() {
        return false;
    }
    let Some(hwnd) = window_hwnd(window) else {
        return false;
    };
    // SAFETY: `IsWindowVisible` and `GetForegroundWindow` are read-only queries on live HWNDs.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let fg = GetForegroundWindow();
        !fg.0.is_null() && fg == hwnd
    }
}

fn window_hwnd(window: &slint::Window) -> Option<HWND> {
    window
        .with_winit_window(|winit_window| {
            let handle = winit_window.window_handle().ok()?.as_raw();
            let RawWindowHandle::Win32(win32) = handle else {
                return None;
            };
            Some(HWND(win32.hwnd.get() as *mut c_void))
        })
        .flatten()
}

/// Windows has no full-screen spaces, so there is nothing to do.
pub fn show_over_full_screen(_window: &slint::Window) {}

/// Windows draws the corners and the shadow itself.
pub fn refresh_shadow(_window: &slint::Window) {}

/// Lets Windows move the window until the button is let go. Call it while the press is handled.
pub fn drag_window(window: &slint::Window) {
    window.with_winit_window(|window| {
        if window.drag_window().is_err() {
            crate::log::event("panel_drag_failed", &[]);
        }
    });
}

/// Only the Mac needs to know: Windows holds our loop while the person drags a window.
pub fn mouse_is_down() -> bool {
    false
}
