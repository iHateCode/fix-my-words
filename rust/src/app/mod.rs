//! The window thread: the panel, Settings, the tray and the shortcut, and the worker that they command.

mod commands;
mod history;
pub mod keyboard;
mod notice;
mod panel;
mod shortcuts;
mod start;
mod tray;

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use slint::{ComponentHandle, Timer};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use self::keyboard::KeptKeyboard;
use crate::changes::PanelText;
use crate::commands_window::CommandsScreen;
use crate::controller::{self, Command, Screen, Setup};
use crate::core::commands::CommandList;
use crate::core::endpoint::{self, Server};
use crate::core::openrouter::OpenRouter;
use crate::core::resources;
use crate::history::{History, HistorySwitch};
use crate::history_window::SwitchScreen;
use crate::key_store::SystemKeyStore;
use crate::list::ListScreen;
use crate::settings::{self, Keep, Request, Settings};
use crate::settings_window::SettingsScreen;
use crate::spot::Spot;
use crate::store::{self, Kept, Store};
use crate::types::*;
use crate::ui::{AboutWindow, PanelWindow, SettingsTab};
use crate::{log, platform};

/// The variable that names a stub server. Release builds ignore it.
const SERVER_VARIABLE: &str = "FMW_POC_OPENROUTER_BASE_URL";

/// Said when the worker has crashed: without it nothing is read, fixed or pasted.
const STOPPED: &str =
    "Fix My Words has stopped working. Quit it from its menu, and then start it again.";

struct App {
    panel: PanelWindow,
    list: Rc<ListScreen>,
    settings: Rc<SettingsScreen<SystemKeyStore>>,
    commands_tab: Rc<CommandsScreen>,
    shortcuts: shortcuts::Screen,
    about: AboutWindow,
    start: start::Start,
    history: Arc<History>,
    history_switch: Rc<SwitchScreen>,
    history_window: RefCell<Option<history::Open>>,
    commands: UnboundedSender<Command>,
    in_use: Arc<AtomicBool>,
    /// The worker has crashed, and the person was told.
    stopped: Cell<bool>,
    text: Rc<PanelText>,
    spot: RefCell<Spot>,
    /// What the panel is placed against.
    anchor: Cell<Rect>,
    keyboard: KeptKeyboard,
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
    fn accept_if_kept(&self, number: u64) {
        on_window_thread(move |app| {
            let had_keyboard = app.had_keyboard();
            app.send_exclusive(Command::AcceptInstant {
                number,
                had_keyboard,
            });
        });
    }
    fn focus_panel(&self) {
        on_window_thread(App::focus_panel);
    }
    fn quit(&self) {
        let _ = slint::invoke_from_event_loop(|| {
            let _ = slint::quit_event_loop();
        });
    }
}

impl App {
    fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            self.say_stopped();
        }
    }

    /// The worker thread has crashed. A press may have found out before this message came.
    fn worker_crashed(&self) {
        if !self.stopped.get() {
            self.say_stopped();
        }
    }

    /// Closes the panel, which the worker can no longer do, and says what happened. Again at each press.
    fn say_stopped(&self) {
        if self.quit_timer.running() {
            // The person asked to quit. There is nobody left to wait for.
            let _ = slint::quit_event_loop();
            return;
        }
        if !self.stopped.replace(true) {
            log::event("worker.stopped", &[]);
            self.hide();
            // For Copy in the history, which looks at it too. A command that was still waiting left it set.
            self.in_use.store(false, Ordering::SeqCst);
        }
        if notice::show(STOPPED, || {}).is_err() {
            log::event("notice_not_shown", &[]);
        }
    }

    /// Queues a command that uses the clipboard. A press while it is in use is dropped.
    fn send_exclusive(&self, command: Command) {
        if self.stopped.get() {
            return self.say_stopped();
        }
        if !self.in_use.swap(true, Ordering::SeqCst) {
            // An old message's timer must not close what this press opens.
            if matches!(command, Command::Shortcut { .. }) {
                self.close_timer.stop();
                self.spot.borrow_mut().pressed();
            }
            self.send(command);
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
            Button::OpenSettings => {
                self.settings.window().set_tab(SettingsTab::Ai); // the key or the model is at fault
                self.open_settings();
            }
            Button::OpenOpenRouter => open_address("https://openrouter.ai/settings/credits"),
            Button::OpenSystemSettings => open_address(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
            ),
            Button::Retry => {}
        }
    }

    fn open_settings(&self) {
        self.shortcuts.stop_recording();
        self.start.refresh();
        self.history_switch.refresh();
        self.settings.open();
        bring_up(self.settings.window());
    }

    fn quit(&self) {
        self.shortcuts.stop_recording();
        self.commands_tab.save_now(); // now, should the app be ended before its loop is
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
    platform::focus_window(window.window());
}

// The callbacks look the app up again, so that no component holds itself alive.
fn with(act: fn(&App)) -> impl FnMut() + 'static {
    move || {
        if let Some(app) = self::app() {
            act(&app);
        }
    }
}

fn connect(app: &App) {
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
    app.panel.on_resized(with(App::fit));
}

/// Closing Settings closes both pages that have something to forget. `on_closed` holds only one closure.
fn close_together(
    settings: &SettingsScreen<SystemKeyStore>,
    tab: Rc<CommandsScreen>,
    switch: Rc<SwitchScreen>,
    shortcuts: shortcuts::Screen,
) {
    let weak = Rc::downgrade(&shortcuts);
    tab.on_changed(move || {
        if let Some(shortcuts) = weak.upgrade() {
            shortcuts.refresh();
        }
    });
    settings.on_closed(move || {
        shortcuts.close();
        tab.close();
        switch.close();
    });
}

/// Runs the worker to its end. `crashed` is called unless it ended by itself.
fn watch(work: impl FnOnce(), crashed: impl FnOnce()) {
    // Nothing that the crash left half done is used again. src/log.rs hides the message of the crash.
    if catch_unwind(AssertUnwindSafe(work)).is_err() {
        crashed();
    }
}

/// Runs a request from Settings on a thread of its own, away from the worker, which may be busy with a fix.
fn ask_openrouter(server: &Server, request: Request) {
    let failed = settings::no_answer(&request);
    let server = server.clone();
    let thread = std::thread::Builder::new().name("settings".into());
    let started = thread.spawn(move || {
        let answer = settings::ask(&server, request);
        on_window_thread(|app| app.settings.answer(answer));
    });
    if started.is_err() {
        on_window_thread(|app| app.settings.answer(failed));
    }
}

/// Joins the screens, tray, shortcut and worker. Returns when the event loop ends.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    platform::init_backend()?;
    let value = std::env::var(SERVER_VARIABLE).ok();
    let server = endpoint::server(value.as_deref(), endpoint::OVERRIDE_ALLOWED);
    let test_server = matches!(server, Server::Test(_));
    // A name that is not text counts as set, and is no full path, so it never leads to the person's own folder.
    let folder = std::env::var_os(store::FOLDER_VARIABLE)
        .map(|folder| folder.into_string().unwrap_or_default());
    let folder = store::folder(folder.as_deref(), endpoint::OVERRIDE_ALLOWED);
    let Ok(store) = Store::open_within(folder, Duration::from_secs(2)) else {
        notice::show(
            "Fix My Words is already running, so this copy will close.",
            || {
                let _ = slint::quit_event_loop();
            },
        )?;
        slint::run_event_loop_until_quit()?;
        notice::drop_open();
        return Ok(());
    };
    let store = Arc::new(store);
    if let Some(folder) = store.folder() {
        log::write_to(folder);
    }
    let preferences = Arc::new(Kept::open(store.clone()));
    let commands_file = Arc::new(Kept::<CommandList>::open(store.clone()));
    let history = Arc::new(History::open(store.clone(), preferences.clone()));
    let problems = [
        notice::problem(&preferences, &store),
        notice::problem(&commands_file, &store),
        history.sentence(),
    ];
    let problem = problems
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n");
    let models = Arc::new(Mutex::new(resources::models()));
    let folder = store.folder().map(Path::to_path_buf);
    let keep = Keep {
        preferences: preferences.clone(),
        models: models.clone(),
    };
    let settings_server = server.clone();
    let settings = SettingsScreen::new(
        Settings::new(SystemKeyStore, test_server, keep),
        move |request| ask_openrouter(&settings_server, request),
        || open_address("https://openrouter.ai/keys"),
    )?;
    // Kept with the app until the end: dropping the manager gives the shortcuts back.
    let shortcuts = shortcuts::connect(
        settings.window(),
        shortcuts::manager(),
        preferences.clone(),
        commands_file.clone(),
    );
    let commands_tab = commands::connect(
        settings.window(),
        commands_file.clone(),
        preferences.clone(),
        folder,
    );
    let history_on = crate::history::AVAILABLE && preferences.get().keep_history;
    let history_switch = SwitchScreen::new(
        settings.window(),
        HistorySwitch::new(history.clone(), preferences),
    );
    close_together(
        &settings,
        commands_tab.clone(),
        history_switch.clone(),
        shortcuts.clone(),
    );
    history.on_changed(|| on_window_thread(App::refresh_history));
    let (commands, receiver) = unbounded_channel();
    let in_use = Arc::new(AtomicBool::new(false));
    let panel = platform::as_panel(PanelWindow::new)?;
    let start = start::Start::new(
        platform::start_system().into(),
        settings.window(),
        store.folder().map(Path::to_path_buf),
        models.clone(),
        test_server,
        in_use.clone(),
    );
    let about = AboutWindow::new()?;
    about.set_version(crate::VERSION.into());
    let list = ListScreen::new(&panel, |id| {
        if let Some(app) = app() {
            app.send(Command::Pick(id));
        }
    });
    let text = panel::text(
        &panel,
        platform::desktop(),
        in_use.clone(),
        commands.clone(),
    );
    panel::drag(&panel, platform::drag_window);
    let app = Rc::new(App {
        panel,
        list,
        settings,
        commands_tab,
        shortcuts,
        history: history.clone(),
        history_switch,
        history_window: RefCell::new(None),
        about,
        start,
        commands,
        in_use: in_use.clone(),
        stopped: Cell::new(false),
        text,
        spot: RefCell::default(),
        anchor: Cell::new(Rect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        }),
        keyboard: KeptKeyboard::default(),
        action: RefCell::new(None),
        close_timer: Timer::default(),
        settle_timer: Timer::default(),
        quit_timer: Timer::default(),
    });
    let _tray = tray::show()?;
    connect(&app);
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));

    let key_missing = start::log_start(history_on, || !test_server && !start::key_stored());

    if app.main_shortcut_refused() {
        app.open_settings();
        app.settings.window().set_tab(SettingsTab::General);
        start::focus_settings_later();
    }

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
                test_server,
                in_use,
                retry_pause: Duration::from_secs(1),
                models,
                library: Box::new(commands_file),
                keeper: Box::new(history),
            };
            watch(
                || runtime.block_on(controller::run(setup, receiver)),
                || on_window_thread(App::worker_crashed),
            );
        })?;

    app.ask_for_permission(key_missing);

    // Last, so that it is in front.
    if !problem.is_empty() && notice::show(&problem, || {}).is_err() {
        log::event("notice_not_shown", &[]);
    }

    slint::run_event_loop_until_quit()?;
    // Not joined: after the 10 s limit the worker may still be stuck.
    // Again, for what was typed while the worker finished.
    app.commands_tab.save_now();
    drop(worker);
    log::event(log::step::EXIT, &[]);
    app.start.drop_open();
    notice::drop_open();
    APP.with(|slot| slot.borrow_mut().take());
    Ok(())
}
