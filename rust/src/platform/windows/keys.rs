//! Keyboard state checks and atomic Ctrl+C / Ctrl+V sending on Windows.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_C, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
};

use crate::types::{Chord, Sent};

const MODIFIER_KEYS: &[VIRTUAL_KEY] = &[VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN];

/// True if any modifier key (Shift, Ctrl, Alt, Win) is currently held down.
pub fn modifiers_down() -> bool {
    MODIFIER_KEYS.iter().any(|&vk| {
        // SAFETY: `GetAsyncKeyState` is a read-only Win32 query taking a virtual-key code.
        let state = unsafe { GetAsyncKeyState(i32::from(vk.0)) };
        state < 0
    })
}

/// Sends Ctrl+C or Ctrl+V as one `SendInput` call, releasing any keys left down on partial send.
pub fn send(chord: Chord) -> Sent {
    let key = match chord {
        Chord::Copy => VK_C,
        Chord::Paste => VK_V,
    };
    let inputs = [
        key_input(VK_CONTROL, false),
        key_input(key, false),
        key_input(key, true),
        key_input(VK_CONTROL, true),
    ];
    let size = std::mem::size_of::<INPUT>() as i32;
    // SAFETY: `inputs` is a valid, properly sized array of `INPUT` keyboard events.
    let taken = unsafe { SendInput(&inputs, size) };
    if taken as usize == inputs.len() {
        return Sent::All;
    }
    if taken == 0 {
        return Sent::None;
    }

    // `taken` is 1 (Ctrl down), 2 (Ctrl+key down) or 3 (Ctrl down, key up): release what stayed down.
    if taken == 2 {
        let release = [key_input(key, true), key_input(VK_CONTROL, true)];
        // SAFETY: `release` is a valid two-element `INPUT` slice releasing held keys.
        unsafe {
            let _ = SendInput(&release, size);
        }
    } else {
        let release = [key_input(VK_CONTROL, true)];
        // SAFETY: `release` is a valid single-element `INPUT` slice releasing Ctrl.
        unsafe {
            let _ = SendInput(&release, size);
        }
    }
    Sent::Partly
}

fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        },
    }
}
