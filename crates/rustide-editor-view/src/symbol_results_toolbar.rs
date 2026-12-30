//! The toolbar and the context menu of the Find Symbol Results window (GODEF-016, FINDREF-017, FINDREF-020).

use gpui::App;
use rustide_commands::{MenuCommandRow, MenuItem};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{SettingsRegistry, ToolWindowId, ToolbarButton, ToolbarDropDownBox, ToolbarItem, ToolbarSearchBox};

use crate::{
    symbol_result_grouping::{GROUPING_CHOICES, SymbolResultGrouping},
    symbol_results::{SearchedRelation, SymbolResults},
    symbol_results_columns::{COLUMN, COLUMNS, COLUMNS_SETTING, KIND},
    symbol_results_commands::{
        CLEAR_ALL_FILTERS, COLLAPSE_ALL, COPY, GROUP_BY, GROUP_BY_OTHER_PARTS, KEEP_RESULTS, LIST_VIEW, LOCK_COLUMN_WIDTHS, NEXT_LOCATION, PREVIOUS_LOCATION,
        REFRESH, SCOPE, SEARCH, TOGGLE_COLUMN,
    },
};

/// What the menu calls the column [`COLUMN`], whose heading is shorter.
const COLUMN_LABEL: &str = "Column";

/// Returns the toolbar's controls for the window `tool_window` with the results `set`, left to right, in the order and the places of the capture. They say what
/// can be done with these results, also while another window was used last. `prepare` gives the box of the scope, the one that groups and the one that searches
/// what they do when they are used.
pub(crate) fn toolbar_items(
    (set, tool_window): (&SymbolResults, ToolWindowId),
    metrics: &ThemeMetrics,
    prepare: impl FnOnce([ToolbarDropDownBox; 2], ToolbarSearchBox) -> ([ToolbarDropDownBox; 2], ToolbarSearchBox),
) -> Vec<ToolbarItem> {
    let scope_box = ToolbarDropDownBox::new(SCOPE, set.scope().label(), "Scope of the results", metrics.find_results_filter_box_width);
    let group_box = ToolbarDropDownBox::new(GROUP_BY, set.grouping().label(), "Group by", metrics.find_results_group_box_width)
        .with_label("Group by:", "symbol-results-group-by");
    let plain_search_box = ToolbarSearchBox::new(SEARCH, "Search Find All References", metrics.symbol_results_search_box_width);
    let ([scopes, groups], search_box) = prepare([scope_box, group_box], plain_search_box);
    let items = [
        ToolbarItem::DropDownBox(scopes),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(COPY, "copy", "Copy (Ctrl+C)")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(PREVIOUS_LOCATION, "previous-message", "Previous Location (Shift+F8)")),
        ToolbarItem::Button(ToolbarButton::new(NEXT_LOCATION, "next-message", "Next Location (F8)")),
        ToolbarItem::Separator,
        ToolbarItem::Button(
            ToolbarButton::new(CLEAR_ALL_FILTERS, "clear-all-filters", "Clear All Filters")
                .with_disabled_icon("clear-all-filters-disabled")
                // The product shows it pressed while no filter is set too.
                .checked(true),
        ),
        ToolbarItem::Separator,
        ToolbarItem::DropDownBox(groups),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(KEEP_RESULTS, "status-padlock", "Keep Results").with_text("Keep Results").checked(set.is_kept)),
        ToolbarItem::Button(ToolbarButton::new(LIST_VIEW, "list-view", "List View").with_text("List View").checked(set.is_list_view())),
        ToolbarItem::SearchBox(search_box),
    ];
    items.into_iter().map(|item| item.of_tool_window(tool_window)).collect()
}

/// Returns the groupings that can be chosen for `set`, each with its label, or `None` for one that is not implemented yet. Implementations have no definitions
/// (FINDREF-017).
pub(crate) fn offered_groupings(set: &SymbolResults) -> Vec<(&'static str, Option<SymbolResultGrouping>)> {
    let fits = |grouping: Option<SymbolResultGrouping>| match set.searched() {
        SearchedRelation::References => true,
        SearchedRelation::Implementations => grouping.is_some_and(SymbolResultGrouping::is_without_definitions),
    };
    GROUPING_CHOICES.into_iter().filter(|(_, grouping)| fits(*grouping)).collect()
}

/// Returns the context menu of the list as it is now for `set` (FINDREF-020). The list view has neither columns nor groups.
pub(crate) fn results_menu(set: &SymbolResults, app: &App) -> Vec<MenuItem> {
    let arrangement = SettingsRegistry::get(app, &COLUMNS_SETTING);
    let mut items = Vec::new();
    if !set.is_list_view() && !set.is_by_file() {
        let has_column = |id: &str| id != KIND || set.searched() == SearchedRelation::References;
        let column = |(id, heading): (&'static str, &'static str)| {
            let label = if id == COLUMN { COLUMN_LABEL } else { heading };
            let row = MenuCommandRow::new(TOGGLE_COLUMN).with_argument("column", id).with_label(label);
            MenuItem::CommandRow(row.with_check_mark(!arrangement.is_hidden(id)))
        };
        let grouping = |(label, grouping): (&'static str, Option<SymbolResultGrouping>)| {
            MenuItem::CommandRow(match grouping {
                Some(known) => {
                    let row = MenuCommandRow::new(GROUP_BY).with_argument("grouping", known.name()).with_label(label);
                    row.with_check_mark(known == set.grouping())
                }
                None => MenuCommandRow::new(GROUP_BY_OTHER_PARTS).with_label(label),
            })
        };
        items.push(MenuItem::Submenu { label: "Show Columns", items: COLUMNS.into_iter().filter(|(id, _)| has_column(id)).map(column).collect() });
        items.push(MenuItem::Submenu { label: "Grouping", items: offered_groupings(set).into_iter().map(grouping).collect() });
    }
    if set.is_by_file() {
        items.extend([MenuItem::Command(COLLAPSE_ALL), MenuItem::Command(REFRESH), MenuItem::Separator]);
    } else {
        let lock = MenuCommandRow::new(LOCK_COLUMN_WIDTHS).with_check_mark(arrangement.are_widths_locked());
        items.extend([MenuItem::CommandRow(lock), MenuItem::Separator]);
    }
    items.extend([
        MenuItem::Command(COPY),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(PREVIOUS_LOCATION).with_label("Go To Previous Location")),
        MenuItem::CommandRow(MenuCommandRow::new(NEXT_LOCATION).with_label("Go To Next Location")),
    ]);
    items
}
