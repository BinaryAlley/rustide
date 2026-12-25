//! The menus of the Breakpoints window (BREAKPOINT-041, BREAKPOINT-061 to BREAKPOINT-063, BREAKPOINT-068).

use std::collections::HashSet;

use gpui::App;
use rustide_commands::{CommandId, MenuCommandRow, MenuItem};
use rustide_user_interface::{BreakpointId, SettingsRegistry, SortDirection};

use crate::{
    breakpoint_column::{BreakpointColumn, COLUMNS_SETTING},
    breakpoint_commands::SETTINGS,
    breakpoint_target::{CHARACTER, FILE, LINE},
    breakpoints_view::BreakpointsView,
    row_argument::RowArgument,
    window_commands::{
        ADD_TO_GROUP, ADD_TO_NEW_GROUP, DELETE, EDIT_LABELS, EXPORT_SELECTED, GO_TO_DISASSEMBLY, GO_TO_SOURCE, GROUP, NEW_DATA, NEW_FUNCTION, NEW_GROUP,
        SHOW_LATER_COLUMN, SORT, TOGGLE_COLUMN,
    },
};

/// The label of the submenu with the groups.
pub(crate) const GROUP_MENU: &str = "Add to Breakpoint Group";

/// A row of the menu Show Columns.
#[derive(Debug, Clone, Copy)]
enum ColumnRow {
    /// A column that the list has.
    Known(BreakpointColumn),
    /// One that says what Rustide does not know of a breakpoint yet.
    Later(&'static str),
}

/// The rows of the menu Show Columns, in its order.
const COLUMN_ROWS: [ColumnRow; 12] = [
    ColumnRow::Known(BreakpointColumn::Name),
    ColumnRow::Known(BreakpointColumn::Condition),
    ColumnRow::Known(BreakpointColumn::Labels),
    ColumnRow::Known(BreakpointColumn::HitCount),
    ColumnRow::Later("Filter"),
    ColumnRow::Later("When Hit"),
    ColumnRow::Later("Language"),
    ColumnRow::Later("Function"),
    ColumnRow::Known(BreakpointColumn::File),
    ColumnRow::Later("Address"),
    ColumnRow::Later("Data"),
    ColumnRow::Later("Process"),
];

/// Returns the menu of the button New.
pub(crate) fn new_menu() -> Vec<MenuItem> {
    vec![MenuItem::Command(NEW_GROUP), MenuItem::Command(NEW_FUNCTION), MenuItem::Command(NEW_DATA)]
}

/// Returns the menu of the button Show Columns.
pub(crate) fn columns_menu(app: &App) -> Vec<MenuItem> {
    let arrangement = SettingsRegistry::get(app, &COLUMNS_SETTING);
    let row = |row: ColumnRow| match row {
        ColumnRow::Known(column) => {
            let shown = MenuCommandRow::new(TOGGLE_COLUMN).with_argument("column", column.id()).with_label(column.heading());
            MenuItem::CommandRow(shown.with_check_mark(!column.is_hidden(&arrangement)).available_when(column != BreakpointColumn::Name))
        }
        ColumnRow::Later(label) => MenuItem::CommandRow(MenuCommandRow::new(SHOW_LATER_COLUMN).with_label(label)),
    };
    COLUMN_ROWS.map(row).to_vec()
}

/// Returns the menu of the selected rows of `view`.
pub(crate) fn row_menu(view: &BreakpointsView, app: &App) -> Vec<MenuItem> {
    let selected = view.selected_with_members(app);
    let current = view.current_breakpoint(app).and_then(|id| view.service().read(app).get(id));
    let settings = MenuCommandRow::new(SETTINGS).with_label("Settings...").available_when(current.is_some());
    let place = current.map_or_default(RowArgument::arguments_for_breakpoint);
    let settings = [FILE, LINE, CHARACTER]
        .into_iter()
        .filter_map(|name| Some((name, place.get(name)?)))
        .fold(settings, |row, (name, value)| row.with_argument(name, value));
    vec![
        MenuItem::Command(DELETE),
        MenuItem::Separator,
        MenuItem::Command(GO_TO_SOURCE),
        MenuItem::Command(GO_TO_DISASSEMBLY),
        MenuItem::Separator,
        MenuItem::CommandRow(settings),
        MenuItem::Command(EDIT_LABELS),
        MenuItem::Separator,
        MenuItem::Command(EXPORT_SELECTED),
        MenuItem::Separator,
        MenuItem::Submenu { label: "Sort by", items: sort_menu(view) },
        MenuItem::Submenu { label: GROUP_MENU, items: group_menu(view, &selected, MenuCommandRow::new, (ADD_TO_NEW_GROUP, ADD_TO_GROUP), app) },
    ]
}

/// Returns the menu that puts the breakpoints `ids` of `view` into a group with the commands `into_new` and `into`. `row` makes a row for one of them.
pub(crate) fn group_menu(
    view: &BreakpointsView,
    ids: &[BreakpointId],
    row: impl Fn(CommandId) -> MenuCommandRow,
    (into_new, into): (CommandId, CommandId),
    app: &App,
) -> Vec<MenuItem> {
    let wanted: HashSet<BreakpointId> = ids.iter().copied().collect();
    let listed = view.service().read(app).all().iter().filter(|listed| wanted.contains(&listed.id));
    let groups_of: HashSet<Option<&str>> = listed.map(|listed| listed.breakpoint.group.as_deref()).collect();
    let mut rows = vec![MenuItem::CommandRow(row(into_new))];
    let groups = view.groups(app);
    if !groups.is_empty() {
        rows.push(MenuItem::Separator);
    }
    for name in groups {
        let is_in = groups_of.len() == 1 && groups_of.contains(&Some(name));
        rows.push(MenuItem::CommandRow(row(into).with_argument(GROUP, name).with_own_label(name.to_owned()).with_check_mark(is_in)));
    }
    if groups_of.iter().any(Option::is_some) {
        rows.extend([MenuItem::Separator, MenuItem::CommandRow(row(into).with_argument(GROUP, "").with_label("No group"))]);
    }
    rows
}

/// Returns the menu Sort by of `view`.
fn sort_menu(view: &BreakpointsView) -> Vec<MenuItem> {
    let sorting = view.view().sorting;
    let by_column = |column: BreakpointColumn| {
        let row = MenuCommandRow::new(SORT).with_argument("column", column.id()).with_label(column.sort_label());
        MenuItem::CommandRow(row.with_check_mark(sorting.is_some_and(|sorting| sorting.column == column.id())))
    };
    let in_direction = |direction: SortDirection, label: &'static str| {
        let row = MenuCommandRow::new(SORT).with_argument("direction", direction.name()).with_label(label);
        MenuItem::CommandRow(row.with_check_mark(sorting.is_some_and(|sorting| sorting.direction == direction)).available_when(sorting.is_some()))
    };
    let unsorted = MenuCommandRow::new(SORT).with_argument("direction", "none").with_label("Disable sorting").with_check_mark(sorting.is_none());
    let mut rows = vec![MenuItem::CommandRow(unsorted), MenuItem::Separator];
    rows.extend(BreakpointColumn::SORTABLE.map(by_column));
    rows.extend([MenuItem::Separator, in_direction(SortDirection::Up, "Sort Ascending"), in_direction(SortDirection::Down, "Sort Descending")]);
    rows
}
