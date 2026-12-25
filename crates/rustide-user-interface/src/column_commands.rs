//! What a list needs for columns that the user arranges: the setting that it follows (LISTCOL-010), and the commands that do the same as the mouse
//! (LISTCOL-011).

use std::rc::Rc;

use gpui::{App, Entity, Subscription};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{
    ColumnArrangement, ColumnList, ColumnListEvent, CommandDispatcher, CommandHandler, ListRows, Setting, SettingsRegistry, column_arrangement::WIDEST,
};

/// The inputs of the command that moves a column. The command itself refuses a missing one, so that everyone who runs it gets the same message.
const MOVE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "column",
        description: "The id of the column that is moved, as the state of the window lists it. It has to be given.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "before",
        description: "The id of the column that it lands before. It becomes the last one when this is left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The inputs of the command that changes the width of a column.
const WIDTH_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "column",
        description: "The id of the column, as the state of the window lists it. It has to be given.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "width",
        description: "How wide it becomes, in pixels, from 0 to 10000. It never gets narrower than its line can be dragged. It has to be given.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// A list whose columns the user arranges, as [`register_column_commands`] needs to know it.
#[derive(Debug, Clone)]
pub struct ArrangedColumns {
    /// The command that moves a column, with its label.
    pub move_command: (CommandId, &'static str),
    /// The command that changes the width of a column, with its label.
    pub width_command: (CommandId, &'static str),
    /// Where the arrangement is kept. The owner registers it.
    pub setting: Setting<ColumnArrangement>,
    /// The ids of the columns in the list's own order. A list that shows one of several tables has more than one entry, and no id means different columns in
    /// two of them.
    pub tables: &'static [&'static [&'static str]],
    /// Whether the first column stays where it is, as in a list with a strip for groups ([`crate::ColumnList::with_groups`]).
    pub is_first_fixed: bool,
}

impl ArrangedColumns {
    /// Returns the column that the argument `name` gives, with the table that it is in, or `None` when the argument is missing.
    ///
    /// # Errors
    ///
    /// Returns that there is no such column, with the ids of those that there are.
    fn column_in(&self, arguments: &CommandArguments, name: &str) -> Result<Option<(&'static str, &'static [&'static str])>, String> {
        let Some(id) = arguments.get(name) else { return Ok(None) };
        let find = |table: &&'static [&'static str]| table.iter().copied().find(|known| *known == id).map(|known| (known, *table));
        let ids = || self.tables.iter().flat_map(|table| table.iter().copied()).collect::<Vec<_>>().join(", ");
        self.tables.iter().find_map(find).map(Some).ok_or_else(|| format!("There is no column called \"{id}\". There are: {}.", ids()))
    }

    /// Returns the column that the argument `column` gives, with the table that it is in.
    ///
    /// # Errors
    ///
    /// Returns that it is missing, or that there is no such column.
    fn column(&self, arguments: &CommandArguments) -> Result<(&'static str, &'static [&'static str]), String> {
        self.column_in(arguments, "column")?.ok_or_else(|| "The argument column is missing.".to_owned())
    }

    /// Moves a column as `arguments` say.
    ///
    /// # Errors
    ///
    /// Returns why nothing was moved: an argument is missing or names no column, the two columns are in different tables, or the first one stays.
    fn move_column(&self, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let (column, table) = self.column(arguments)?;
        let before = self.column_in(arguments, "before")?;
        if let Some((other, _)) = before.filter(|(other, _)| !table.contains(other)) {
            return Err(format!("\"{column}\" cannot stand before \"{other}\", which is in another table."));
        }
        let before = before.map(|(other, _)| other);
        if let Some(first) = table.first().filter(|first| self.is_first_fixed && (column == **first || before == Some(**first))) {
            return Err(format!("The column \"{first}\" is always the first one."));
        }
        let arrangement = SettingsRegistry::get(app, &self.setting).with_moved(column, before, table);
        SettingsRegistry::set(app, &self.setting, arrangement);
        Ok(())
    }

    /// Changes the width of a column as `arguments` say.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed: an argument is missing or makes no sense, or the widths are locked.
    fn set_width(&self, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let (column, _) = self.column(arguments)?;
        let text = arguments.get("width").ok_or_else(|| "The argument width is missing.".to_owned())?;
        let width = text.parse::<f32>().ok().filter(|width| (0.0..=WIDEST).contains(width));
        let width = width.ok_or_else(|| format!("width must be a number of pixels from 0 to {WIDEST}, not \"{text}\"."))?;
        let mut arrangement = SettingsRegistry::get(app, &self.setting);
        if arrangement.are_widths_locked() {
            return Err("The widths of the columns are locked.".to_owned());
        }
        arrangement.set_width(column, width);
        SettingsRegistry::set(app, &self.setting, arrangement);
        Ok(())
    }
}

/// Arranges the columns of `list` as `setting` says, now and whenever it changes, and keeps in it what the user does with the mouse (LISTCOL-010). This holds
/// for as long as the owner keeps the subscriptions.
pub fn follow_column_setting<Rows: ListRows>(list: &Entity<ColumnList<Rows>>, setting: Setting<ColumnArrangement>, app: &mut App) -> [Subscription; 2] {
    let setting = Rc::new(setting);
    let (followed, arranged) = (Rc::clone(&setting), list.downgrade());
    let arrange = move |arrange_app: &mut App| {
        let arrangement = SettingsRegistry::get(arrange_app, &followed);
        if let Some(shown) = arranged.upgrade() {
            shown.update(arrange_app, |this, context| this.set_arrangement(arrangement, context));
        }
    };
    arrange(app);
    let keeping = app.subscribe(list, move |changed, event: &ColumnListEvent<Rows::Key>, event_app| {
        if !matches!(event, ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved) {
            return;
        }
        if let Some(arrangement) = changed.read(event_app).arrangement().cloned() {
            let kept_in = Rc::clone(&setting);
            event_app.defer(move |later_app| SettingsRegistry::set(later_app, &kept_in, arrangement));
        }
    });
    [app.observe_global::<SettingsRegistry>(arrange), keeping]
}

/// Registers the two commands of `columns`, which change its setting. The list follows the setting, so they work without a window. `on_run` is called before
/// either does its work, for an owner that wants to know that somebody uses the list.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub fn register_column_commands(app: &mut App, columns: ArrangedColumns, on_run: impl Fn(&mut App) + 'static) -> Result<(), CommandError> {
    let ((move_id, move_label), (width_id, width_label)) = (columns.move_command, columns.width_command);
    let (columns, on_run) = (Rc::new(columns), Rc::new(on_run));
    let (moved, on_move) = (Rc::clone(&columns), Rc::clone(&on_run));
    let move_column: CommandHandler = Rc::new(move |arguments, handler_app| {
        on_move(handler_app);
        moved.move_column(arguments, handler_app)
    });
    CommandDispatcher::register(app, Command::new(move_id, move_label).with_parameters(MOVE_PARAMETERS), Some(move_column))?;
    let set_width: CommandHandler = Rc::new(move |arguments, handler_app| {
        on_run(handler_app);
        columns.set_width(arguments, handler_app)
    });
    CommandDispatcher::register(app, Command::new(width_id, width_label).with_parameters(WIDTH_PARAMETERS), Some(set_width))
}
