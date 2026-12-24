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
                let pressed = event.state == ElementState::Pressed;
                return self.key(event.physical_key, pressed, event.repeat, *is_synthetic);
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

    /// `PreventDefault`: the window does not get the key.
    fn key(&self, key: PhysicalKey, pressed: bool, repeat: bool, synthetic: bool) -> EventResult {
        // A modifier and a release always go on, so that the window knows what is held.
        if !pressed || modifier(key) {
            return EventResult::Propagate;
        }
        let heard = self.heard.borrow().clone();
        let mut eaten = self.eaten.borrow_mut();
        if let Some(heard) = heard {
            if !repeat && !synthetic {
                eaten.push(key);
                drop(eaten);
                if let Some(code) = code(key) {
                    let held = modifiers(self.held.get());
                    heard(Heard::Key(KeyPress { code, held }));
                }
            }
            return EventResult::PreventDefault;
        }
        if repeat && eaten.contains(&key) {
            return EventResult::PreventDefault;
        }
        eaten.retain(|other| *other != key);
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

#[cfg(test)]
mod tests {
    use slint::winit_030::winit::event::{DeviceId, Modifiers as Held, MouseButton};

    use super::*;

    type Log = Rc<RefCell<Vec<Heard>>>;

    fn listen(keys: &WinitKeys) -> Log {
        let log = Log::default();
        let note = log.clone();
        keys.listen(Box::new(move |heard| note.borrow_mut().push(heard)));
        log
    }

    fn press(state: &State, code: KeyCode) -> EventResult {
        state.key(PhysicalKey::Code(code), true, false, false)
    }

    #[test]
    fn while_listening_no_key_that_closes_quits_or_presses_reaches_the_window() {
        let keys = WinitKeys(Rc::default());
        let log = listen(&keys);
        let cases = [
            (ModifiersState::SUPER, KeyCode::KeyW, Code::KeyW),
            (ModifiersState::SUPER, KeyCode::KeyQ, Code::KeyQ),
            (ModifiersState::empty(), KeyCode::Tab, Code::Tab),
            (ModifiersState::empty(), KeyCode::Enter, Code::Enter),
            (ModifiersState::empty(), KeyCode::Escape, Code::Escape),
        ];
        for (held, from, code) in cases {
            keys.0.see(&WindowEvent::ModifiersChanged(Held::from(held)));
            assert_eq!(
                press(&keys.0, from),
                EventResult::PreventDefault,
                "{from:?}"
            );
            let held = modifiers(held);
            let wanted = Heard::Key(KeyPress { code, held });
            assert_eq!(log.borrow_mut().pop(), Some(wanted), "{from:?}");
        }
    }

    #[test]
    fn a_modifier_and_a_release_go_on_and_a_repeat_is_not_reported() {
        let keys = WinitKeys(Rc::default());
        let log = listen(&keys);
        assert_eq!(press(&keys.0, KeyCode::SuperLeft), EventResult::Propagate);
        let enter = PhysicalKey::Code(KeyCode::Enter);
        assert_eq!(
            keys.0.key(enter, false, false, false),
            EventResult::Propagate
        );
        assert_eq!(
            keys.0.key(enter, true, true, false),
            EventResult::PreventDefault
        );
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_held_key_stays_from_the_window_after_the_recording_until_it_is_let_go() {
        let keys = WinitKeys(Rc::default());
        listen(&keys);
        press(&keys.0, KeyCode::Enter);
        keys.stop();
        let enter = PhysicalKey::Code(KeyCode::Enter);
        assert_eq!(
            keys.0.key(enter, true, true, false),
            EventResult::PreventDefault
        );
        keys.0.key(enter, false, false, false);
        assert_eq!(press(&keys.0, KeyCode::Enter), EventResult::Propagate);
    }

    #[test]
    fn a_lost_keyboard_a_closed_window_and_a_click_end_the_recording() {
        i_slint_backend_testing::init_no_event_loop();
        let turn = || i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        let keys = WinitKeys(Rc::default());
        let log = listen(&keys);
        keys.0.see(&WindowEvent::Focused(false));
        keys.0.see(&WindowEvent::CloseRequested);
        assert_eq!(log.take(), [Heard::WindowLeft, Heard::WindowLeft]);

        let release = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Released,
            button: MouseButton::Left,
        };
        keys.0.see(&release);
        assert!(log.borrow().is_empty(), "before the click has acted");
        turn();
        assert_eq!(log.take(), [Heard::WindowLeft]);

        // The click started a recording again.
        keys.0.see(&release);
        let again = listen(&keys);
        turn();
        assert!(log.borrow().is_empty() && again.borrow().is_empty());
    }
}
