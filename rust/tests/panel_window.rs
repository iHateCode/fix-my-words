//! The panel in a pretend window that draws into memory and notes when a drag starts: what the keys do while
//! a text box has the keyboard, where a drag starts, and that nothing is drawn while nothing changes.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use fix_my_words_poc::changes::PanelText;
use fix_my_words_poc::core::diff;
use fix_my_words_poc::ui::{PanelKind, PanelWindow};
use slint::platform::software_renderer::{RepaintBufferType, SoftwareRenderer};
use slint::platform::{Key, Platform, PointerEventButton, Renderer, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, PhysicalSize, PlatformError, Rgb8Pixel};
use slint::{SharedString, Window};

thread_local! {
    static NOW: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static MADE: RefCell<Option<Rc<Pretend>>> = const { RefCell::new(None) };
}

struct Pretend {
    window: Window,
    renderer: SoftwareRenderer,
    redraw: Cell<bool>,
}
impl WindowAdapter for Pretend {
    fn window(&self) -> &Window {
        &self.window
    }
    fn size(&self) -> PhysicalSize {
        PhysicalSize::new(840, 500)
    }
    fn renderer(&self) -> &dyn Renderer {
        &self.renderer
    }
    fn request_redraw(&self) {
        self.redraw.set(true);
    }
}

struct Memory;
impl Platform for Memory {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let made = Rc::new_cyclic(|this: &Weak<Pretend>| Pretend {
            window: Window::new(this.clone()),
            renderer: SoftwareRenderer::new_with_repaint_buffer_type(RepaintBufferType::NewBuffer),
            redraw: Cell::new(false),
        });
        MADE.with(|slot| *slot.borrow_mut() = Some(made.clone()));
        Ok(made)
    }
    fn duration_since_start(&self) -> Duration {
        NOW.get()
    }
}

const OLD: &str = "I has a few questions about teh plan.";
const NEW: &str = "I have a few questions about the plan.";

struct Rig {
    panel: PanelWindow,
    text: Rc<PanelText>,
    window: Rc<Pretend>,
    parts: Rc<RefCell<Vec<String>>>,
    seen: Rc<RefCell<Vec<&'static str>>>,
    drags: Rc<Cell<usize>>,
}

impl Rig {
    fn new() -> Rig {
        // Fails when this thread already has it.
        let _ = slint::platform::set_platform(Box::new(Memory));
        let panel = PanelWindow::new().unwrap();
        let window = MADE.with(|slot| slot.borrow().clone().unwrap());
        let parts: Rc<RefCell<Vec<String>>> = Rc::default();
        let note = parts.clone();
        let text = PanelText::new(&panel, move |part| note.borrow_mut().push(part.into()));
        let seen: Rc<RefCell<Vec<&'static str>>> = Rc::default();
        let note = |what: &'static str| {
            let seen = seen.clone();
            move || seen.borrow_mut().push(what)
        };
        let drags: Rc<Cell<usize>> = Rc::default();
        let count = drags.clone();
        panel.on_drag(move || count.set(count.get() + 1));
        panel.on_copy(note("copy"));
        panel.on_replace(note("replace"));
        panel.on_dismiss(note("dismiss"));
        panel.show().unwrap();
        window.window.dispatch_event(WindowEvent::Resized {
            size: slint::LogicalSize::new(840., 500.),
        });
        window
            .window
            .dispatch_event(WindowEvent::WindowActiveChanged(true));
        panel.invoke_take_keys();
        let rig = Rig {
            panel,
            text,
            window,
            parts,
            seen,
            drags,
        };
        rig.turn(1);
        rig
    }

    fn working(&self) {
        self.panel.set_kind(PanelKind::Working);
        self.panel.set_wanted_width(440.);
        self.text.show(None, Some("I have a few"));
        self.turn(1);
    }

    fn review(&self) {
        self.panel.set_kind(PanelKind::Review);
        self.panel.set_wanted_width(840.);
        self.text.show(Some(&diff::spans(OLD, NEW)), Some(NEW));
        self.turn(1);
    }

    /// Lets this much time pass in steps of 10 ms, and says how often the panel was drawn.
    fn turn(&self, steps: usize) -> usize {
        let mut drawn = 0;
        for _ in 0..steps {
            NOW.set(NOW.get() + Duration::from_millis(10));
            slint::platform::update_timers_and_animations();
            if self.window.redraw.take() {
                let mut pixels = vec![Rgb8Pixel::default(); 840 * 500];
                self.window.renderer.render(&mut pixels, 840);
                drawn += 1;
            }
        }
        drawn
    }

    fn key(&self, text: impl Into<SharedString>) {
        let text = text.into();
        let window = &self.window.window;
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn command_c(&self) {
        let window = &self.window.window;
        window.dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        self.key('c');
        window.dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
    }

    fn drag(&self, from: (f32, f32), to: (f32, f32)) {
        let window = &self.window.window;
        let at = |(x, y)| LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        window.dispatch_event(WindowEvent::PointerMoved { position: at(from) });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: at(from),
            button,
        });
        for step in 1..=10 {
            let part = step as f32 / 10.;
            window.dispatch_event(WindowEvent::PointerMoved {
                position: at((
                    from.0 + (to.0 - from.0) * part,
                    from.1 + (to.1 - from.1) * part,
                )),
            });
            self.turn(1);
        }
        window.dispatch_event(WindowEvent::PointerReleased {
            position: at(to),
            button,
        });
        self.turn(1);
    }

    /// Presses the mouse, holds it still for a second, and only then selects.
    fn slow_drag(&self, from: (f32, f32), to: (f32, f32)) {
        let window = &self.window.window;
        let at = |(x, y)| LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        window.dispatch_event(WindowEvent::PointerMoved { position: at(from) });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: at(from),
            button,
        });
        self.turn(100);
        window.dispatch_event(WindowEvent::PointerMoved { position: at(to) });
        self.turn(100);
        window.dispatch_event(WindowEvent::PointerReleased {
            position: at(to),
            button,
        });
        self.turn(1);
    }

    fn take_seen(&self) -> Vec<&'static str> {
        self.seen.take()
    }
}

/// Where the first line of "Changes" stands.
const LINE: f32 = 14. + 17. + 27. + 7.;

#[test]
fn a_mouse_selects_in_a_box_and_drags_the_panel_by_its_header_and_edges() {
    let rig = Rig::new();
    rig.review();
    rig.drag((16., LINE), (120., LINE));
    assert_eq!(rig.drags.get(), 0, "a text box moved the panel");
    rig.command_c();
    let parts = rig.parts.take();
    assert_eq!(parts.len(), 1);
    assert!(parts[0].contains("hashave"), "{parts:?}");
    assert!(rig.take_seen().is_empty());

    for (count, from) in [(1, (200., 20.)), (2, (5., 60.)), (3, (300., LINE + 40.))] {
        rig.drag(from, (from.0 + 40., from.1 + 5.));
        assert_eq!(rig.drags.get(), count, "from {from:?}");
    }
    // The close button does not move the panel.
    rig.drag((818., 22.), (818., 22.));
    assert_eq!(rig.drags.get(), 3);
    assert_eq!(rig.take_seen(), ["dismiss"]);
}

#[test]
fn command_c_copies_the_last_selection_also_after_a_slow_press() {
    let rig = Rig::new();
    rig.review();
    rig.slow_drag((16., LINE), (120., LINE));
    rig.command_c();
    let parts = rig.parts.take();
    assert_eq!(parts.len(), 1);
    assert!(parts[0].contains("hashave"), "{parts:?}");
    // In "New version", quickly.
    rig.drag((430., LINE), (530., LINE));
    rig.command_c();
    let parts = rig.parts.take();
    assert_eq!(parts.len(), 1);
    assert!(NEW.contains(&parts[0]), "{parts:?}");
}

#[test]
fn a_click_beside_the_text_ends_the_selection() {
    let rig = Rig::new();
    rig.review();
    // The header, the margin, a label, and the space under the text.
    for beside in [(200., 20.), (5., 60.), (30., 48.), (300., LINE + 40.)] {
        for select in [
            PanelWindow::invoke_select_changes as fn(&PanelWindow, i32, i32),
            PanelWindow::invoke_select_body,
        ] {
            select(&rig.panel, 0, 5);
            rig.turn(1);
            rig.drag(beside, beside);
            rig.command_c();
            assert_eq!(rig.take_seen(), ["copy"], "{beside:?}");
            assert!(rig.parts.take().is_empty());
        }
    }
}

#[test]
fn the_lists_header_drags_too() {
    let rig = Rig::new();
    rig.panel.set_kind(PanelKind::List);
    rig.panel.set_wanted_width(280.);
    rig.turn(1);
    rig.drag((100., 18.), (140., 25.));
    assert_eq!(rig.drags.get(), 1);
}

#[test]
fn return_esc_and_command_c_work_while_a_box_has_the_keyboard() {
    let rig = Rig::new();
    rig.review();
    for select in [
        PanelWindow::invoke_select_changes as fn(&PanelWindow, i32, i32),
        PanelWindow::invoke_select_body,
    ] {
        select(&rig.panel, 0, 5);
        rig.turn(100);
        rig.command_c();
        assert_eq!(rig.parts.take().len(), 1);
        rig.key(Key::Return);
        rig.key(Key::Escape);
        assert_eq!(rig.take_seen(), ["replace", "dismiss"]);
    }
}

/// The box with the keyboard goes away under the person's hands.
#[test]
fn the_keys_still_work_after_the_box_that_had_them_has_gone() {
    let rig = Rig::new();
    rig.working();
    rig.panel.invoke_select_body(0, 3);
    rig.review();
    rig.key(Key::Return);
    rig.command_c();
    assert_eq!(rig.take_seen(), ["replace", "copy"]);
    rig.panel.invoke_select_changes(0, 3);
    rig.panel.set_kind(PanelKind::Message);
    rig.text.show(None, None);
    rig.turn(1);
    rig.key(Key::Escape);
    assert_eq!(rig.take_seen(), ["dismiss"]);
    assert!(rig.parts.take().is_empty());
}

#[test]
fn a_selection_stays_while_text_arrives() {
    let rig = Rig::new();
    rig.working();
    rig.panel.invoke_select_body(2, 6);
    rig.text.show(None, Some("I have a few questions"));
    rig.turn(100);
    rig.command_c();
    assert_eq!(rig.parts.take(), ["have"]);
    assert!(rig.take_seen().is_empty());
}

#[test]
fn an_idle_panel_is_not_drawn_again() {
    let rig = Rig::new();
    rig.review();
    rig.turn(100);
    assert_eq!(rig.turn(500), 0, "after opening");
    // A click into the text, with nothing selected.
    rig.drag((60., LINE), (60., LINE));
    rig.turn(100);
    assert_eq!(rig.turn(500), 0, "after a click");
    rig.command_c();
    assert_eq!(rig.take_seen(), ["copy"]);

    // The Tab key keeps a cursor in the box, but only until the panel opens again.
    rig.key(Key::Tab);
    rig.panel.invoke_take_keys();
    rig.drag((60., LINE), (60., LINE));
    rig.turn(100);
    assert_eq!(rig.turn(500), 0, "after a click in the next panel");
    // The tooltip of the close button comes once, and goes.
    let window = &rig.window.window;
    let position = LogicalPosition::new(818., 22.);
    window.dispatch_event(WindowEvent::PointerMoved { position });
    assert!(rig.turn(100) > 0);
    assert_eq!(rig.turn(500), 0, "with the tooltip");
    window.dispatch_event(WindowEvent::PointerExited);
    assert!(rig.turn(10) > 0);
    assert_eq!(rig.turn(500), 0, "after the tooltip");

    // Working is not idle, but it may draw only as often as the busy sign turns.
    rig.working();
    let drawn = rig.turn(100);
    assert!((8..=12).contains(&drawn), "{drawn} drawings in a second");
    rig.panel.set_kind(PanelKind::Message);
    rig.text.show(None, None);
    rig.turn(10);
    assert_eq!(rig.turn(500), 0, "after the work");
}

/// With the Tab key the keyboard passes the boxes and reaches the buttons.
#[test]
fn a_person_with_only_a_keyboard_can_stay_in_a_box() {
    let rig = Rig::new();
    rig.review();
    rig.key(Key::Tab);
    rig.turn(200);
    let shift = |down: bool| {
        let text = Key::Shift.into();
        rig.window.window.dispatch_event(if down {
            WindowEvent::KeyPressed { text }
        } else {
            WindowEvent::KeyReleased { text }
        });
    };
    shift(true);
    rig.key(Key::RightArrow);
    shift(false);
    rig.command_c();
    assert_eq!(rig.parts.take(), ["I"]);
}
