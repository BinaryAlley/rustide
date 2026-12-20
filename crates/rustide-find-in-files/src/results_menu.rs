//! The context menu of the results (FINDFILES-040).

use gpui::App;
use rustide_commands::{MenuCommandRow, MenuItem};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry};

use crate::{
    find_commands::{NEXT_RESULT, PREVIOUS_RESULT},
    grouping::{GROUP_BY_SETTING, GroupLevel, LIST_VIEW_SETTING},
    result_columns::{COLUMN, COLUMNS, COLUMNS_SETTING, is_hidden},
    window_commands::{COPY, LOCK_COLUMN_WIDTHS, TOGGLE_COLUMN, TOGGLE_GROUPING},
};

/// What the menu calls the column [`COLUMN`], whose heading is shorter.
const COLUMN_LABEL: &str = "Column";

/// Returns the menu as it is now. List View has neither columns nor groups, and there it has Copy only while a result is selected (FINDFILES-074).
pub(crate) fn results_menu(app: &App) -> Vec<MenuItem> {
    let arrangement = SettingsRegistry::get(app, &COLUMNS_SETTING);
    let is_list_view = SettingsRegistry::get(app, &LIST_VIEW_SETTING);
    let lock = MenuItem::CommandRow(MenuCommandRow::new(LOCK_COLUMN_WIDTHS).with_check_mark(arrangement.are_widths_locked()));
    let of_the_list = if is_list_view {
        vec![lock]
    } else {
        let column = |(id, heading): (&'static str, &'static str)| {
            let label = if id == COLUMN { COLUMN_LABEL } else { heading };
            MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_COLUMN).with_argument("column", id).with_label(label).with_check_mark(!is_hidden(&arrangement, id)))
        };
        vec![
            MenuItem::Submenu { label: "Show Columns", items: COLUMNS.map(column).to_vec() },
            MenuItem::Submenu { label: "Grouping", items: grouping_rows(app) },
            lock,
        ]
    };
    let has_copy = !is_list_view || CommandDispatcher::is_enabled(app, COPY);
    let copy = has_copy.then_some(MenuItem::Command(COPY)).into_iter().collect();
    let steps = vec![
        MenuItem::CommandRow(MenuCommandRow::new(PREVIOUS_RESULT).with_label("Go To Previous Location")),
        MenuItem::CommandRow(MenuCommandRow::new(NEXT_RESULT).with_label("Go To Next Location")),
    ];
    let groups: Vec<Vec<MenuItem>> = [of_the_list, copy, steps].into_iter().filter(|group| !group.is_empty()).collect();
    groups.join(&MenuItem::Separator)
}

/// Returns a row for each level of the groups: first those that are on, from the outermost to the innermost, and then the others (FINDFILES-088).
fn grouping_rows(app: &App) -> Vec<MenuItem> {
    let chosen = SettingsRegistry::get(app, &GROUP_BY_SETTING);
    let others = GroupLevel::ALL.into_iter().filter(|level| !chosen.has(*level));
    let row = |level: GroupLevel| {
        let row = MenuCommandRow::new(TOGGLE_GROUPING).with_argument("level", level.name()).with_label(level.label());
        MenuItem::CommandRow(row.with_check_mark(chosen.has(level)))
    };
    chosen.levels().chain(others).map(row).collect()
}
