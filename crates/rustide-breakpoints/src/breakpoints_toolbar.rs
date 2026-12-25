//! The toolbar of the Breakpoints window (BREAKPOINT-041).

use std::rc::Rc;

use gpui::{App, Pixels, Point, point};
use rustide_commands::CommandId;
use rustide_user_interface::{ActiveTheme, ToolbarButton, ToolbarButtonBounds, ToolbarItem, ToolbarSearchBox, command_tooltip};

use crate::{
    breakpoints_view::BreakpointsView,
    open_menu::OpenMenu,
    window_commands::{
        DELETE, DELETE_SHOWN, DISABLE_SHOWN, ENABLE_SHOWN, EXPORT_SHOWN, GO_TO_DISASSEMBLY, GO_TO_SOURCE, IMPORT, OPEN_COLUMNS_MENU, OPEN_NEW_MENU, REDO,
        SEARCH, UNDO,
    },
};

/// Where the buttons are that open menus.
#[derive(Debug, Clone, Default)]
pub(crate) struct MenuButtons {
    /// The button New.
    new: ToolbarButtonBounds,
    /// The button Show Columns.
    columns: ToolbarButtonBounds,
}

impl MenuButtons {
    /// Returns where the menu `menu` hangs: the lower left corner of its button, once that was drawn.
    pub(crate) fn origin(&self, menu: OpenMenu) -> Option<Point<Pixels>> {
        self.of(menu).get().map(|bounds| point(bounds.left(), bounds.bottom()))
    }

    /// Returns where the button of `menu` is.
    const fn of(&self, menu: OpenMenu) -> &ToolbarButtonBounds {
        match menu {
            OpenMenu::New => &self.new,
            OpenMenu::Columns => &self.columns,
        }
    }
}

/// Returns the controls of the toolbar of `view`, left to right. `prepare` gives the search box the field that is typed into in a window.
pub(crate) fn toolbar_items(
    view: &BreakpointsView,
    buttons: &MenuButtons,
    prepare: impl FnOnce(ToolbarSearchBox) -> ToolbarSearchBox,
    app: &App,
) -> Vec<ToolbarItem> {
    let button = |command: CommandId, icon: &'static str| ToolbarItem::Button(ToolbarButton::new(command, icon, command_tooltip(command, app)));
    let menu_button = |command: CommandId, text: &'static str, menu: OpenMenu| {
        let plain = ToolbarButton::without_icon(command, text, command_tooltip(command, app));
        let with_menu = plain.with_drop_down_arrow_menu(menu.rows(app)).drop_down_open(view.open_menu() == Some(menu));
        ToolbarItem::Button(with_menu.recording_bounds(Rc::clone(buttons.of(menu))))
    };
    // Enable All takes the place of Disable All when all that are shown are off.
    let switch = if view.has_found(app) && !view.has_enabled(app) { ENABLE_SHOWN } else { DISABLE_SHOWN };
    let width = ActiveTheme::of(app).metrics.breakpoints_search_box_width;
    vec![
        menu_button(OPEN_NEW_MENU, "New", OpenMenu::New),
        ToolbarItem::Separator,
        button(DELETE, "delete-breakpoint"),
        ToolbarItem::Separator,
        button(DELETE_SHOWN, "delete-all-breakpoints"),
        button(switch, "disable-all-breakpoints"),
        ToolbarItem::Separator,
        button(UNDO, "undo"),
        button(REDO, "redo"),
        ToolbarItem::Separator,
        button(GO_TO_SOURCE, "go-to-source-code"),
        button(GO_TO_DISASSEMBLY, "go-to-disassembly"),
        ToolbarItem::Separator,
        menu_button(OPEN_COLUMNS_MENU, "Show Columns", OpenMenu::Columns),
        ToolbarItem::Separator,
        button(EXPORT_SHOWN, "export-breakpoint"),
        button(IMPORT, "import-breakpoints"),
        ToolbarItem::SearchBox(prepare(ToolbarSearchBox::new(SEARCH, "Search (Ctrl+E)", width))),
    ]
}
