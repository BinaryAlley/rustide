//! The toolbar of the Test Explorer (TESTEXP-002) and the buttons at the top of its details (TESTEXP-050).

use std::rc::Rc;

use gpui::{App, Pixels, Point, point};
use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ToolbarButton, ToolbarButtonBounds, ToolbarItem, ToolbarSearchBox, command_tooltip};

use crate::{
    open_menu::OpenMenu,
    test_commands::{
        CANCEL, CLEAR_ALL_FILTERS, COLLAPSE_ALL, DEBUG, EXPAND_ALL, GROUP_BY, OPEN_OPTIONS_MENU, OPEN_PLAYLIST_MENU, OPEN_RUN_MENU, REPEAT_LAST_RUN, RUN,
        RUN_ALL_IN_VIEW, RUN_FAILED, SEARCH,
    },
};

/// Where the buttons that menus hang from were drawn in the last frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct MenuButtons {
    /// The Run button.
    run: ToolbarButtonBounds,
    /// The Open Playlist File button.
    playlist: ToolbarButtonBounds,
    /// The Options button.
    options: ToolbarButtonBounds,
}

impl MenuButtons {
    /// Returns where the menu `menu` hangs: the lower left corner of its button. A context menu hangs from none, and before the window was drawn no button
    /// has a place.
    pub(crate) fn origin(&self, menu: OpenMenu) -> Option<Point<Pixels>> {
        let button = match menu {
            OpenMenu::Run => &self.run,
            OpenMenu::Playlist => &self.playlist,
            OpenMenu::Options => &self.options,
            OpenMenu::Context { .. } => return None,
        };
        button.get().map(|bounds| point(bounds.left(), bounds.bottom()))
    }
}

/// Returns a button of the toolbar that runs `command`, whose tooltip is the command's name with its shortcut.
fn button(command: CommandId, icon: &'static str, app: &App) -> ToolbarButton {
    ToolbarButton::new(command, icon, command_tooltip(command, app))
}

/// Returns the controls that stand before the counters, left to right. `open` is the open menu, whose button is drawn as open. While the tests of a run
/// are found and run, `is_cancel_shown` says so, and the first button is Cancel (TESTEXP-003).
pub(crate) fn run_items((open, is_cancel_shown): (Option<OpenMenu>, bool), buttons: &MenuButtons, app: &App) -> Vec<ToolbarItem> {
    let run = button(RUN, "run-tests", app)
        .with_drop_down_menu(OPEN_RUN_MENU, OpenMenu::Run.rows())
        .drop_down_open(open == Some(OpenMenu::Run))
        .recording_bounds(Rc::clone(&buttons.run));
    let first = if is_cancel_shown { button(CANCEL, "cancel-build", app) } else { button(RUN_ALL_IN_VIEW, "run-all-tests-in-view", app) };
    vec![
        ToolbarItem::Button(first),
        ToolbarItem::Button(run),
        ToolbarItem::Button(button(REPEAT_LAST_RUN, "repeat-last-run", app)),
        ToolbarItem::Button(button(RUN_FAILED, "run-failed-tests", app)),
        ToolbarItem::Separator,
        ToolbarItem::Button(button(CLEAR_ALL_FILTERS, "clear-all-filters", app).with_disabled_icon("clear-all-filters-disabled")),
        ToolbarItem::Separator,
    ]
}

/// Returns the controls that stand after the counters, left to right, with the search box as wide as `metrics` say.
pub(crate) fn view_items(open: Option<OpenMenu>, buttons: &MenuButtons, metrics: &ThemeMetrics, app: &App) -> Vec<ToolbarItem> {
    let playlist = ToolbarButton::new(OPEN_PLAYLIST_MENU, "open-playlist-file", "Open Playlist File")
        .with_drop_down_arrow_menu(OpenMenu::Playlist.rows())
        .drop_down_open(open == Some(OpenMenu::Playlist))
        .recording_bounds(Rc::clone(&buttons.playlist));
    let options = ToolbarButton::new(OPEN_OPTIONS_MENU, "gear", "Options")
        .with_drop_down_arrow_menu(OpenMenu::Options.rows())
        .drop_down_open(open == Some(OpenMenu::Options))
        .recording_bounds(Rc::clone(&buttons.options));
    vec![
        ToolbarItem::Separator,
        ToolbarItem::Button(playlist),
        ToolbarItem::Button(button(GROUP_BY, "group-by", app)),
        ToolbarItem::Button(button(EXPAND_ALL, "expand-all-groups", app)),
        ToolbarItem::Button(button(COLLAPSE_ALL, "collapse-all-groups", app)),
        ToolbarItem::Button(options),
        ToolbarItem::SearchBox(ToolbarSearchBox::new(SEARCH, "Search (Ctrl+I)", metrics.test_explorer_search_box_width)),
    ]
}

/// Returns the buttons at the top of the details: Run and Debug for the selected rows, each with its name, and a line between them.
pub(crate) fn details_items(app: &App) -> Vec<ToolbarItem> {
    vec![
        ToolbarItem::Button(button(RUN, "run-tests", app).with_text("Run")),
        ToolbarItem::Separator,
        ToolbarItem::Button(button(DEBUG, "debug-tests", app).with_text("Debug")),
    ]
}
