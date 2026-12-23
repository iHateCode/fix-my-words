//! The window thread: the panel, Settings, the tray and the shortcut, and the worker that they command.

use std::cell::{Cell, RefCell};
use std::process;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::controller::{self, Command, Screen, Setup};
use crate::core::endpoint::{self, Server};
use crate::core::openrouter::OpenRouter;
use crate::key_store::SystemKeyStore;
use crate::types::*;
use crate::ui::{AboutWindow, PanelKind, PanelWindow, SettingsWindow, Tray};
use crate::{log, platform, view};

/// The variable that names a stub server. Release builds ignore it.
const SERVER_VARIABLE: &str = "FMW_POC_OPENROUTER_BASE_URL";
/// The widest and tallest the panel gets, in logical pixels.
const LARGEST: (f32, f32) = (840., 500.);

struct App {
    panel: PanelWindow,
    settings: SettingsWindow,
    about: AboutWindow,
    commands: UnboundedSender<Command>,
    in_use: Arc<AtomicBool>,
    /// Where the panel is, while it shows.
    at: RefCell<Option<Rect>>,
    /// What the panel is placed against.
    anchor: Cell<Rect>,
    /// False once the showing panel has been without the keyboard.
    kept_keyboard: AtomicBool,
    action: RefCell<Option<Button>>,
    close_timer: Timer,
    settle_timer: Timer,
    quit_timer: Timer,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

fn app() -> Option<Rc<App>> {
    APP.with(|app| app.borrow().clone())
}

/// Runs `act` on the window thread. It does not wait.
fn on_window_thread(act: impl FnOnce(&App) + Send + 'static) {
    // This fails only once the event loop has ended, when there is nothing left to show.
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = app() {
            act(&app);
        }
    });
}

struct WindowScreen;

impl Screen for WindowScreen {
    fn show(&self, update: PanelUpdate, anchor: Rect, take_keyboard: bool) {
        on_window_thread(move |app| app.show(update, anchor, take_keyboard));
    }
    fn hide(&self) {
        on_window_thread(App::hide);
    }
    fn open_settings(&self) {
        on_window_thread(App::open_settings);
    }
    fn quit(&self) {
        let _ = slint::invoke_from_event_loop(|| {
            let _ = slint::quit_event_loop();
        });
    }
}

impl App {
    fn had_keyboard(&self) -> bool {
        self.at.borrow().is_some()
            && self.kept_keyboard.load(Ordering::SeqCst)
            && platform::has_keyboard(self.panel.window())
    }

    fn send(&self, command: Command) {
        // Fails only if the worker has died. Quit then ends the loop itself.
        let _ = self.commands.send(command);
    }

    /// Queues a command that uses the clipboard. A press while it is in use is dropped.
    fn send_exclusive(&self, command: Command) {
        if !self.in_use.swap(true, Ordering::SeqCst) {
            // An old message's timer must not close what this press opens.
            if matches!(command, Command::Shortcut { .. }) {
                self.close_timer.stop();
            }
            self.send(command);
        }
    }

    fn show(&self, update: PanelUpdate, anchor: Rect, take_keyboard: bool) {
        self.fill(&update);
        self.anchor.set(anchor);
        self.position(take_keyboard);
        // The height of the new content is known only after a turn of the event loop.
        self.settle_timer.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(30),
            || {
                if let Some(app) = app()
                    && app.at.borrow().is_some()
                {
                    app.position(false);
                }
            },
        );
    }

    /// Sizes and places the panel for what it holds now. `take_keyboard` counts only when it opens.
    fn position(&self, take_keyboard: bool) {
        let window = self.panel.window();
        let anchor = self.anchor.get();
        // Points on a Mac, physical pixels on Windows.
        let scale = if cfg!(target_os = "windows") {
            window.scale_factor()
        } else {
            1.
        };
        let width = self.panel.get_wanted_width();
        let height = self.panel.get_wanted_height().min(LARGEST.1);
        window.set_size(slint::LogicalSize::new(width, height));
        let pixels = |length: f32| (length * scale).ceil() as i32;
        let rect = view::place(
            anchor,
            (pixels(width), pixels(height)),
            (pixels(LARGEST.0), pixels(LARGEST.1)),
            platform::visible_area(anchor),
        );
        let before = *self.at.borrow();
        let take = match before {
            Some(before) if before == rect => return,
            // An open panel keeps what it has: an update must not take the keyboard back.
            Some(_) => platform::has_keyboard(window),
            None => {
                self.kept_keyboard.store(take_keyboard, Ordering::SeqCst);
                take_keyboard
            }
        };
        if platform::show_panel(window, rect, take).is_err() {
            return log::event("panel_show_failed", &[]);
        }
        *self.at.borrow_mut() = Some(rect);
        self.watch_keyboard();
        self.panel.invoke_take_keys();
    }

    /// The window exists only once shown, so the watch starts then. Setting it again replaces it.
    fn watch_keyboard(&self) {
        self.panel.window().on_winit_window_event(|_, event| {
            if let winit::event::WindowEvent::Focused(false) = event
                && let Some(app) = app()
            {
                app.kept_keyboard.store(false, Ordering::SeqCst);
            }
            EventResult::Propagate
        });
    }

    fn fill(&self, update: &PanelUpdate) {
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
                    "Your clipboard couldn't be saved, so nothing was copied. Try again.".into();
                closes_after = two_seconds;
            }
            PanelState::Closed => closes_after = two_seconds,
        }

        panel.set_kind(kind);
        panel.set_message(message.into());
        panel.set_has_body(body.is_some());
        panel.set_body(body.unwrap_or_default().into());
        panel.set_has_changes(changes.is_some());
        panel.set_changes(changes.map(|diff| view::markup(diff)).unwrap_or_default());
        panel.set_wanted_width(if changes.is_some() { LARGEST.0 } else { 440. });
        panel.set_used_backup(used_backup);
        panel.set_too_long(too_long);
        panel.set_clipboard_lost(update.clipboard_lost);
        panel.set_has_copy(has_copy);
        panel.set_action(action.map(title).unwrap_or_default().into());
        *self.action.borrow_mut() = action;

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
            None => self.close_timer.stop(),
        }
    }

    fn hide(&self) {
        self.close_timer.stop();
        if self.at.borrow_mut().take().is_some()
            && platform::hide_panel(self.panel.window()).is_err()
        {
            log::event("panel_hide_failed", &[]);
        }
    }

    fn press_action(&self) {
        let Some(button) = *self.action.borrow() else {
            return;
        };
        if button == Button::Retry {
            return self.send(Command::Retry);
        }
        // Not a Dismiss: that brings the other app forward, over what is about to open.
        self.hide();
        match button {
            Button::OpenSettings => self.open_settings(),
            Button::OpenOpenRouter => open_address("https://openrouter.ai/settings/credits"),
            Button::OpenSystemSettings => open_address(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
            ),
            Button::Retry => {}
        }
    }

    fn open_settings(&self) {
        self.settings.set_typed(SharedString::new());
        self.settings.set_problem(SharedString::new());
        self.show_key_state();
        bring_up(&self.settings);
    }

    fn show_key_state(&self) {
        let key = SystemKeyStore.read();
        self.settings.set_has_key(matches!(key, Ok(Some(_))));
        self.settings.set_key_unreadable(key.is_err());
        if let Err(error) = key {
            self.settings.set_problem(describe(error).into());
        }
    }

    fn save_key(&self, typed: &str) {
        let problem = match ApiKey::new(typed) {
            None => "That is not a key. Paste it again, on one line.",
            Some(key) => match SystemKeyStore.save(&key) {
                Ok(()) => {
                    self.settings.set_typed(SharedString::new());
                    ""
                }
                Err(error) => describe(error),
            },
        };
        self.settings.set_problem(problem.into());
        self.show_key_state();
    }

    fn remove_key(&self) {
        let problem = SystemKeyStore.remove().err().map_or("", describe);
        self.settings.set_problem(problem.into());
        self.show_key_state();
    }

    fn quit(&self) {
        let command = Command::Quit {
            had_keyboard: self.had_keyboard(),
        };
        if self.commands.send(command).is_err() {
            let _ = slint::quit_event_loop();
            return;
        }
        // In case the worker is stuck. A read or a paste takes far less.
        self.quit_timer.start(
            slint::TimerMode::SingleShot,
            Duration::from_secs(10),
            || {
                log::event("quit_timed_out", &[]);
                let _ = slint::quit_event_loop();
            },
        );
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

fn describe(error: KeyStoreError) -> &'static str {
    match error {
        KeyStoreError::Locked => "The system's key store is locked. Unlock it and try again.",
        KeyStoreError::Failed => "The system's key store didn't answer. Nothing was changed.",
    }
}

/// Opens a fixed address with the system's own handler.
fn open_address(address: &'static str) {
    let mut command = if cfg!(target_os = "macos") {
        process::Command::new("/usr/bin/open")
    } else {
        let mut command = process::Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    if command.arg(address).spawn().is_err() {
        log::event("open_address_failed", &[]);
    }
}

fn bring_up(window: &impl ComponentHandle) {
    if window.show().is_err() {
        return log::event("window_show_failed", &[]);
    }
    window
        .window()
        .with_winit_window(|window| window.focus_window());
}

/// A plain filled disc with a tick, drawn here so that the program carries no picture file.
fn tray_picture() -> Image {
    const SIZE: u32 = 32;
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(SIZE, SIZE);
    for (index, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((index as u32 % SIZE) as i32, (index as u32 / SIZE) as i32);
        let inside = (x - 16).pow(2) + (y - 16).pow(2) <= 15 * 15;
        let tick = ((8..=14).contains(&x) && (y - x - 7).abs() <= 2)
            || ((14..=24).contains(&x) && (y + x - 35).abs() <= 2);
        *pixel = match (inside, tick) {
            (false, _) => Rgba8Pixel::new(0, 0, 0, 0),
            (true, true) => Rgba8Pixel::new(255, 255, 255, 255),
            (true, false) => Rgba8Pixel::new(46, 139, 87, 255),
        };
    }
    Image::from_rgba8(pixels)
}

/// The same shortcut handling on both systems; only the keys differ.
fn register_shortcut() -> Result<GlobalHotKeyManager, global_hotkey::Error> {
    let shortcut = if cfg!(target_os = "macos") {
        HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::META),
            Code::KeyP,
        )
    } else {
        HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::F9)
    };
    let manager = GlobalHotKeyManager::new()?;
    manager.register(shortcut)?;
    GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            on_window_thread(|app| {
                let had_keyboard = app.had_keyboard();
                app.send_exclusive(Command::Shortcut { had_keyboard });
            });
        }
    }));
    Ok(manager)
}

fn connect(app: &App, tray: &Tray) {
    // The callbacks look the app up again, so that no component holds itself alive.
    fn with(act: fn(&App)) -> impl FnMut() + 'static {
        move || {
            if let Some(app) = self::app() {
                act(&app);
            }
        }
    }
    app.panel.on_replace(with(|app| {
        let had_keyboard = app.had_keyboard();
        app.send_exclusive(Command::Accept { had_keyboard });
    }));
    app.panel.on_copy(with(|app| {
        let had_keyboard = app.had_keyboard();
        app.send(Command::Copy { had_keyboard });
    }));
    app.panel.on_dismiss(with(|app| {
        let had_keyboard = app.had_keyboard();
        app.send(Command::Dismiss { had_keyboard });
    }));
    app.panel.on_act(with(App::press_action));
    app.settings.on_save(|typed| {
        if let Some(app) = self::app() {
            app.save_key(&typed);
        }
    });
    app.settings.on_remove(with(App::remove_key));
    tray.on_open_settings(with(App::open_settings));
    tray.on_open_about(with(|app| bring_up(&app.about)));
    tray.on_quit(with(App::quit));
}

/// Joins the screens, tray, shortcut and worker. Returns when the event loop ends.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    platform::init_backend()?;
    let (commands, receiver) = unbounded_channel();
    let in_use = Arc::new(AtomicBool::new(false));
    let app = Rc::new(App {
        panel: platform::as_panel(PanelWindow::new)?,
        settings: SettingsWindow::new()?,
        about: AboutWindow::new()?,
        commands,
        in_use: in_use.clone(),
        at: RefCell::new(None),
        anchor: Cell::new(Rect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        }),
        kept_keyboard: AtomicBool::new(false),
        action: RefCell::new(None),
        close_timer: Timer::default(),
        settle_timer: Timer::default(),
        quit_timer: Timer::default(),
    });
    let tray = Tray::new()?;
    tray.set_picture(tray_picture());
    connect(&app, &tray);
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));

    // Kept until the end: dropping it gives the shortcut back.
    let shortcut = register_shortcut();
    if shortcut.is_err() {
        log::event("shortcut_taken", &[]);
        app.settings.set_shortcut_problem(
            "The shortcut is already taken by another program, so it does nothing.".into(),
        );
        app.open_settings();
    }

    let value = std::env::var(SERVER_VARIABLE).ok();
    let server = endpoint::server(value.as_deref(), endpoint::OVERRIDE_ALLOWED);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let worker = std::thread::Builder::new()
        .name("worker".into())
        .spawn(move || {
            let setup = Setup {
                desktop: platform::desktop(),
                ai: OpenRouter::new(&server),
                keys: SystemKeyStore,
                screen: WindowScreen,
                test_server: matches!(server, Server::Test(_)),
                in_use,
                retry_pause: Duration::from_secs(1),
            };
            runtime.block_on(controller::run(setup, receiver));
        })?;

    slint::run_event_loop_until_quit()?;
    // Not joined: after the 10 s limit the worker may still be stuck.
    drop(worker);
    APP.with(|slot| slot.borrow_mut().take());
    Ok(())
}
