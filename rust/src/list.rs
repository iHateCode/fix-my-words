//! The command list in the panel: joins the screen to the rules in `core::commands`. It works on any
//! `PanelWindow`, so a test needs no app and no screen.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::core::commands::{self, CommandId, FixCommand};
use crate::ui::{CommandRow, PanelKind, PanelWindow};

pub struct ListScreen {
    panel: slint::Weak<PanelWindow>,
    commands: RefCell<Vec<FixCommand>>,
    /// The commands behind the rows on the screen, in the same order.
    rows: RefCell<Vec<CommandId>>,
    pick: Box<dyn Fn(CommandId)>,
}

impl ListScreen {
    /// `pick` gets the command that the person chose.
    pub fn new(panel: &PanelWindow, pick: impl Fn(CommandId) + 'static) -> Rc<ListScreen> {
        let list = Rc::new(ListScreen {
            panel: panel.as_weak(),
            commands: RefCell::default(),
            rows: RefCell::default(),
            pick: Box::new(pick),
        });
        // The panel holds these, so they must not hold the list, which knows the panel.
        let weak = Rc::downgrade(&list);
        panel.on_search_edited(move |text| {
            if let Some(list) = weak.upgrade() {
                list.search(&text);
            }
        });
        let weak = Rc::downgrade(&list);
        panel.on_pick_row(move |row| {
            let id = usize::try_from(row)
                .ok()
                .and_then(|row| weak.upgrade()?.rows.borrow().get(row).copied());
            picked(&weak, id);
        });
        let weak = Rc::downgrade(&list);
        panel.on_pick_number(move |number| {
            // Counts in the whole list, even while a search hides that row.
            let id = usize::try_from(number - 1).ok().and_then(|at| {
                let list = weak.upgrade()?;
                let commands = list.commands.borrow();
                commands.get(at).map(|command| command.id)
            });
            picked(&weak, id)
        });
        list
    }

    /// Shows these commands, with an empty search and the first row chosen. Also sets `kind` to `list`,
    /// and the heading. The keys of the list work only in that kind.
    pub fn open(&self, commands: Vec<FixCommand>) {
        *self.commands.borrow_mut() = commands;
        let Some(panel) = self.panel.upgrade() else {
            return;
        };
        panel.set_heading("Fix My Words".into());
        panel.set_search("".into());
        self.search("");
        panel.set_kind(PanelKind::List);
        panel.invoke_take_keys();
    }

    fn search(&self, text: &str) {
        let Some(panel) = self.panel.upgrade() else {
            return;
        };
        let commands = self.commands.borrow();
        let matching = commands::matching(&commands, text);
        *self.rows.borrow_mut() = matching.iter().map(|(_, command)| command.id).collect();
        let rows = matching.iter().map(|(number, command)| CommandRow {
            number: number.map_or(String::new(), |n| n.to_string()).into(),
            name: commands::shown_name(&command.name).into(),
        });
        panel.set_rows(ModelRc::new(VecModel::from_iter(rows)));
        panel.invoke_choose(0);
    }
}

/// Says whether there was a command to pick.
fn picked(list: &Weak<ListScreen>, id: Option<CommandId>) -> bool {
    match (list.upgrade(), id) {
        (Some(list), Some(id)) => {
            (list.pick)(id);
            true
        }
        _ => false,
    }
}
