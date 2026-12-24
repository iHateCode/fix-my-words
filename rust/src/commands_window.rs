//! Joins the Commands tab of the Settings window to its rules in `commands_tab`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use slint::{
    ComponentHandle, DataTransfer, Model, ModelRc, SharedString, Timer, TimerMode, VecModel,
};

use crate::commands_tab::{
    CommandsTab, EXPORT_NAME, FileDialogs, OPEN_MESSAGE, Question, Request, SAVE_DELAY, SaveTimer,
    count_line,
};
use crate::core::commands::{CommandList, FixCommand, built_in, shown_name};
use crate::core::preferences::Preferences;
use crate::store::Kept;
use crate::ui::{CommandDrag, CommandsQuestion, SettingsWindow};

/// Fills the tab's properties and answers its callbacks. It owns the half-second timer, a `slint::Timer`,
/// so a test moves it with Slint's mock time.
pub struct CommandsScreen {
    window: slint::Weak<SettingsWindow>,
    tab: RefCell<CommandsTab>,
    dialogs: Option<Box<dyn FileDialogs>>,
    /// The names in the list. Changed row by row, so that typing a name does not rebuild it.
    names: Rc<VecModel<SharedString>>,
    changed: RefCell<Option<Box<dyn Fn()>>>,
}

struct Wait {
    timer: Timer,
    screen: Weak<CommandsScreen>,
}

impl SaveTimer for Wait {
    fn restart(&self) {
        let screen = self.screen.clone();
        self.timer
            .start(TimerMode::SingleShot, SAVE_DELAY, move || {
                if let Some(screen) = screen.upgrade() {
                    screen.save_now();
                }
            });
    }

    fn stop(&self) {
        self.timer.stop();
    }
}

/// A dragged row travels as data of ours, not as text, so nothing dragged in from elsewhere fits.
struct Row(i32);

impl CommandsScreen {
    /// Connects and fills the tab. `dialogs` None hides "Import…" and "Export…".
    pub fn new(
        window: &SettingsWindow,
        commands: Arc<Kept<CommandList>>,
        preferences: Arc<Kept<Preferences>>,
        folder: Option<PathBuf>,
        dialogs: Option<Box<dyn FileDialogs>>,
    ) -> Rc<CommandsScreen> {
        let screen = Rc::new_cyclic(|screen| {
            let wait = Box::new(Wait {
                timer: Timer::default(),
                screen: screen.clone(),
            });
            CommandsScreen {
                window: window.as_weak(),
                tab: RefCell::new(CommandsTab::new(commands, preferences, folder, wait)),
                dialogs,
                names: Rc::default(),
                changed: RefCell::new(None),
            }
        });
        window.set_command_names(ModelRc::from(screen.names.clone()));
        window.set_commands_has_files(screen.dialogs.is_some());
        screen.connect(window);
        screen.fill();
        screen
    }

    /// `then` runs after each thing the person does on the tab, so that the shortcuts are compared again.
    pub fn on_changed(&self, then: impl Fn() + 'static) {
        *self.changed.borrow_mut() = Some(Box::new(then));
    }

    fn done(&self) {
        self.fill();
        if let Some(then) = &*self.changed.borrow() {
            then();
        }
    }

    /// `CommandsTab::save_now`, for Quit.
    pub fn save_now(&self) {
        self.tab.borrow_mut().save_now();
        self.done();
    }

    /// `CommandsTab::close`, for the window closing.
    pub fn close(&self) {
        self.tab.borrow_mut().close();
        self.done();
    }

    fn act(self: &Rc<Self>, step: impl FnOnce(&mut CommandsTab) -> Option<Request>) {
        let request = step(&mut self.tab.borrow_mut());
        self.done();
        if let Some(request) = request {
            self.ask(request);
        }
    }

    fn ask(self: &Rc<Self>, request: Request) {
        let Some(dialogs) = &self.dialogs else {
            return;
        };
        let screen = Rc::downgrade(self);
        match request {
            Request::PickOpen => dialogs.pick_json_to_open(
                OPEN_MESSAGE,
                Box::new(move |path| {
                    if let Some(screen) = screen.upgrade() {
                        screen.act(|tab| {
                            tab.opened(path);
                            None
                        });
                    }
                }),
            ),
            Request::PickSave => dialogs.pick_json_to_save(
                EXPORT_NAME,
                Box::new(move |path| {
                    if let Some(screen) = screen.upgrade() {
                        screen.act(|tab| tab.saved_to(path));
                    }
                }),
            ),
        }
    }

    fn connect(self: &Rc<Self>, window: &SettingsWindow) {
        // Weak, so that the window does not hold the screen alive.
        fn on<A>(
            screen: &Rc<CommandsScreen>,
            step: impl Fn(&mut CommandsTab, A) -> Option<Request> + 'static,
        ) -> impl Fn(A) + 'static {
            let screen = Rc::downgrade(screen);
            move |value| {
                if let Some(screen) = screen.upgrade() {
                    screen.act(|tab| step(tab, value));
                }
            }
        }
        // A step with no value and no dialog.
        fn does(
            screen: &Rc<CommandsScreen>,
            step: impl Fn(&mut CommandsTab) + 'static,
        ) -> impl Fn() + 'static {
            let act = on(screen, move |tab, ()| {
                step(tab);
                None
            });
            move || act(())
        }
        // A step that may need a dialog.
        fn asks(
            screen: &Rc<CommandsScreen>,
            step: impl Fn(&mut CommandsTab) -> Option<Request> + 'static,
        ) -> impl Fn() + 'static {
            let act = on(screen, move |tab, ()| step(tab));
            move || act(())
        }
        let row = |row: i32| usize::try_from(row).ok();
        let drag = window.global::<CommandDrag>();
        drag.on_pack(|row| {
            let mut data = DataTransfer::default();
            data.set_user_data(Rc::new(Row(row)));
            data
        });
        drag.on_unpack(|data| {
            let row = data
                .user_data()
                .and_then(|data| data.downcast::<Row>().ok());
            row.map_or(-1, |row| row.0)
        });
        window.on_command_picked(on(self, move |tab, picked| {
            tab.select(row(picked));
            None
        }));
        window.on_command_add(does(self, CommandsTab::add));
        window.on_command_delete(does(self, CommandsTab::delete_selected));
        let moved = on(self, move |tab, (from, gap)| {
            if let (Some(from), Some(gap)) = (row(from), row(gap)) {
                tab.move_row(from, gap);
            }
            None
        });
        window.on_command_moved(move |from, gap| moved((from, gap)));
        window.on_command_stepped(on(self, |tab, down| {
            tab.move_selected(down);
            None
        }));
        window.on_command_name_edited(on(self, |tab, name: SharedString| {
            tab.edit_name(&name);
            None
        }));
        window.on_command_instruction_edited(on(self, |tab, text: SharedString| {
            tab.edit_instruction(&text);
            None
        }));
        window.on_command_instantly_toggled(on(self, |tab, on| {
            tab.set_apply_instantly(on);
            None
        }));
        window.on_command_reset(does(self, CommandsTab::reset_selected));
        window.on_command_field_left(does(self, CommandsTab::save_now));
        window.on_commands_left(does(self, CommandsTab::save_now));
        window.on_commands_reset_all(does(self, CommandsTab::ask_reset_all));
        window.on_commands_reset_confirmed(does(self, CommandsTab::reset_all));
        window.on_commands_import(does(self, CommandsTab::ask_import));
        window.on_commands_choose_file(asks(self, CommandsTab::choose_file));
        window.on_commands_export_first(asks(self, CommandsTab::export_first));
        window.on_commands_cancel(does(self, CommandsTab::cancel));
        window.on_commands_export(asks(self, CommandsTab::export));
        window.on_commands_alert_closed(does(self, CommandsTab::dismiss_alert));
    }

    fn fill(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let tab = self.tab.borrow();
        let list = tab.commands();
        for (row, command) in list.iter().enumerate() {
            let name: SharedString = match command.name.as_str() {
                "" => "Untitled".into(),
                name => shown_name(name).into(),
            };
            match self.names.row_data(row) {
                None => self.names.push(name),
                Some(shown) if shown != name => self.names.set_row_data(row, name),
                Some(_) => {}
            }
        }
        while self.names.row_count() > list.len() {
            self.names.remove(list.len());
        }
        let selected = tab.selected().and_then(|row| Some((row, list.get(row)?)));
        window.set_command_selected(selected.map_or(-1, |(row, _)| row as i32));
        let command = selected.map(|(_, command)| command);
        let name = command.map_or(String::new(), |command| shown_name(&command.name));
        let instruction = command.map_or("", |command| &command.instruction);
        // Only a different text is set: setting one moves the cursor and forgets undo.
        if window.get_command_name() != name {
            window.set_command_name(name.into());
        }
        if window.get_command_instruction() != instruction {
            window.set_command_instruction(instruction.into());
        }
        window.set_command_count(count_line(instruction).into());
        window.set_command_instantly(command.is_some_and(|command| command.apply_instantly));
        // Only where "Reset to default" has something to give back.
        window.set_command_built_in(command.is_some_and(|command| {
            let same = |built_in: &FixCommand| built_in.built_in_id == command.built_in_id;
            command.built_in_id.is_some() && built_in().iter().any(same)
        }));
        let stopped = tab.stopped();
        window.set_commands_enabled(tab.can_change());
        window.set_commands_stopped(stopped.unwrap_or_default().into());
        let not_saved = if tab.not_saved() {
            "Couldn't save your commands."
        } else {
            ""
        };
        window.set_commands_not_saved(not_saved.into());
        window.set_commands_picking(tab.picking());
        let question = tab.question();
        window.set_commands_question(match question {
            None => CommandsQuestion::None,
            Some(Question::ResetAll) => CommandsQuestion::ResetAll,
            Some(Question::Import(_)) => CommandsQuestion::Import,
        });
        window
            .set_commands_question_title(question.map(Question::title).unwrap_or_default().into());
        window.set_commands_question_message(question.map_or("", Question::message).into());
        window.set_commands_alert(tab.alert().unwrap_or_default().into());
    }
}
