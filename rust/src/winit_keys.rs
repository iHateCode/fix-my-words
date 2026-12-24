//! The recorder's keys, from winit's events of one window.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::str::FromStr;
use std::time::Duration;

use global_hotkey::hotkey::{Code, Modifiers};
use slint::winit_030::winit::event::{ElementState, WindowEvent};
use slint::winit_030::winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use slint::winit_030::{EventResult, WinitWindowAccessor};

use crate::core::shortcut::{Heard, KeyPress, KeySource};

type Listener = Rc<dyn Fn(Heard)>;

#[derive(Default)]
struct State {
    heard: RefCell<Option<Listener>>,
    /// Counts the calls of `listen`.
    listened: Cell<u64>,
    held: Cell<ModifiersState>,
    /// Keys whose press was kept from the window. Their repeats are kept from it too, or a held Return
    /// would press a button once recording has ended.
    eaten: RefCell<Vec<PhysicalKey>>,
}

pub struct WinitKeys(Rc<State>);

impl WinitKeys {
    /// Watches `window` from now on: a window has one such watcher. Without winit, as in tests, no key
    /// ever comes.
    pub fn new(window: &slint::Window) -> WinitKeys {
        let state = Rc::new(State::default());
        let watched = state.clone();
        window.on_winit_window_event(move |_, event| watched.see(event));
        WinitKeys(state)
    }
}

impl KeySource for WinitKeys {
    fn listen(&self, heard: Box<dyn Fn(Heard)>) {
        *self.0.heard.borrow_mut() = Some(heard.into());
        self.0.listened.set(self.0.listened.get() + 1);
    }

    fn stop(&self) {
        self.0.heard.borrow_mut().take();
    }
}

impl State {
    fn see(self: &Rc<Self>, event: &WindowEvent) -> EventResult {
        // Cloned, so that the answer may call `stop`.
        let heard = self.heard.borrow().clone();
        match event {
            WindowEvent::ModifiersChanged(held) => self.held.set(held.state()),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let key = event.physical_key;
                // A modifier and a release always go on, so that the window knows what is held.
                if event.state == ElementState::Released || modifier(key) {
                    return EventResult::Propagate;
                }
                let mut eaten = self.eaten.borrow_mut();
                if let Some(heard) = heard {
                    if !event.repeat && !is_synthetic {
                        eaten.push(key);
                        drop(eaten);
                        if let Some(code) = code(key) {
                            let held = modifiers(self.held.get());
                            heard(Heard::Key(KeyPress { code, held }));
                        }
                    }
                    return EventResult::PreventDefault;
                }
                if event.repeat && eaten.contains(&key) {
                    return EventResult::PreventDefault;
                }
                eaten.retain(|other| *other != key);
            }
            WindowEvent::Focused(false) | WindowEvent::CloseRequested => {
                if let Some(heard) = heard {
                    heard(Heard::WindowLeft);
                }
            }
            // Reported after the click has acted: ending now would move what is under the pointer. A
            // click that starts recording again calls `listen`, and then nothing is reported.
            WindowEvent::MouseInput {
                state: ElementState::Released,
                ..
            } if heard.is_some() => {
                let (state, listened) = (self.clone(), self.listened.get());
                slint::Timer::single_shot(Duration::ZERO, move || {
                    let heard = state.heard.borrow().clone();
                    if let Some(heard) = heard
                        && state.listened.get() == listened
                    {
                        heard(Heard::WindowLeft);
                    }
                });
            }
            _ => {}
        }
        EventResult::Propagate
    }
}

fn modifier(key: PhysicalKey) -> bool {
    use KeyCode::*;
    matches!(
        key,
        PhysicalKey::Code(
            SuperLeft
                | SuperRight
                | ShiftLeft
                | ShiftRight
                | AltLeft
                | AltRight
                | ControlLeft
                | ControlRight
                | Fn
                | FnLock
                | CapsLock
        )
    )
}

/// None for a key that the shortcut library does not know. Both libraries use the names of the W3C list.
fn code(key: PhysicalKey) -> Option<Code> {
    let PhysicalKey::Code(code) = key else {
        return None;
    };
    Code::from_str(&format!("{code:?}")).ok()
}

fn modifiers(held: ModifiersState) -> Modifiers {
    let mut modifiers = Modifiers::empty();
    for (is_held, modifier) in [
        (held.super_key(), Modifiers::META),
        (held.shift_key(), Modifiers::SHIFT),
        (held.alt_key(), Modifiers::ALT),
        (held.control_key(), Modifiers::CONTROL),
    ] {
        if is_held {
            modifiers |= modifier;
        }
    }
    modifiers
}
