//! The toolbar of the window (DIAGTOOLS-012), that of the tab Events (DIAGTOOLS-074, DIAGTOOLS-075), and the tabs (DIAGTOOLS-011).

use std::rc::Rc;

use gpui::{App, Pixels, Point, point};
use rustide_user_interface::{ActiveTheme, ToolWindowTab, ToolbarButton, ToolbarButtonBounds, ToolbarItem, ToolbarSearchBox, command_tooltip};

use crate::{
    diagnostic_tools::DiagnosticTools,
    graph_kind::GraphKind,
    open_menu::OpenMenu,
    window_commands::{
        OPEN_FILTER_MENU, OPEN_TOOLS_MENU, RESET_VIEW, SEARCH_EVENTS, SHOW_COUNTERS, SHOW_CPU_USAGE, SHOW_EVENTS, SHOW_MEMORY_USAGE, SHOW_OUTPUT, SHOW_SUMMARY,
        ZOOM_IN, ZOOM_OUT,
    },
};

/// Where the buttons that menus hang from were drawn in the last frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct MenuButtons {
    /// Select Tools.
    tools: ToolbarButtonBounds,
    /// Filter.
    filter: ToolbarButtonBounds,
}

/// The tab in view (DIAGTOOLS-060).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShownTab {
    /// Summary.
    Summary,
    /// Events.
    Events,
}

impl MenuButtons {
    /// Returns where `menu` hangs: the lower left corner of its button. The context menu hangs from none, and no button has a place before it was drawn.
    pub(crate) fn origin(&self, menu: OpenMenu) -> Option<Point<Pixels>> {
        let button = match menu {
            OpenMenu::Tools => &self.tools,
            OpenMenu::Filter => &self.filter,
            OpenMenu::Graphs => return None,
        };
        button.get().map(|bounds| point(bounds.left(), bounds.bottom()))
    }
}

impl ShownTab {
    /// Returns what the window's state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Summary => "summary",
            Self::Events => "events",
        }
    }

    /// Returns the tabs of the window, with this one selected. A tool that the session of `tools` does not have has no tab (DIAGTOOLS-013).
    pub(crate) fn tabs(self, tools: &DiagnosticTools) -> Vec<ToolWindowTab> {
        let mut tabs = vec![
            ToolWindowTab::new(SHOW_SUMMARY, "Summary").selected(self == Self::Summary),
            ToolWindowTab::new(SHOW_EVENTS, "Events").selected(self == Self::Events),
            ToolWindowTab::new(SHOW_COUNTERS, "Counters"),
        ];
        tabs.extend(tools.graphs().filter_map(|graph| match graph {
            GraphKind::Events => None,
            GraphKind::Memory => Some(ToolWindowTab::new(SHOW_MEMORY_USAGE, "Memory Usage")),
            GraphKind::Processor => Some(ToolWindowTab::new(SHOW_CPU_USAGE, "CPU Usage")),
        }));
        tabs
    }
}

/// Returns the toolbar of the window for what `tools` have collected, which has only the menu Select Tools while the collecting is switched off
/// (DIAGTOOLS-006). `open` is the open menu, whose button is drawn as open.
pub(crate) fn window_items(tools: &DiagnosticTools, open: Option<OpenMenu>, buttons: &MenuButtons, app: &App) -> Vec<ToolbarItem> {
    let select_tools = ToolbarButton::new(OPEN_TOOLS_MENU, "gear", command_tooltip(OPEN_TOOLS_MENU, app))
        .with_drop_down_arrow_menu(OpenMenu::Tools.rows(tools, app))
        .drop_down_open(open == Some(OpenMenu::Tools))
        .recording_bounds(Rc::clone(&buttons.tools));
    if tools.is_switched_off() {
        return vec![ToolbarItem::Button(select_tools)];
    }
    let zoom = [(ZOOM_IN, "zoom-in"), (ZOOM_OUT, "zoom-out"), (RESET_VIEW, "reset-view")];
    let output = ToolbarButton::new(SHOW_OUTPUT, "file-with-arrow", command_tooltip(SHOW_OUTPUT, app));
    let mut items = vec![ToolbarItem::Button(select_tools), ToolbarItem::Separator, ToolbarItem::Button(output), ToolbarItem::Separator];
    items.extend(zoom.map(|(command, icon)| ToolbarItem::Button(ToolbarButton::new(command, icon, command_tooltip(command, app)))));
    items
}

/// Returns the toolbar of the tab Events, as [`window_items`] does. `with_field` gives the search box what the user types into.
pub(crate) fn events_items(
    tools: &DiagnosticTools,
    open: Option<OpenMenu>,
    buttons: &MenuButtons,
    with_field: impl FnOnce(ToolbarSearchBox) -> ToolbarSearchBox,
    app: &App,
) -> Vec<ToolbarItem> {
    let filter = ToolbarButton::new(OPEN_FILTER_MENU, "column-filter", command_tooltip(OPEN_FILTER_MENU, app))
        .with_text("Filter")
        .with_drop_down_arrow_menu(OpenMenu::Filter.rows(tools, app))
        .drop_down_open(open == Some(OpenMenu::Filter))
        .recording_bounds(Rc::clone(&buttons.filter));
    let search = ToolbarSearchBox::new(SEARCH_EVENTS, "Filter Events", ActiveTheme::of(app).metrics.diagnostic_search_box_width);
    vec![ToolbarItem::Button(filter), ToolbarItem::SearchBox(with_field(search))]
}
