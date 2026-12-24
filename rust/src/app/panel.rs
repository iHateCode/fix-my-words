//! The panel: what it shows, where it sits, and whether it has the keyboard.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use slint::ComponentHandle;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use tokio::sync::mpsc::UnboundedSender;

use super::{App, app};
use crate::changes::PanelText;
use crate::controller::Command;
use crate::history::copy_kept;
#[cfg(not(test))]
use crate::platform as screen;
use crate::platform::Desktop;
use crate::types::*;
use crate::ui::{PanelKind, PanelWindow};
use crate::{log, view};

#[cfg(test)]
use tests::screen;

/// The widest the panel gets, in logical pixels.
const WIDEST: f32 = 840.;

/// The text boxes of the panel. A copied part is an ordinary copy, and is dropped while a read or a paste
/// holds the clipboard. The worker hears of it.
pub(super) fn text(
    panel: &PanelWindow,
    desktop: Box<dyn Desktop>,
    in_use: Arc<AtomicBool>,
    commands: UnboundedSender<Command>,
) -> Rc<PanelText> {
    PanelText::new(panel, move |part| {
        if copy_kept(&*desktop, &in_use, part) {
            // Fails only after a crash, which is said by itself.
            let _ = commands.send(Command::PartCopied);
        } else {
            log::event("part_not_copied", &[]);
        }
    })
}

/// Lets the person drag the panel. `start` tells the system that the mouse button went down for it; the
/// system then moves the window by itself.
pub(super) fn drag(panel: &PanelWindow, start: impl Fn(&slint::Window) + 'static) {
    let weak = panel.as_weak();
    panel.on_drag(move || {
        let Some(panel) = weak.upgrade() else {
            return;
        };
        start(panel.window());
        // macOS may keep the release of the button to itself. The next click would then be taken for a part
        // of this press. A second release does nothing.
        let weak = weak.clone();
        slint::Timer::single_shot(Duration::ZERO, move || {
            if let Some(panel) = weak.upgrade() {
                panel
                    .window()
                    .dispatch_event(slint::platform::WindowEvent::PointerReleased {
                        position: slint::LogicalPosition::default(),
                        button: slint::platform::PointerEventButton::Left,
                    });
            }
        });
    });
}

impl App {
    pub(super) fn had_keyboard(&self) -> bool {
        self.keyboard.kept(self.has_keyboard())
    }

    /// At this moment, whatever happened before.
    pub(super) fn has_keyboard(&self) -> bool {
        screen::has_keyboard(self.panel.window())
    }

    pub(super) fn show(&self, update: PanelUpdate, anchor: Rect, take_keyboard: bool) {
        if self.stopped.get() {
            // Sent before the crash. Nobody is left to close it.
            return;
        }
        let has_keyboard = if self.spot.borrow().at().is_some() {
            self.has_keyboard()
        } else {
            take_keyboard
        };
        self.fill(&update, has_keyboard);
        self.anchor.set(anchor);
        self.position(take_keyboard);
        // The height of the new content is known only after a turn of the event loop.
        self.fit_after(Duration::from_millis(30));
    }

    /// Fits an open panel to its content.
    pub(super) fn fit(&self) {
        if self.spot.borrow().at().is_some() {
            self.position(false);
            // Only if the sharpness of the screen changed, or the window was not ready before.
            self.panel.invoke_measure_changes();
        }
    }

    /// Fits an open panel a little later.
    fn fit_after(&self, wait: Duration) {
        self.settle_timer
            .start(slint::TimerMode::SingleShot, wait, || {
                if let Some(app) = app() {
                    app.fit();
                }
            });
    }

    /// Takes over the place that the person dragged the panel to.
    fn note_place(&self) {
        let window = self.panel.window();
        // The units of `Rect`: points on a Mac, physical pixels on Windows.
        let scale = if cfg!(target_os = "macos") {
            // Of the screen it is on now. Slint may not have heard of it yet.
            let now = window.with_winit_window(|window| window.scale_factor());
            now.unwrap_or(window.scale_factor().into())
        } else {
            1.
        };
        let unit = |pixels: i32| (f64::from(pixels) / scale).round() as i32;
        let at = window.position();
        self.spot.borrow_mut().seen((unit(at.x), unit(at.y)));
    }

    /// Sizes and places the panel for what it holds now. `take_keyboard` counts only when it opens.
    fn position(&self, take_keyboard: bool) {
        let window = self.panel.window();
        let anchor = self.anchor.get();
        let before = self.spot.borrow().at();
        // Moving or resizing the panel under a held mouse would pull it away from the person who drags it.
        if before.is_some() && screen::mouse_is_down() && screen::has_keyboard(window) {
            return self.fit_after(Duration::from_millis(100));
        }
        // Points on a Mac, physical pixels on Windows.
        let scale = if cfg!(target_os = "windows") {
            window.scale_factor()
        } else {
            1.
        };
        let width = self.panel.get_wanted_width();
        let largest_height = self.panel.get_largest_height();
        let height = self.panel.get_wanted_height().min(largest_height);
        let pixels = |length: f32| (length * scale).ceil() as i32;
        // The list is as narrow as it gets, but the review that follows it must have room on the same side.
        let widest = match self.panel.get_kind() {
            PanelKind::List => width,
            _ => WIDEST,
        };
        let rect = self.spot.borrow().next(
            anchor,
            (pixels(width), pixels(height)),
            (pixels(widest), pixels(largest_height)),
            screen::visible_area,
        );
        let take = match before {
            Some(before) if before == rect => return,
            // An open panel keeps what it has: an update must not take the keyboard back.
            Some(_) => screen::has_keyboard(window),
            None => {
                self.keyboard.opened(take_keyboard);
                take_keyboard
            }
        };
        if screen::show_panel(window, rect, take).is_err() {
            // A panel that did not open has not had the keyboard.
            if before.is_none() {
                self.keyboard.closed();
            }
            return log::event("panel_show_failed", &[]);
        }
        self.spot.borrow_mut().asked(rect);
        self.watch_window();
        if before.is_none() {
            // Only now: later it would take the keyboard, and the selection, from a text box.
            self.panel.invoke_take_keys();
        }
        // The shadow follows the shape only once the new size is drawn.
        slint::Timer::single_shot(Duration::from_millis(50), || {
            if let Some(app) = app() {
                screen::refresh_shadow(app.panel.window());
            }
        });
    }

    /// Gives the open panel the keyboard. It has lost it once, so `had_keyboard` stays false.
    pub(super) fn focus_panel(&self) {
        let Some(at) = self.spot.borrow().at() else {
            return;
        };
        if screen::show_panel(self.panel.window(), at, true).is_err() {
            return log::event("panel_show_failed", &[]);
        }
        self.panel.invoke_take_keys();
    }

    /// The window exists only once shown, so the watch starts then. Setting it again replaces it.
    fn watch_window(&self) {
        self.panel.window().on_winit_window_event(|_, event| {
            if let Some(app) = app() {
                app.window_event(event);
            }
            EventResult::Propagate
        });
    }

    fn window_event(&self, event: &winit::event::WindowEvent) {
        let later = |act: fn(&App)| {
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = app() {
                    act(&app);
                }
            });
        };
        match event {
            winit::event::WindowEvent::Focused(false) => self.keyboard.lost(),
            // In a later turn of the loop: this may come from the middle of our own `show_panel`.
            winit::event::WindowEvent::Moved(_) => later(App::note_place),
            winit::event::WindowEvent::ScaleFactorChanged { .. } => later(App::fit),
            _ => {}
        }
    }

    fn fill(&self, update: &PanelUpdate, has_keyboard: bool) {
        let panel = &self.panel;
        let mut kind = PanelKind::Message;
        let mut message = String::new();
        let mut body = None;
        let mut changes = None;
        let mut used_backup = false;
        let mut too_long = false;
        let mut has_copy = false;
        let mut action = None;
        let mut closes_after = None;
        let two_seconds = Some(Duration::from_secs(2));
        match &update.state {
            PanelState::List { .. } => kind = PanelKind::List,
            PanelState::Working { partial } => {
                kind = PanelKind::Working;
                body = Some(partial.as_str()).filter(|partial| !partial.is_empty());
            }
            PanelState::Review {
                result,
                diff,
                used_backup: backup,
            } => {
                kind = PanelKind::Review;
                body = Some(result.as_str());
                changes = Some(diff).filter(|diff| !diff.is_empty());
                too_long = diff.is_empty();
                used_backup = *backup;
            }
            PanelState::NoChanges => {
                message = "No changes needed.".into();
                closes_after = Some(Duration::from_millis(1500));
            }
            PanelState::Failed(failure) => {
                message = failure.message.clone();
                action = failure.button;
                if action.is_none() {
                    closes_after = two_seconds;
                }
            }
            PanelState::NotPasted { result, why } => {
                message = match why {
                    NotPasted::TargetChanged => {
                        "Nothing was pasted, because your text box changed or couldn't be confirmed."
                    }
                    NotPasted::LostKeyboard => {
                        "Nothing was pasted, because you left this panel."
                    }
                    NotPasted::SelectionChanged => {
                        "Nothing was pasted, because the selected text changed or couldn't be read."
                    }
                    NotPasted::KeysHeld => "Nothing was pasted, because a key was held down.",
                    NotPasted::KeysRefused => {
                        "Nothing was pasted, because the system didn't take the key presses."
                    }
                    NotPasted::ClipboardUnsafe => {
                        "Nothing was pasted, because your clipboard couldn't be saved."
                    }
                }
                .into();
                body = Some(result.as_str());
                has_copy = true;
            }
            PanelState::MayHavePasted => {
                message = "The text may have been pasted. Check it.".into();
                closes_after = two_seconds;
            }
            PanelState::ClipboardUnsafe => {
                message =
                    "Your clipboard couldn't be saved, so nothing was copied. Copy something small, then try again."
                        .into();
                closes_after = two_seconds;
            }
            PanelState::Closed => closes_after = two_seconds,
        }

        let buttons = (kind, has_copy, action.is_some());
        let had = (
            panel.get_kind(),
            panel.get_has_copy(),
            !panel.get_action().is_empty(),
        );
        panel.set_kind(kind);
        panel.set_message(message.into());
        panel.set_wanted_width(match kind {
            PanelKind::List => 280.,
            _ if changes.is_some() => WIDEST,
            _ => 440.,
        });
        let go_to = view::go_to_line(
            &update.state,
            has_keyboard,
            self.shown_main_shortcut().as_deref(),
        );
        panel.set_go_to(go_to.unwrap_or_default().into());
        panel.set_used_backup(used_backup);
        panel.set_too_long(too_long);
        panel.set_clipboard_lost(update.clipboard_lost);
        panel.set_has_copy(has_copy);
        panel.set_action(action.map(title).unwrap_or_default().into());
        *self.action.borrow_mut() = action;
        self.text.show(changes.map(Vec::as_slice), body);
        if let PanelState::List { commands } = &update.state {
            self.list.open(commands.clone());
        } else {
            // The list sets its own.
            panel.set_heading(update.title.as_str().into());
            // A button or search box that has gone must not keep the keys: Return and Esc would reach nobody.
            if buttons != had && !panel.get_reading() {
                panel.invoke_take_keys();
            }
        }

        match closes_after {
            Some(after) => self
                .close_timer
                .start(slint::TimerMode::SingleShot, after, || {
                    if let Some(app) = app() {
                        let had_keyboard = app.had_keyboard();
                        app.hide();
                        app.send(Command::MessageClosed { had_keyboard });
                    }
                }),
            // The only refusal that can follow a Copy without an answer.
            None if matches!(
                update.state,
                PanelState::NotPasted {
                    why: NotPasted::SelectionChanged,
                    ..
                }
            ) =>
            {
                self.close_timer
                    .start(slint::TimerMode::SingleShot, Duration::from_secs(2), || {
                        if let Some(app) = app() {
                            let had_keyboard = app.had_keyboard();
                            app.send_exclusive(Command::LookForLateCopy { had_keyboard });
                        }
                    })
            }
            None => self.close_timer.stop(),
        }
    }

    pub(super) fn hide(&self) {
        self.close_timer.stop();
        self.keyboard.closed();
        let was_open = self.spot.borrow().at().is_some();
        self.spot.borrow_mut().closed();
        if was_open && screen::hide_panel(self.panel.window()).is_err() {
            log::event("panel_hide_failed", &[]);
        }
        // A hidden panel must not go on turning its busy sign, or keep a long text.
        self.panel.set_kind(PanelKind::Message);
        self.text.show(None, None);
        self.panel.invoke_forget_text();
    }
}

fn title(button: Button) -> &'static str {
    match button {
        Button::OpenSettings => "Open Settings",
        Button::OpenOpenRouter => "Open OpenRouter",
        Button::OpenSystemSettings => "Open System Settings",
        Button::Retry => "Retry",
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Weak;
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    use i_slint_core::InternalToken;
    use i_slint_core::window::{InputMethodRequest, WindowAdapterInternal};
    use slint::LogicalSize;
    use slint::platform::software_renderer::SoftwareRenderer;
    use slint::platform::{
        Key, Platform, PointerEventButton, Renderer, WindowAdapter, WindowEvent,
    };
    use slint::{
        LogicalPosition, PhysicalPosition, PhysicalSize, PlatformError, SharedString, Window,
    };
    use slint::{WindowPosition, WindowSize};

    use tokio::sync::mpsc::UnboundedReceiver;

    use super::*;
    use crate::app::history::tests::{Clipboard, app as made_app};
    use crate::app::{APP, STOPPED, connect, notice, watch};
    use crate::core::preferences::Preferences;
    use crate::core::shortcut;
    use crate::store::Kept;

    thread_local! {
        static NOW: Cell<Duration> = const { Cell::new(Duration::ZERO) };
        static MADE: RefCell<Vec<Rc<Pretend>>> = const { RefCell::new(vec![]) };
    }

    /// The system, as far as the panel asks it: who has the keyboard, and whether the mouse button is held.
    pub(super) mod screen {
        use super::*;

        thread_local! {
            pub static KEYBOARD: Cell<bool> = const { Cell::new(false) };
            pub static MOUSE: Cell<bool> = const { Cell::new(false) };
        }

        pub fn has_keyboard(_: &Window) -> bool {
            KEYBOARD.get()
        }
        pub fn mouse_is_down() -> bool {
            MOUSE.get()
        }
        /// So the anchor is also the screen.
        pub fn visible_area(anchor: Rect) -> Rect {
            anchor
        }
        pub fn show_panel(window: &Window, at: Rect, take: bool) -> Result<(), PlatformError> {
            window.set_size(LogicalSize::new(at.width as f32, at.height as f32));
            window.set_position(LogicalPosition::new(at.x as f32, at.y as f32));
            if take {
                KEYBOARD.set(true);
            }
            window.show()
        }
        pub fn hide_panel(window: &Window) -> Result<(), PlatformError> {
            KEYBOARD.set(false);
            window.hide()
        }
        pub fn refresh_shadow(_: &Window) {}
    }

    /// A window that reports each move at once, and that moves when its size changes, as a Mac's does.
    struct Pretend {
        window: Window,
        renderer: SoftwareRenderer,
        at: Cell<PhysicalPosition>,
        size: Cell<PhysicalSize>,
        kept: RefCell<SharedString>,
    }
    impl Pretend {
        fn go(&self, at: PhysicalPosition) {
            if self.at.replace(at) != at
                && let Some(app) = app()
                && std::ptr::eq(app.panel.window(), &self.window)
            {
                let at = winit::dpi::PhysicalPosition::new(at.x, at.y);
                app.window_event(&winit::event::WindowEvent::Moved(at));
            }
        }
    }
    impl WindowAdapter for Pretend {
        fn window(&self) -> &Window {
            &self.window
        }
        fn size(&self) -> PhysicalSize {
            self.size.get()
        }
        fn set_size(&self, size: WindowSize) {
            let before = self.size.replace(size.to_physical(1.));
            let grown = self.size.get().height as i32 - before.height as i32;
            self.window.dispatch_event(WindowEvent::Resized {
                size: size.to_logical(1.),
            });
            let at = self.at.get();
            self.go(PhysicalPosition::new(at.x, at.y - grown));
        }
        fn position(&self) -> Option<PhysicalPosition> {
            Some(self.at.get())
        }
        fn set_position(&self, position: WindowPosition) {
            self.go(position.to_physical(1.));
        }
        fn renderer(&self) -> &dyn Renderer {
            &self.renderer
        }
        fn internal(&self, _: InternalToken) -> Option<&dyn WindowAdapterInternal> {
            Some(self)
        }
    }
    impl WindowAdapterInternal for Pretend {
        /// Slint keeps the text it gives here.
        fn input_method_request(&self, request: InputMethodRequest) {
            if let InputMethodRequest::Enable(given) | InputMethodRequest::Update(given) = request {
                *self.kept.borrow_mut() = given.text;
            }
        }
    }

    struct NoScreen;
    impl Platform for NoScreen {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            let made = Rc::new_cyclic(|this: &Weak<Pretend>| Pretend {
                window: Window::new(this.clone()),
                renderer: SoftwareRenderer::new(),
                at: Cell::default(),
                size: Cell::new(PhysicalSize::new(440, 100)),
                kept: RefCell::default(),
            });
            MADE.with(|all| all.borrow_mut().push(made.clone()));
            Ok(made)
        }
        fn duration_since_start(&self) -> Duration {
            NOW.get()
        }
    }

    thread_local!(static DRAGS: Cell<usize> = const { Cell::new(0) });

    struct Rig {
        app: Rc<App>,
        window: Rc<Pretend>,
        copied: Clipboard,
        preferences: Arc<Kept<Preferences>>,
        /// What the worker would get. None: it has crashed.
        sent: RefCell<Option<UnboundedReceiver<Command>>>,
    }
    impl Drop for Rig {
        fn drop(&mut self) {
            APP.with(|slot| slot.borrow_mut().take());
            notice::drop_open();
            MADE.with(|all| all.borrow_mut().clear());
        }
    }

    const ANCHOR: Rect = Rect {
        x: 300,
        y: 200,
        width: 1200,
        height: 900,
    };
    const PUT: PhysicalPosition = PhysicalPosition { x: 700, y: 450 };

    impl Rig {
        fn new() -> Rig {
            slint::platform::set_platform(Box::new(NoScreen)).unwrap();
            let copied: Clipboard = Arc::new(Mutex::default());
            let (app, preferences, sent) = made_app(copied.clone());
            APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
            drag(&app.panel, |_| DRAGS.set(DRAGS.get() + 1));
            let window = MADE.with(|all| {
                let all = all.borrow();
                let panel = |made: &&Rc<Pretend>| std::ptr::eq(app.panel.window(), &made.window);
                all.iter().find(panel).unwrap().clone()
            });
            Rig {
                app,
                window,
                copied,
                preferences,
                sent: RefCell::new(Some(sent)),
            }
        }

        fn show(&self, state: PanelState, take_keyboard: bool) {
            let update = PanelUpdate {
                state,
                clipboard_lost: false,
                title: "Proofread".into(),
            };
            self.app.show(update, ANCHOR, take_keyboard);
            self.turn();
        }

        fn working(&self, words: usize) {
            let partial = "word ".repeat(words);
            self.show(PanelState::Working { partial }, true);
        }

        fn refused(&self, take_keyboard: bool) {
            let state = PanelState::NotPasted {
                result: "the cat".into(),
                why: NotPasted::TargetChanged,
            };
            self.show(state, take_keyboard);
        }

        /// A tenth of a second of the event loop.
        fn turn(&self) {
            for _ in 0..10 {
                NOW.set(NOW.get() + Duration::from_millis(10));
                slint::platform::update_timers_and_animations();
            }
        }

        fn drag(&self) {
            self.window.go(PUT);
            self.turn();
            assert!(self.by_hand());
        }

        fn by_hand(&self) -> bool {
            self.app.spot.borrow().by_hand()
        }

        fn key(&self, text: impl Into<SharedString>) {
            let text = text.into();
            let window = &self.window.window;
            window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            window.dispatch_event(WindowEvent::KeyReleased { text });
        }

        /// What the panel's keys ask for from now on.
        fn asked(&self) -> Rc<RefCell<Vec<&'static str>>> {
            let asked: Rc<RefCell<Vec<&'static str>>> = Rc::default();
            let note = |what: &'static str| {
                let asked = asked.clone();
                move || asked.borrow_mut().push(what)
            };
            self.app.panel.on_replace(note("replace"));
            self.app.panel.on_dismiss(note("dismiss"));
            self.app.panel.on_act(note("act"));
            asked
        }

        /// A review that is too long to highlight, so its box is the one that was there before.
        fn long_review(&self) {
            let state = PanelState::Review {
                result: "the cat".into(),
                diff: vec![],
                used_backup: false,
            };
            self.show(state, true);
        }

        fn command_c(&self) {
            let window = &self.window.window;
            window.dispatch_event(WindowEvent::WindowActiveChanged(true));
            let control: SharedString = Key::Control.into();
            for text in [control, "c".into()] {
                window.dispatch_event(WindowEvent::KeyPressed { text });
            }
        }

        fn press(&self) {
            self.app.send_exclusive(Command::Shortcut {
                had_keyboard: false,
                has_keyboard: false,
                command: None,
            });
        }
    }

    #[test]
    fn a_report_from_the_middle_of_our_own_move_is_no_drag() {
        let rig = Rig::new();
        for words in [1, 60, 200, 30] {
            let before = rig.window.size.get();
            rig.working(words);
            assert_ne!(rig.window.size.get(), before, "{words} words");
            assert!(!rig.by_hand(), "{words} words");
        }
        rig.drag();
        let at = rig.app.spot.borrow().at().unwrap();
        assert_eq!((at.x, at.y), (PUT.x, PUT.y));
    }

    #[test]
    fn a_dragged_panel_stays_while_text_arrives_and_when_it_is_brought_forward() {
        let rig = Rig::new();
        rig.working(1);
        rig.drag();
        rig.working(60);
        assert_eq!(rig.window.at.get(), PUT);
        rig.app.focus_panel();
        rig.turn();
        assert_eq!(rig.window.at.get(), PUT);
        // A paste hides it, and the refusal opens it again.
        rig.app.hide();
        rig.refused(false);
        assert_eq!(rig.window.at.get(), PUT);
    }

    #[test]
    fn a_press_places_the_next_panel_afresh_unless_the_press_is_dropped() {
        let rig = Rig::new();
        rig.working(1);
        let first = rig.window.at.get();
        rig.drag();
        rig.app.in_use.store(true, Ordering::SeqCst);
        rig.press();
        rig.app.hide();
        assert!(rig.by_hand(), "a dropped press");
        rig.app.in_use.store(false, Ordering::SeqCst);
        rig.press();
        rig.working(1);
        assert_eq!(rig.window.at.get(), first);
        assert!(!rig.by_hand());
    }

    #[test]
    fn a_selection_stays_while_the_panel_grows() {
        let rig = Rig::new();
        rig.working(3);
        rig.app.panel.invoke_select_body(0, 9);
        let before = rig.window.size.get();
        rig.working(80);
        assert_ne!(rig.window.size.get(), before);
        rig.command_c();
        assert_eq!(*rig.copied.lock().unwrap(), [("word word".into(), false)]);
    }

    #[test]
    fn a_copied_part_uses_the_shared_clipboard_flag() {
        let rig = Rig::new();
        rig.working(3);
        rig.app.panel.invoke_select_body(0, 4);
        rig.app.in_use.store(true, Ordering::SeqCst);
        rig.command_c();
        assert!(rig.copied.lock().unwrap().is_empty());
        assert!(rig.app.in_use.swap(false, Ordering::SeqCst));
        rig.command_c();
        assert_eq!(*rig.copied.lock().unwrap(), [("word".into(), false)]);
        assert!(!rig.app.in_use.load(Ordering::SeqCst));
    }

    #[test]
    fn the_line_about_the_shortcut_is_there_only_without_the_keyboard() {
        let rig = Rig::new();
        rig.refused(false);
        assert_ne!(rig.app.panel.get_go_to(), "");
        rig.app.hide();
        rig.refused(true);
        assert_eq!(rig.app.panel.get_go_to(), "");
    }

    #[test]
    fn the_line_names_the_shortcut_in_use() {
        let rig = Rig::new();
        let line = || {
            rig.app.hide();
            rig.refused(false);
            rig.app.panel.get_go_to().to_string()
        };
        let naming = |text: &str| {
            let shown = shortcut::shown(&shortcut::parse(text).unwrap());
            format!("Press {shown} to go to this panel.")
        };
        let save = |text: Option<&str>| {
            let text = text.map(String::from);
            assert!(
                rig.preferences
                    .update(|all| all.main_shortcut = text)
                    .is_ok()
            );
            rig.app.shortcuts.refresh();
        };
        let first = rig.preferences.get().main_shortcut.unwrap();
        assert_eq!(line(), naming(&first));
        // Changed, paused and on again, and cleared.
        let other = "control+alt+KeyK";
        save(Some(other));
        assert_ne!(naming(other), naming(&first));
        assert_eq!(line(), naming(other));
        rig.app.set_paused(true);
        assert_eq!(line(), "");
        rig.app.set_paused(false);
        assert_eq!(line(), naming(other));
        save(None);
        assert_eq!(line(), "");
    }

    #[test]
    fn a_hidden_panel_keeps_no_text_and_no_busy_sign() {
        let rig = Rig::new();
        rig.working(3);
        rig.app.hide();
        assert_eq!(rig.app.panel.get_body(), "");
        assert!(rig.app.panel.get_kind() != PanelKind::Working);
    }

    #[test]
    fn esc_cancels_after_the_retry_button_was_pressed_with_the_keyboard() {
        let rig = Rig::new();
        let asked = rig.asked();
        rig.show(
            PanelState::Failed(Failure {
                message: "No connection.".into(),
                button: Some(Button::Retry),
            }),
            true,
        );
        rig.key(Key::Tab);
        rig.key(Key::Space);
        assert_eq!(asked.take(), ["act"]);
        rig.show(
            PanelState::Working {
                partial: String::new(),
            },
            true,
        );
        rig.key(Key::Escape);
        assert_eq!(asked.take(), ["dismiss"]);
    }

    #[test]
    fn the_keys_work_after_the_button_that_had_them_has_gone() {
        let rig = Rig::new();
        let asked = rig.asked();
        rig.working(3);
        // Past the text box, to Cancel.
        rig.key(Key::Tab);
        rig.key(Key::Tab);
        rig.long_review();
        rig.key(Key::Return);
        rig.key(Key::Escape);
        assert_eq!(asked.take(), ["replace", "dismiss"]);
        // From a button of the review to a message, and to the list.
        for _ in 0..3 {
            rig.key(Key::Tab);
        }
        rig.refused(true);
        rig.key(Key::Escape);
        assert_eq!(asked.take(), ["dismiss"]);
        rig.key(Key::Tab);
        rig.key(Key::Tab);
        rig.show(PanelState::List { commands: vec![] }, true);
        rig.key("a");
        assert_eq!(rig.app.panel.get_search(), "a");
        rig.working(3);
        rig.key(Key::Escape);
        assert_eq!(asked.take(), ["dismiss"]);
    }

    #[test]
    fn a_selection_stays_when_the_buttons_under_it_change() {
        let rig = Rig::new();
        rig.working(3);
        rig.app.panel.invoke_select_body(0, 3);
        rig.long_review();
        rig.command_c();
        assert_eq!(*rig.copied.lock().unwrap(), [("the".into(), false)]);
    }

    /// macOS moves the window itself, and may never say that the button was let go.
    #[test]
    fn a_drag_starts_at_the_press_and_the_next_click_works_without_a_release() {
        let rig = Rig::new();
        let asked = rig.asked();
        rig.working(3);
        let window = &rig.window.window;
        let button = PointerEventButton::Left;
        let press = |x, y| {
            let position = LogicalPosition::new(x, y);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button });
            position
        };
        press(200., 20.);
        assert_eq!(DRAGS.get(), 1);
        rig.turn();
        // The close button.
        let position = press(418., 22.);
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
        assert_eq!(DRAGS.get(), 1);
        assert_eq!(asked.take(), ["dismiss"]);
    }

    #[test]
    fn slint_keeps_no_text_of_a_closed_panel() {
        let rig = Rig::new();
        rig.working(3);
        // As Slint does when it draws a box that has the keyboard.
        *rig.window.kept.borrow_mut() = "word word word ".into();
        rig.app.hide();
        assert_eq!(*rig.window.kept.borrow(), "");
        // And a panel that opens after it still has its keys.
        let asked = rig.asked();
        rig.long_review();
        rig.key(Key::Return);
        assert_eq!(asked.take(), ["replace"]);
    }

    #[test]
    fn an_update_of_an_open_panel_does_not_take_the_keyboard_back() {
        let rig = Rig::new();
        rig.working(1);
        assert!(rig.app.had_keyboard());
        // The person clicked in another app.
        screen::KEYBOARD.set(false);
        rig.app
            .window_event(&winit::event::WindowEvent::Focused(false));
        let before = rig.window.size.get();
        rig.working(80);
        assert_ne!(rig.window.size.get(), before);
        assert!(!screen::KEYBOARD.get());
    }

    #[test]
    fn a_panel_that_lost_the_keyboard_once_has_not_kept_it() {
        let rig = Rig::new();
        rig.working(1);
        rig.app
            .window_event(&winit::event::WindowEvent::Focused(false));
        // It has the keyboard again, by a click.
        assert!(rig.app.has_keyboard());
        assert!(!rig.app.had_keyboard());
        rig.app.hide();
        rig.working(1);
        assert!(rig.app.had_keyboard());
    }

    #[test]
    fn the_panel_waits_with_its_new_size_while_the_mouse_button_is_held_on_it() {
        let rig = Rig::new();
        rig.working(1);
        let before = rig.window.size.get();
        screen::MOUSE.set(true);
        rig.working(80);
        rig.turn();
        assert_eq!(rig.window.size.get(), before);
        screen::MOUSE.set(false);
        rig.turn();
        rig.turn();
        let after = rig.window.size.get();
        assert_ne!(after, before);
        // Held in another app: no reason to wait.
        screen::MOUSE.set(true);
        screen::KEYBOARD.set(false);
        rig.working(1);
        assert_ne!(rig.window.size.get(), after);
    }

    #[test]
    fn a_crash_of_the_worker_closes_the_panel_and_is_said_once_and_at_each_press() {
        let rig = Rig::new();
        rig.working(3);
        // A command that was waiting when the worker crashed.
        rig.press();
        assert!(rig.app.in_use.load(Ordering::SeqCst));
        rig.sent.take();
        rig.app.worker_crashed();
        assert!(rig.app.spot.borrow().at().is_none());
        assert_eq!(notice::open_text().as_deref(), Some(STOPPED));
        assert!(!rig.app.in_use.load(Ordering::SeqCst));
        for _ in 0..2 {
            notice::drop_open();
            rig.press();
            assert_eq!(notice::open_text().as_deref(), Some(STOPPED));
        }
    }

    #[test]
    fn a_press_that_finds_the_crash_first_says_it_and_the_crash_does_not_say_it_again() {
        let rig = Rig::new();
        rig.working(3);
        rig.sent.take();
        rig.press();
        assert!(rig.app.spot.borrow().at().is_none());
        assert_eq!(notice::open_text().as_deref(), Some(STOPPED));
        notice::drop_open();
        rig.app.worker_crashed();
        assert_eq!(notice::open_text(), None);
    }

    #[test]
    fn only_a_crash_counts_as_one() {
        for crashes in [false, true] {
            let told = Cell::new(false);
            watch(
                || assert!(!crashes, "a test crashes here"),
                || told.set(true),
            );
            assert_eq!(told.get(), crashes);
        }
    }

    /// The button by the mouse, and Return. What the worker does with it is in tests/controller.rs.
    #[test]
    fn replace_and_return_both_say_whether_the_panel_kept_the_keyboard() {
        let rig = Rig::new();
        connect(&rig.app);
        for lost in [false, true] {
            for by_mouse in [false, true] {
                rig.app.hide();
                rig.app.in_use.store(false, Ordering::SeqCst);
                rig.long_review();
                if lost {
                    rig.app
                        .window_event(&winit::event::WindowEvent::Focused(false));
                }
                // By now the click has given it the keyboard back.
                assert!(rig.app.has_keyboard());
                if by_mouse {
                    let size = rig.window.size.get();
                    let position =
                        LogicalPosition::new(size.width as f32 - 40., size.height as f32 - 26.);
                    let button = PointerEventButton::Left;
                    let window = &rig.window.window;
                    window.dispatch_event(WindowEvent::PointerMoved { position });
                    window.dispatch_event(WindowEvent::PointerPressed { position, button });
                    window.dispatch_event(WindowEvent::PointerReleased { position, button });
                } else {
                    rig.key(Key::Return);
                }
                let sent = rig.sent.borrow_mut().as_mut().unwrap().try_recv();
                let had_keyboard = !lost;
                assert_eq!(sent, Ok(Command::Accept { had_keyboard }), "{by_mouse}");
            }
        }
    }

    /// In a process of its own, because all tests in this one share a log.
    #[test]
    fn a_crash_is_logged_once_in_a_fixed_line() {
        let crash = "app::panel::tests::a_crash_of_the_worker_closes_the_panel_and_is_said_once_and_at_each_press";
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args([crash, "--exact", "--nocapture"])
            .output()
            .unwrap();
        assert!(ran.status.success());
        let log = String::from_utf8(ran.stderr).unwrap();
        let lines = log.lines().filter(|line| line.contains("worker"));
        let ends: Vec<_> = lines
            .map(|line| line.split(' ').skip(1).collect::<Vec<_>>())
            .collect();
        assert_eq!(ends, [["------", "worker.stopped"]], "{log}");
    }

    #[test]
    fn a_panel_that_was_on_its_way_at_the_crash_does_not_open() {
        let rig = Rig::new();
        rig.working(3);
        rig.sent.take();
        rig.press();
        // What the worker had asked for just before it crashed arrives now.
        rig.working(3);
        rig.app.worker_crashed();
        rig.press();
        assert!(rig.app.spot.borrow().at().is_none(), "the panel stays open");
    }

    #[test]
    fn a_refused_second_read_is_looked_at_once_after_two_seconds_while_it_is_open() {
        let rig = Rig::new();
        let sent = || rig.sent.borrow_mut().as_mut().unwrap().try_recv().ok();
        let refused = || {
            rig.app.in_use.store(false, Ordering::SeqCst);
            let state = PanelState::NotPasted {
                result: "the cat".into(),
                why: NotPasted::SelectionChanged,
            };
            rig.show(state, true);
        };
        let turns = |count| (0..count).for_each(|_| rig.turn());
        refused();
        turns(18);
        assert_eq!(sent(), None);
        turns(3);
        let had_keyboard = true;
        assert_eq!(sent(), Some(Command::LookForLateCopy { had_keyboard }));
        assert!(rig.app.in_use.load(Ordering::SeqCst));
        assert!(rig.app.spot.borrow().at().is_some(), "it stays open");
        turns(30);
        assert_eq!(sent(), None);
        // Closed, or closed by a press, before the two seconds are over.
        for press in [false, true] {
            refused();
            if press {
                rig.press();
                assert!(matches!(sent(), Some(Command::Shortcut { .. })));
                rig.app.in_use.store(false, Ordering::SeqCst);
            } else {
                rig.app.hide();
            }
            turns(30);
            assert_eq!(sent(), None, "press: {press}");
        }
    }

    #[test]
    fn the_worker_hears_of_a_copied_part_but_not_of_one_that_was_dropped() {
        let rig = Rig::new();
        rig.working(3);
        rig.app.panel.invoke_select_body(0, 4);
        let sent = || rig.sent.borrow_mut().as_mut().unwrap().try_recv().ok();
        rig.app.in_use.store(true, Ordering::SeqCst);
        rig.command_c();
        assert_eq!(sent(), None);
        rig.app.in_use.store(false, Ordering::SeqCst);
        rig.command_c();
        assert_eq!(sent(), Some(Command::PartCopied));
    }
}
