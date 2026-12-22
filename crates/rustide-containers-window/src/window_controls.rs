//! The tabs, the toolbars and the context menus of the Containers window (CONTAINERS-004, CONTAINERS-005, CONTAINERS-050 to CONTAINERS-053, CONTAINERS-081).

use rustide_commands::MenuItem;
use rustide_user_interface::{ToolWindowTab, ToolbarButton, ToolbarItem};

use crate::{
    detail_tab::DetailTab,
    list_tab::ListTab,
    window_commands::{
        ATTACH_TO_PROCESS, CLEAR_LOGS, COLLAPSE_ALL, COPY_FULL_TAG, OPEN_TERMINAL, PRUNE, PRUNE_IMAGES, PULL_IMAGE, REFRESH, REFRESH_LOGS, REMOVE,
        REMOVE_IMAGE, RUN_IMAGE, RUN_IMAGE_INTERACTIVE, SHOW_ALL_CONTAINERS, SHOW_ONLY_SOLUTION_CONTAINERS, START, STOP, TAG_IMAGE, TOGGLE_LOG_STREAM,
    },
};

/// Returns the tabs of the two lists, with that of `selected` selected.
pub(crate) fn list_tabs(selected: ListTab) -> Vec<ToolWindowTab> {
    ListTab::ALL.iter().map(|tab| ToolWindowTab::new(tab.command(), tab.label()).selected(*tab == selected)).collect()
}

/// Returns the detail tabs of the list `list`, with `selected` selected.
pub(crate) fn detail_tabs(list: ListTab, selected: DetailTab) -> Vec<ToolWindowTab> {
    DetailTab::of(list).iter().map(|tab| ToolWindowTab::new(tab.command(), tab.label()).selected(*tab == selected)).collect()
}

/// Returns the choices of the filter of containers (CONTAINERS-050). Only the first one is built, and it is always in force.
pub(crate) fn filter_rows() -> Vec<MenuItem> {
    vec![MenuItem::Command(SHOW_ALL_CONTAINERS), MenuItem::Command(SHOW_ONLY_SOLUTION_CONTAINERS)]
}

/// Returns the toolbar of the list `list`, left to right (CONTAINERS-050, CONTAINERS-051).
pub(crate) fn list_toolbar(list: ListTab) -> Vec<ToolbarItem> {
    let button = |button: ToolbarButton| ToolbarItem::Button(button);
    match list {
        ListTab::Containers => vec![
            button(ToolbarButton::new(START, "start", "Start")),
            button(ToolbarButton::new(STOP, "cancel-build", "Stop")),
            button(ToolbarButton::new(OPEN_TERMINAL, "terminal", "Open Terminal Window")),
            button(ToolbarButton::new(ATTACH_TO_PROCESS, "attach-to-process", "Attach to Process")),
            button(ToolbarButton::new(REMOVE, "remove", "Remove")),
            ToolbarItem::Separator,
            // The other choice of the list is not built, so the part that opens the list is drawn as not implemented.
            button(
                ToolbarButton::new(SHOW_ALL_CONTAINERS, "column-filter", "Show All Containers")
                    .with_drop_down_menu(SHOW_ONLY_SOLUTION_CONTAINERS, filter_rows()),
            ),
            button(ToolbarButton::new(REFRESH, "refresh", "Refresh")),
            button(ToolbarButton::new(PRUNE, "prune", "Prune")),
            button(ToolbarButton::new(COLLAPSE_ALL, "collapse-all", "Collapse All")),
        ],
        ListTab::Images => vec![
            button(ToolbarButton::new(RUN_IMAGE, "start", "Run")),
            button(ToolbarButton::new(RUN_IMAGE_INTERACTIVE, "run-interactive", "Run Interactive")),
            button(ToolbarButton::new(PULL_IMAGE, "pull", "Pull")),
            button(ToolbarButton::new(TAG_IMAGE, "tag", "Tag")),
            button(ToolbarButton::new(COPY_FULL_TAG, "copy", "Copy Full Tag")),
            button(ToolbarButton::new(REMOVE_IMAGE, "remove", "Remove")),
            ToolbarItem::Separator,
            button(ToolbarButton::new(REFRESH, "refresh", "Refresh")),
            button(ToolbarButton::new(PRUNE_IMAGES, "prune", "Prune")),
        ],
    }
}

/// Returns the toolbar of the Logs tab (CONTAINERS-081).
pub(crate) fn logs_toolbar() -> Vec<ToolbarItem> {
    vec![
        ToolbarItem::Button(ToolbarButton::new(CLEAR_LOGS, "clear-output", "Clear")),
        ToolbarItem::Button(ToolbarButton::new(REFRESH_LOGS, "refresh", "Refresh")),
        ToolbarItem::Button(ToolbarButton::new(TOGGLE_LOG_STREAM, "start", "Stream").with_text("Stream")),
    ]
}

/// Returns the context menu of a container or of an image, whichever `list` has (CONTAINERS-053).
pub(crate) fn context_menu(list: ListTab) -> Vec<MenuItem> {
    match list {
        ListTab::Containers => [START, STOP, OPEN_TERMINAL, ATTACH_TO_PROCESS, REMOVE].map(MenuItem::Command).to_vec(),
        ListTab::Images => [COPY_FULL_TAG, REMOVE_IMAGE].map(MenuItem::Command).to_vec(),
    }
}
