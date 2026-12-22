//! The toolbar of the Task List (TASKLIST-002).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ToolbarButton, ToolbarDropDownBox, ToolbarItem, ToolbarSearchBox};

use crate::{
    task_list_service::TaskListService,
    window_commands::{CLEAR_ALL_FILTERS, SEARCH, SET_SCOPE},
};

/// Returns the toolbar's controls, left to right, for the list of `service`. `prepare` gives the box of the scope and the search box what they do when they
/// are used in a window.
pub(crate) fn toolbar_items(
    service: &TaskListService,
    metrics: &ThemeMetrics,
    prepare: impl FnOnce(ToolbarDropDownBox, ToolbarSearchBox) -> (ToolbarDropDownBox, ToolbarSearchBox),
) -> Vec<ToolbarItem> {
    let plain_scope_box = ToolbarDropDownBox::new(SET_SCOPE, service.scope().label(), "Scope of the list", metrics.task_list_scope_box_width);
    let plain_search_box = ToolbarSearchBox::new(SEARCH, "Search Task List", metrics.task_list_search_box_width);
    let (scope_box, search_box) = prepare(plain_scope_box, plain_search_box);
    let clear = ToolbarButton::new(CLEAR_ALL_FILTERS, "clear-all-filters", "Clear All Filters")
        .with_disabled_icon("clear-all-filters-disabled")
        .checked(service.has_filters_to_clear());
    vec![ToolbarItem::DropDownBox(scope_box), ToolbarItem::Separator, ToolbarItem::Button(clear), ToolbarItem::SearchBox(search_box)]
}
