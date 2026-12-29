//! Switching file nesting and choosing its set, and the drop-down of its button (specs/solution-explorer/file-nesting.md).

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Subscription, Window, point};
use rustide_commands::{CommandId, MenuCommandRow, MenuItem};
use rustide_user_interface::{CommandHandler, MenuPopup, MenuPopupEvent, ToolbarButton, ToolbarButtonBounds};
use rustide_workspace::{FileNestingChoice, FileNestingSet};

use crate::{
    explorer_commands::{ADD_CUSTOM_FILE_NESTING, CLOSE_FILE_NESTING_LIST, FILE_NESTING, FILE_NESTING_LIST, SELECT_FILE_NESTING_SET},
    solution_explorer::{SolutionExplorer, no_solution, toolbar_button},
};

/// The drop-down of the File Nesting button (SENEST-006).
#[derive(Debug, Default)]
pub(crate) struct FileNestingList {
    /// Whether it is open.
    is_open: bool,
    /// The menu drawn for it and the subscription to its events.
    popup: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where the button was drawn last.
    button_bounds: ToolbarButtonBounds,
    /// Whether another frame was asked for, because the button was not drawn yet when the list was to be.
    has_asked_for_frame: bool,
}

impl FileNestingList {
    /// Returns the menu, while it is drawn.
    pub(crate) fn popup(&self) -> Option<Entity<MenuPopup>> {
        self.popup.as_ref().map(|(popup, _)| popup.clone())
    }

    /// Opens the list when it `is_open`, or closes it otherwise. The menu follows when the window is drawn.
    pub(crate) const fn set_open(&mut self, is_open: bool) {
        self.is_open = is_open;
        self.has_asked_for_frame = false;
    }
}

impl SolutionExplorer {
    /// Returns how the files of the open solution nest, or the usual choice without one.
    fn file_nesting(&self, app: &App) -> FileNestingChoice {
        self.solution.read(app).file_nesting().unwrap_or_default()
    }

    /// Returns whether a set can be chosen: a solution is open and nesting is on (SENEST-005).
    pub(crate) fn can_choose_file_nesting_set(&self, app: &App) -> bool {
        self.solution.read(app).file_nesting().is_some_and(|choice| choice.is_on)
    }

    /// Switches nesting off, or on again with the set it had (SETOOL-009).
    pub(crate) fn toggle_file_nesting(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let choice = self.solution.read(context).file_nesting().ok_or_else(no_solution)?;
        self.choose_file_nesting(FileNestingChoice { is_on: !choice.is_on, ..choice }, context)
    }

    /// Chooses the set that commands call `name`, which only works while nesting is on (SENEST-005).
    pub(crate) fn select_file_nesting_set(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let choice = self.solution.read(context).file_nesting().ok_or_else(no_solution)?;
        let set = FileNestingSet::from_name(name).ok_or_else(|| format!("there are no file nesting settings called {name}"))?;
        if !choice.is_on {
            return Err("file nesting is off".to_owned());
        }
        self.choose_file_nesting(FileNestingChoice { set, ..choice }, context)
    }

    /// Makes the files of the open solution nest as `choice` says. The tree follows once it is built. An open list closes, because it shows the choice before.
    fn choose_file_nesting(&mut self, choice: FileNestingChoice, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.set_file_nesting_list_open(false, context);
        if self.solution.update(context, |solution, solution_context| solution.set_file_nesting(choice, solution_context)) {
            Ok(())
        } else {
            Err(no_solution())
        }
    }

    /// Opens the drop-down of the button when it `is_open`, or closes it otherwise.
    pub(crate) fn set_file_nesting_list_open(&mut self, is_open: bool, context: &mut Context<'_, Self>) {
        self.file_nesting_list.set_open(is_open);
        context.notify();
    }

    /// Returns the button, which says whether nesting is on and with which set (SETOOL-005, SETOOL-009).
    pub(crate) fn file_nesting_button(&self, app: &App) -> ToolbarButton {
        let choice = self.file_nesting(app);
        let tooltip = if choice.is_on { format!("File nesting: on. Settings: {}", choice.set.label()) } else { "File nesting: off".to_owned() };
        toolbar_button(FILE_NESTING, "file-nesting", tooltip)
            .with_drop_down_menu(FILE_NESTING_LIST, file_nesting_menu(choice.set))
            .drop_down_open(self.file_nesting_list.is_open)
            .recording_bounds(Rc::clone(&self.file_nesting_list.button_bounds))
            .checked(choice.is_on)
    }

    /// Draws the menu of the open list when it is not drawn yet, and takes away the drawn one when the list is closed.
    pub(crate) fn show_file_nesting_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.file_nesting_list.is_open == self.file_nesting_list.popup.is_some() {
            return;
        }
        if let Some((popup, _)) = self.file_nesting_list.popup.take() {
            // The subscription is gone, so that a list opened meanwhile stays open.
            popup.update(context, |menu, menu_context| menu.dismiss(window, menu_context));
            return;
        }
        let Some(bounds) = self.file_nesting_list.button_bounds.get() else {
            // The button is drawn in this frame for the first time: the menu is drawn in the next one.
            if !self.file_nesting_list.has_asked_for_frame {
                self.file_nesting_list.has_asked_for_frame = true;
                context.notify();
            }
            return;
        };
        let rows = file_nesting_menu(self.file_nesting(context).set);
        let popup = context.new(|popup_context| MenuPopup::new(rows, point(bounds.left(), bounds.bottom()), window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => {
                this.file_nesting_list.popup = None;
                this.set_file_nesting_list_open(false, context);
            }
        });
        self.file_nesting_list.popup = Some((popup, subscription));
    }
}

/// Returns the handler of the command `id`, acting on `explorer`, or `None` when it has nothing to do with file nesting.
pub(crate) fn file_nesting_handler(id: CommandId, explorer: Entity<SolutionExplorer>) -> Option<CommandHandler> {
    let handler: CommandHandler = match id {
        FILE_NESTING => Rc::new(move |_, app| explorer.update(app, SolutionExplorer::toggle_file_nesting)),
        FILE_NESTING_LIST | CLOSE_FILE_NESTING_LIST => Rc::new(move |_, app| {
            explorer.update(app, |this, context| this.set_file_nesting_list_open(id == FILE_NESTING_LIST, context));
            Ok(())
        }),
        SELECT_FILE_NESTING_SET => {
            Rc::new(move |arguments, app| explorer.update(app, |this, context| this.select_file_nesting_set(arguments.get("set").unwrap_or_default(), context)))
        }
        _ => return None,
    };
    Some(handler)
}

/// Returns the rows of the drop-down while the set `chosen` is chosen (SENEST-006).
fn file_nesting_menu(chosen: FileNestingSet) -> Vec<MenuItem> {
    let sets = FileNestingSet::ALL.map(|set| {
        let row = MenuCommandRow::new(SELECT_FILE_NESTING_SET).with_argument("set", set.name()).with_label(set.label());
        MenuItem::CommandRow(row.with_check_mark(set == chosen))
    });
    vec![
        MenuItem::CommandRow(MenuCommandRow::new(FILE_NESTING).with_own_label(format!("Active Settings: {}", chosen.label())).informing()),
        MenuItem::Separator,
        MenuItem::Submenu { label: "Standard Settings", items: sets.to_vec() },
        MenuItem::Separator,
        MenuItem::Command(ADD_CUSTOM_FILE_NESTING),
    ]
}
