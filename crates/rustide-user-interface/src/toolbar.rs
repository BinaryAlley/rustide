//! Toolbar buttons and separators (SETOOL-001 to SETOOL-005, MAINWIN-012), marked while their commands are not
//! implemented (NOTDONE-003).

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Entity, InteractiveElement as _, IntoElement, MouseExitEvent, MouseMoveEvent, ParentElement as _, Pixels,
    RenderOnce, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId, MenuItem};
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{ActiveTheme, CommandDispatcher, TooltipView, icon, menu_rows_state, to_color};

/// The width the drop-down arrow of a button takes.
const DROP_DOWN_WIDTH: f32 = 8.0;

/// The opacity of a disabled button's icon when it has no disabled icon of its own, as for a dimmed menu row's icon.
const DISABLED_ICON_OPACITY: f32 = 0.35;

/// Where a toolbar button records the bounds it was drawn at, so that the list its drop-down part opens can hang from it
/// (MAINWIN-041) and its tooltip opens below it (MAINWIN-042).
pub type ToolbarButtonBounds = Rc<Cell<Option<Bounds<Pixels>>>>;

/// An icon button of a toolbar that runs a command.
///
/// A button whose command is disabled right now ([`CommandDispatcher::is_enabled`]) shows its disabled icon, or its icon
/// dimmed, and does not react to the pointer (MAINWIN-043, NAVHIST-003). A split button has a drop-down part, after a
/// divider, that runs a second command, such as opening a list; under the pointer both parts take the hover fill and
/// one border, with the divider between them, and while the list is open the button takes the open style
/// (MAINWIN-040, MAINWIN-041).
#[derive(Debug, Clone, IntoElement)]
pub struct ToolbarButton {
    /// The command the button runs.
    command: CommandId,
    /// The icon's name.
    icon: &'static str,
    /// The icon's name while the command is disabled, if it has one of its own.
    disabled_icon: Option<&'static str>,
    /// The tooltip text.
    tooltip: SharedString,
    /// The drop-down arrow or part the button has, if any.
    drop_down: DropDown,
    /// The rows of the menu the drop-down part opens; `None` when it opens another kind of list, or there is none.
    drop_down_rows: Option<Vec<MenuItem>>,
    /// Whether the list the drop-down part opens is open.
    is_drop_down_open: bool,
    /// Whether the button is as tall as the main window's toolbar row rather than a tool window toolbar's button.
    is_row_height: bool,
    /// Where the button records its bounds when drawn.
    bounds: Option<ToolbarButtonBounds>,
    /// Whether the button is drawn in its checked state.
    is_checked: bool,
}

impl ToolbarButton {
    /// Creates a button with the icon `icon` that runs `command`, with the tooltip `tooltip`.
    pub fn new(command: CommandId, icon: &'static str, tooltip: impl Into<SharedString>) -> Self {
        Self {
            command,
            icon,
            disabled_icon: None,
            tooltip: tooltip.into(),
            drop_down: DropDown::None,
            drop_down_rows: None,
            is_drop_down_open: false,
            is_row_height: false,
            bounds: None,
            is_checked: false,
        }
    }

    /// Returns the button with a drop-down arrow after its icon.
    #[must_use]
    pub const fn with_drop_down(mut self) -> Self {
        self.drop_down = DropDown::Arrow;
        self
    }

    /// Returns the button as a split button whose drop-down part runs `command` (MAINWIN-040).
    #[must_use]
    pub const fn with_drop_down_command(mut self, command: CommandId) -> Self {
        self.drop_down = DropDown::Split(command);
        self
    }

    /// Returns the button as a split button whose drop-down part runs `command`, which opens a menu of `rows`
    /// (MAINWIN-041). The toolbar's state lists the rows.
    #[must_use]
    pub fn with_drop_down_menu(mut self, command: CommandId, rows: Vec<MenuItem>) -> Self {
        self.drop_down_rows = Some(rows);
        self.with_drop_down_command(command)
    }

    /// Returns the button showing the icon `icon` while its command is disabled.
    #[must_use]
    pub const fn with_disabled_icon(mut self, icon: &'static str) -> Self {
        self.disabled_icon = Some(icon);
        self
    }

    /// Returns the button as tall as the main window's toolbar row (MAINWIN-040, MAINWIN-043).
    #[must_use]
    pub const fn with_row_height(mut self) -> Self {
        self.is_row_height = true;
        self
    }

    /// Returns the button drawn with the list of its drop-down part open, or closed (MAINWIN-041).
    #[must_use]
    pub const fn drop_down_open(mut self, is_open: bool) -> Self {
        self.is_drop_down_open = is_open;
        self
    }

    /// Returns the button recording the bounds it is drawn at in `bounds`.
    #[must_use]
    pub fn recording_bounds(mut self, bounds: ToolbarButtonBounds) -> Self {
        self.bounds = Some(bounds);
        self
    }

    /// Returns the button drawn in its checked state.
    #[must_use]
    pub const fn checked(mut self, is_checked: bool) -> Self {
        self.is_checked = is_checked;
        self
    }

    /// Returns the drop-down command of a split button.
    pub const fn drop_down_command(&self) -> Option<CommandId> {
        match self.drop_down {
            DropDown::Split(command) => Some(command),
            DropDown::None | DropDown::Arrow => None,
        }
    }

    /// Returns the button as state: its command, its tooltip, whether its command is implemented and enabled, and the menu its
    /// drop-down part opens, if it opens one.
    fn state(&self, app: &App) -> Value {
        let mut state = json!({
            "kind": "button",
            "command": self.command.as_str(),
            "tooltip": self.tooltip.as_ref(),
            "isImplemented": CommandDispatcher::is_implemented(app, self.command),
            "isEnabled": CommandDispatcher::is_enabled(app, self.command),
        });
        if let (Some(command), Some(rows), Some(fields)) = (self.drop_down_command(), &self.drop_down_rows, state.as_object_mut()) {
            let drop_down = json!({ "command": command.as_str(), "isOpen": self.is_drop_down_open, "rows": menu_rows_state(rows, app) });
            fields.insert("dropDown".to_owned(), drop_down);
        }
        state
    }

    /// Returns the icon, the disabled one or the dimmed one when `is_enabled` is false, under the not-implemented wash
    /// when the command is not implemented (NOTDONE-003).
    fn render_glyph(&self, is_enabled: bool, theme: &Theme, window: &Window, app: &App) -> Div {
        let glyph = match (is_enabled, self.disabled_icon) {
            (true, _) => icon(self.icon, window),
            (false, Some(disabled)) => icon(disabled, window),
            (false, None) => icon(self.icon, window).opacity(DISABLED_ICON_OPACITY),
        };
        let mut content = div().relative().flex().flex_row().items_center().child(glyph);
        if self.drop_down == DropDown::Arrow {
            content = content
                .child(div().w(px(DROP_DOWN_WIDTH)).h_full().flex().items_center().justify_center().overflow_hidden().child(icon("dropdown-arrow", window)));
        }
        self.with_not_implemented_wash(content, theme, app)
    }

    /// Returns `content`, under the not-implemented wash when the button's command is not implemented (NOTDONE-003).
    fn with_not_implemented_wash(&self, content: Div, theme: &Theme, app: &App) -> Div {
        if CommandDispatcher::is_implemented(app, self.command) {
            return content;
        }
        content.child(div().absolute().inset_0().bg(to_color(theme.colors.not_implemented_icon_wash)))
    }

    /// Returns the drop-down part of a split button that runs `command`: a divider, shown while the pointer is over the
    /// button of `group` unless the list is open, then the arrow, marked like the glyph (MAINWIN-040, NOTDONE-003).
    fn render_drop_down_part(&self, command: CommandId, group: &SharedString, theme: &Theme, window: &Window, app: &App) -> AnyElement {
        let is_enabled = CommandDispatcher::is_enabled(app, self.command);
        let divider_color = to_color(theme.colors.toolbar_split_button_divider);
        let mut divider = div().w(px(1.0)).h_full();
        if is_enabled && !self.is_drop_down_open {
            divider = divider.group_hover(group.clone(), move |style| style.bg(divider_color));
        }
        let arrow =
            div().relative().flex().w_full().items_center().justify_center().overflow_hidden().child(icon("dropdown-arrow", window).opacity(if is_enabled {
                1.0
            } else {
                DISABLED_ICON_OPACITY
            }));
        let mut part = div()
            .id(ElementId::Name(format!("{command}-drop-down").into()))
            .debug_selector(move || format!("{command}-drop-down"))
            .w(px(theme.metrics.toolbar_drop_down_width.get()))
            .h_full()
            .flex()
            .items_center()
            .child(self.with_not_implemented_wash(arrow, theme, app));
        if is_enabled {
            part = part.on_click(move |_, _, click_app| {
                let outcome = CommandDispatcher::run(command, &CommandArguments::default(), click_app);
                tracing::debug!(%command, ?outcome, "toolbar drop-down clicked");
            });
        }
        div().flex().flex_row().h_full().py(px(1.0)).child(divider).child(part).into_any_element()
    }
}

impl RenderOnce for ToolbarButton {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let colors = &theme.colors;
        let command = self.command;
        let is_enabled = CommandDispatcher::is_enabled(app, command);
        let height = if self.is_row_height { theme.metrics.toolbar_row_height.get() } else { theme.metrics.toolbar_button_width.get() };
        let group = SharedString::from(format!("toolbar-button-{command}"));
        let mut glyph_part = div().id(ElementId::Name(command.as_str().into())).h_full().flex().items_center().justify_center();
        glyph_part = if self.drop_down_command().is_some() { glyph_part.w(px(theme.metrics.toolbar_button_width.get())) } else { glyph_part.px(px(2.0)) };
        glyph_part = glyph_part.child(self.render_glyph(is_enabled, &theme, window, app));
        if is_enabled {
            glyph_part = glyph_part.on_click(move |_, _, click_app| {
                let outcome = CommandDispatcher::run(command, &CommandArguments::default(), click_app);
                tracing::debug!(%command, ?outcome, "toolbar button clicked");
            });
        }
        let memory = window.use_keyed_state(format!("{command}-memory"), app, |_, _| ToolbarButtonMemory::default());
        let bounds = self.bounds.as_ref().map_or_else(|| Rc::clone(&memory.read(app).bounds), Rc::clone);
        let pressed = memory.clone();
        let mut button: Stateful<Div> = div()
            .id(ElementId::Name(format!("{command}-button").into()))
            .debug_selector(move || format!("{command}-button"))
            .group(group.clone())
            .capture_any_mouse_down(move |_, _, press_app| ToolbarButtonMemory::set_pressed(&pressed, true, press_app))
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .h(px(height))
            .border_1()
            .border_color(transparent_black())
            .child(glyph_part);
        if let Some(drop_down_command) = self.drop_down_command() {
            button = button.child(self.render_drop_down_part(drop_down_command, &group, &theme, window, app));
        }
        if self.is_drop_down_open {
            button = button.bg(to_color(colors.menu_fill)).border_color(to_color(colors.highlight_border)).border_b_0();
        } else {
            // The tooltip would cover the open list, and a press takes it away (MAINWIN-042).
            if !memory.read(app).is_pressed {
                button = button.tooltip(TooltipView::builder_below(self.tooltip.clone(), Rc::clone(&bounds)));
            }
            if is_enabled {
                button = button.hover(|style| style.bg(to_color(colors.highlight_fill)).border_color(to_color(colors.highlight_border)));
            }
        }
        if self.is_checked {
            button = button.bg(to_color(colors.toolbar_checked_fill)).border_color(to_color(colors.accent));
        }
        button.child(ToolbarButtonMemory::render_recorder(memory, bounds))
    }
}

/// What a toolbar button remembers from one frame to the next.
#[derive(Debug, Default)]
struct ToolbarButtonMemory {
    /// Where the button was drawn, unless its owner keeps that.
    bounds: ToolbarButtonBounds,
    /// Whether the button was pressed and the pointer has not left it since, which keeps its tooltip away (MAINWIN-042).
    is_pressed: bool,
}

impl ToolbarButtonMemory {
    /// Records in `memory` whether the button was pressed with the pointer still on it, and draws the button again when that
    /// changed.
    fn set_pressed(memory: &Entity<Self>, is_pressed: bool, app: &mut App) {
        if memory.read(app).is_pressed != is_pressed {
            memory.update(app, |this, context| {
                this.is_pressed = is_pressed;
                context.notify();
            });
        }
    }

    /// Returns an invisible child of a button with a 1 px border that records the button's bounds in `bounds`, and notices
    /// when the pointer leaves the button after a press.
    fn render_recorder(memory: Entity<Self>, bounds: ToolbarButtonBounds) -> impl IntoElement {
        let recorded = Rc::clone(&bounds);
        let follow_pointer = move |_, (), window: &mut Window, app: &mut App| {
            if !memory.read(app).is_pressed {
                return;
            }
            let exited = memory.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, _, _, move_app| {
                if bounds.get().is_some_and(|drawn| !drawn.contains(&event.position)) {
                    Self::set_pressed(&memory, false, move_app);
                }
            });
            window.on_mouse_event(move |_: &MouseExitEvent, _, _, exit_app| Self::set_pressed(&exited, false, exit_app));
        };
        // A child is placed inside the button's border, which belongs to the button (MAINWIN-041).
        let outside = px(-1.0);
        canvas(move |drawn, _, _| recorded.set(Some(drawn)), follow_pointer).absolute().top(outside).left(outside).right(outside).bottom(outside)
    }
}

/// The drop-down a toolbar button has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DropDown {
    /// None.
    None,
    /// A drop-down arrow after the icon; the whole button runs its command.
    Arrow,
    /// A drop-down part after a divider, running this command (MAINWIN-040).
    Split(CommandId),
}

/// One entry of a toolbar, in the order the toolbar draws it.
#[derive(Debug, Clone, IntoElement)]
pub enum ToolbarItem {
    /// A button that runs a command.
    Button(ToolbarButton),
    /// A separator between groups of buttons.
    Separator,
}

impl RenderOnce for ToolbarItem {
    fn render(self, _window: &mut Window, app: &mut App) -> impl IntoElement {
        match self {
            Self::Button(button) => button.into_any_element(),
            Self::Separator => toolbar_separator(app).into_any_element(),
        }
    }
}

/// Returns the entries of a toolbar as state, in the order they are drawn: each button's command, tooltip and whether
/// its command is implemented and enabled, with the menu of its drop-down part when it has one, and each separator's kind
/// (NOTDONE-006, FILECMD-041).
pub fn toolbar_state(items: &[ToolbarItem], app: &App) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| match item {
                ToolbarItem::Button(button) => button.state(app),
                ToolbarItem::Separator => json!({ "kind": "separator" }),
            })
            .collect(),
    )
}

/// Returns a separator between groups of toolbar buttons: a 1 px line, 20 px tall.
pub fn toolbar_separator(app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    div().w(px(1.0)).h(px(20.0)).mx(px(3.0)).bg(to_color(theme.colors.separator))
}

#[cfg(test)]
#[path = "../tests/unit/toolbar.rs"]
mod tests;
