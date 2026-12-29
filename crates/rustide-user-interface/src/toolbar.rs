//! Toolbars: their buttons, boxes and separators (SETOOL-001 to SETOOL-005, MAINWIN-012), marked while their commands are not
//! implemented (NOTDONE-003).

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, RenderOnce, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId, MenuItem};
use rustide_editor::ZoomLevel;
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    ActiveTheme, CommandDispatcher, ToolWindowId, ToolbarControl, ToolbarDropDownBox, ToolbarSearchBox, TooltipMemory, TooltipShape, icon, icon_of_size,
    menu_rows_state, to_color, to_pixels,
};

/// The opacity of a disabled button's icon when it has no disabled icon of its own, as for a dimmed menu row's icon.
pub(crate) const DISABLED_ICON_OPACITY: f32 = 0.35;

/// The opacity of a disabled button's drop-down arrow, which turns the arrow's #D6D6D6 on the toolbar into #5C5C5C (THEMEDARK-141).
pub const DISABLED_ARROW_OPACITY: f32 = 1.0 / 3.0;

/// Where a toolbar button records the bounds it was drawn at, so that the list its drop-down part opens can hang from it
/// (MAINWIN-041) and its tooltip opens below it (MAINWIN-042).
pub type ToolbarButtonBounds = Rc<Cell<Option<Bounds<Pixels>>>>;

/// An icon button of a toolbar that runs a command, with a text after the icon if it has one.
///
/// A button whose command is disabled right now ([`CommandDispatcher::is_enabled_in`]) shows its disabled icon, or its icon
/// dimmed, and does not react to the pointer (MAINWIN-043, NAVHIST-003). A split button has a drop-down part, after a
/// divider, that runs a second command, such as opening a list; under the pointer both parts take the hover fill and
/// one border, with the divider between them, and while the list is open the button takes the open style
/// (MAINWIN-040, MAINWIN-041). A button that is held down or checked says so with its box (MAINWIN-053).
#[derive(Debug, Clone, IntoElement)]
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own about how a button looks, and a toolbar combines them freely")]
pub struct ToolbarButton {
    /// The command the button runs.
    command: CommandId,
    /// What it is run with.
    arguments: CommandArguments,
    /// The icon's name, or `None` for a button with only a text.
    icon: Option<&'static str>,
    /// The icon's name while the command is disabled, if it has one of its own.
    disabled_icon: Option<&'static str>,
    /// The text after the icon.
    text: Option<SharedString>,
    /// How wide the text may get before it is cut off with "...", or `None` when it is never cut off.
    text_maximum_width: Option<rustide_theme::LogicalPixels>,
    /// The tooltip text.
    tooltip: SharedString,
    /// The height of each line of a tooltip with several lines, or `None` for the usual one (STARTBAR-005).
    tooltip_line_height: Option<rustide_theme::LogicalPixels>,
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
    /// Whether what the button stands at lets its command run.
    is_available: bool,
    /// Whether the button is drawn in its checked state, or `None` when it cannot be checked.
    is_checked: Option<bool>,
    /// What is told of a press on the button.
    press_reach: PressReach,
    /// The tool window whose toolbar it is in, if its command acts on that one of several.
    tool_window: Option<ToolWindowId>,
    /// How large it is drawn.
    zoom: ZoomLevel,
    /// The space before the button from the left, for a gap after what stands before it.
    left_margin: Option<rustide_theme::LogicalPixels>,
    /// Whether the button hides others of which one is not implemented, so that it is marked for that one.
    hides_not_implemented: bool,
}

impl ToolbarButton {
    /// Creates a button with the icon `icon` that runs `command`, with the tooltip `tooltip`.
    pub fn new(command: CommandId, icon: &'static str, tooltip: impl Into<SharedString>) -> Self {
        Self {
            command,
            arguments: CommandArguments::default(),
            icon: Some(icon),
            disabled_icon: None,
            text: None,
            text_maximum_width: None,
            tooltip: tooltip.into(),
            tooltip_line_height: None,
            drop_down: DropDown::None,
            drop_down_rows: None,
            is_drop_down_open: false,
            is_row_height: false,
            bounds: None,
            is_available: true,
            is_checked: None,
            press_reach: PressReach::Surroundings,
            tool_window: None,
            zoom: ZoomLevel::default(),
            left_margin: None,
            hides_not_implemented: false,
        }
    }

    /// Creates a button that has only the text `text` and runs `command`, with the tooltip `tooltip`. Its drop-down arrow stands behind the text
    /// (BREAKPOINT-041).
    pub fn without_icon(command: CommandId, text: impl Into<SharedString>, tooltip: impl Into<SharedString>) -> Self {
        Self { icon: None, ..Self::new(command, "", tooltip) }.with_text(text)
    }

    /// Returns the button with `text` after its icon, such as "2 Errors", which the toolbar's state shows as well. It is red while the command is not
    /// implemented.
    #[must_use]
    pub fn with_text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Returns the button running its command with `arguments`, such as which of several things it stands at.
    #[must_use]
    pub fn with_arguments(mut self, arguments: CommandArguments) -> Self {
        self.arguments = arguments;
        self
    }

    /// Returns the button whose tooltip with several lines has lines `height` tall instead of the usual ones (STARTBAR-005).
    #[must_use]
    pub const fn with_tooltip_line_height(mut self, height: rustide_theme::LogicalPixels) -> Self {
        self.tooltip_line_height = Some(height);
        self
    }

    /// Returns the button cutting its text off with "..." when it is wider than `width`.
    #[must_use]
    pub const fn with_text_maximum_width(mut self, width: rustide_theme::LogicalPixels) -> Self {
        self.text_maximum_width = Some(width);
        self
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

    /// Returns the button with a drop-down arrow after its icon, whose command opens a menu of `rows` (TESTEXP-002). The whole button runs the command, and
    /// the toolbar's state lists the rows.
    #[must_use]
    pub fn with_drop_down_arrow_menu(mut self, rows: Vec<MenuItem>) -> Self {
        self.drop_down_rows = Some(rows);
        self.with_drop_down()
    }

    /// Returns the button as a single button whose press opens a menu of `rows`, which its owner opens (GITREMOTE-001).
    /// The button itself runs no command and has no drop-down part; its state lists the rows.
    #[must_use]
    pub fn with_menu(mut self, rows: Vec<MenuItem>) -> Self {
        self.drop_down = DropDown::Menu;
        self.drop_down_rows = Some(rows);
        self
    }

    /// Returns the button showing the icon `icon` while its command is disabled.
    #[must_use]
    pub const fn with_disabled_icon(mut self, icon: &'static str) -> Self {
        self.disabled_icon = Some(icon);
        self
    }

    /// Returns the button with `margin` of space before it.
    #[must_use]
    pub const fn with_left_margin(mut self, margin: rustide_theme::LogicalPixels) -> Self {
        self.left_margin = Some(margin);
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

    /// Returns the button disabled unless `is_available`, also while its command could run, for what cannot be done with the thing it stands at (GITBASE-104).
    #[must_use]
    pub const fn available_when(mut self, is_available: bool) -> Self {
        self.is_available = is_available;
        self
    }

    /// Returns the button as one that can be on or off, drawn in its checked state when `is_checked` (THEMEDARK-007). The toolbar's state says which.
    #[must_use]
    pub const fn checked(mut self, is_checked: bool) -> Self {
        self.is_checked = Some(is_checked);
        self
    }

    /// Returns the button as large as a text at `zoom`, for a box that lies over it ([`Theme::over_text_at`]). So is its tooltip.
    #[must_use]
    pub const fn at_zoom(mut self, zoom: ZoomLevel) -> Self {
        self.zoom = zoom;
        self
    }

    /// Returns the button leaving the user where they work when it is clicked: the press does not reach the tool window the button is in, so it neither takes
    /// the focus nor is recorded in the navigation history (SETOOL-018). The button itself works as usual.
    #[must_use]
    pub const fn keeping_focus(mut self) -> Self {
        self.press_reach = PressReach::Button;
        self
    }

    /// Returns the button marked as not implemented, whatever its own command is, when `is_hiding` says that something behind it is (SETOOL-022).
    #[must_use]
    pub(crate) const fn hiding_not_implemented(mut self, is_hiding: bool) -> Self {
        self.hides_not_implemented = is_hiding;
        self
    }

    /// Returns whether the button's command can run right now, with what the button stands at and on the tool window that it belongs to.
    fn is_enabled(&self, app: &App) -> bool {
        self.is_available && CommandDispatcher::is_enabled_in(app, self.command, self.tool_window)
    }

    /// Returns whether the button is drawn as implemented: a button that only opens a menu is implemented exactly when at least one command row of its
    /// menu is (GITREMOTE-003, NOTDONE-002, NOTDONE-005); any other follows its own command.
    fn is_implemented(&self, app: &App) -> bool {
        match (self.drop_down, self.drop_down_rows.as_deref()) {
            (DropDown::Menu, rows) => rows.is_some_and(|listed| CommandDispatcher::is_menu_implemented(app, listed)),
            (DropDown::Arrow, Some(rows)) => CommandDispatcher::is_menu_implemented(app, rows),
            (DropDown::None | DropDown::Arrow | DropDown::Split(_), _) => CommandDispatcher::is_implemented(app, self.command),
        }
    }

    /// Returns the drop-down command of a split button.
    pub const fn drop_down_command(&self) -> Option<CommandId> {
        match self.drop_down {
            DropDown::Split(command) => Some(command),
            DropDown::None | DropDown::Arrow | DropDown::Menu => None,
        }
    }

    /// Returns the button as state: its command, its tooltip, whether its command is implemented and enabled, its text if it has one, whether it is checked if
    /// it can be, and the menu its drop-down part opens, if it opens one.
    fn state(&self, app: &App) -> Value {
        let label = CommandDispatcher::command(app, self.command).map_or_else(|| self.tooltip.clone(), |_| CommandDispatcher::label(app, self.command));
        let mut state = json!({
            "kind": "button",
            "command": self.command.as_str(),
            "label": label.as_ref(),
            "tooltip": self.tooltip.as_ref(),
            "isImplemented": self.is_implemented(app),
            "isEnabled": self.is_enabled(app),
        });
        if let Some(fields) = state.as_object_mut() {
            fields.extend(self.text.as_ref().map(|text| ("text".to_owned(), json!(text.as_ref()))));
            fields.extend(self.is_checked.map(|is_checked| ("isChecked".to_owned(), json!(is_checked))));
        }
        let drop_down_command = match self.drop_down {
            DropDown::None => None,
            DropDown::Split(command) => Some(command),
            DropDown::Arrow | DropDown::Menu => Some(self.command),
        };
        if let (Some(command), Some(rows), Some(fields)) = (drop_down_command, &self.drop_down_rows, state.as_object_mut()) {
            let drop_down = json!({ "command": command.as_str(), "isOpen": self.is_drop_down_open, "rows": menu_rows_state(rows, app) });
            fields.insert("dropDown".to_owned(), drop_down);
        }
        state
    }

    /// Returns the icon, the disabled one or the dimmed one when `is_enabled` is false, under the not-implemented wash
    /// when the command is not implemented (NOTDONE-003).
    fn render_glyph(&self, is_enabled: bool, theme: &Theme, window: &Window, app: &App) -> Div {
        let glyph = self.icon.map(|name| match (is_enabled, self.disabled_icon) {
            (true, _) => icon_of_size(name, theme.metrics.icon_size, window),
            (false, Some(disabled)) => icon_of_size(disabled, theme.metrics.icon_size, window),
            (false, None) => icon_of_size(name, theme.metrics.icon_size, window).opacity(DISABLED_ICON_OPACITY),
        });
        self.with_not_implemented_wash(div().relative().flex().flex_row().items_center().children(glyph), theme, app)
    }

    /// Returns the text after the icon, if the button has one: red while the command is not implemented, dim while it is disabled.
    fn render_text(&self, is_enabled: bool, theme: &Theme, app: &App) -> Option<Div> {
        let color = match (self.is_implemented(app), is_enabled) {
            (false, _) => theme.colors.not_implemented_text,
            (true, true) => theme.colors.text_secondary,
            (true, false) => theme.colors.text_disabled,
        };
        let text = self.text.clone()?;
        let command = self.command;
        let label = div()
            .debug_selector(move || format!("{command}-text"))
            .flex_none()
            .pl(px(theme.metrics.toolbar_text_button_gap.get()))
            .whitespace_nowrap()
            .text_color(to_color(color))
            .child(text);
        let label = match self.text_maximum_width {
            Some(maximum_width) => label.min_w_0().max_w(to_pixels(maximum_width)).truncate(),
            None => label,
        };
        Some(label)
    }

    /// Returns `content`, under the not-implemented wash when the button is not implemented (NOTDONE-003).
    fn with_not_implemented_wash(&self, content: Div, theme: &Theme, app: &App) -> Div {
        if self.is_implemented(app) && !self.hides_not_implemented {
            return content;
        }
        content.child(div().absolute().inset_0().bg(to_color(theme.colors.not_implemented_icon_wash)))
    }

    /// Returns the part of the button with the arrow, if it has one: a divider, shown while the pointer is over the button of `group` unless the list is
    /// open, then the arrow, marked like the glyph (MAINWIN-040, NOTDONE-003). In a split button it runs a command of its own, otherwise that of the button.
    fn render_drop_down_part(&self, group: &SharedString, theme: &Theme, window: &Window, app: &App) -> Option<AnyElement> {
        let (command, is_split) = match self.drop_down {
            DropDown::None | DropDown::Menu => return None,
            DropDown::Arrow => (self.command, false),
            DropDown::Split(command) => (command, true),
        };
        let is_enabled = self.is_enabled(app);
        let divider_color = to_color(theme.colors.toolbar_split_button_divider);
        let mut divider = div().w(px(1.0)).h_full();
        if is_enabled && !self.is_drop_down_open {
            divider = divider.group_hover(group.clone(), move |style| style.bg(divider_color));
        }
        let arrow =
            div().relative().flex().w_full().items_center().justify_center().overflow_hidden().child(icon("dropdown-arrow", window).opacity(if is_enabled {
                1.0
            } else {
                DISABLED_ARROW_OPACITY
            }));
        let mut part = div()
            .id(ElementId::Name(format!("{command}-drop-down").into()))
            .w(px(theme.metrics.toolbar_drop_down_width.get()))
            .h_full()
            .flex()
            .items_center()
            .child(self.with_not_implemented_wash(arrow, theme, app));
        part = part.debug_selector(move || if is_split { format!("{command}-drop-down") } else { format!("{command}-arrow") });
        if is_enabled {
            let arguments = if is_split { CommandArguments::default() } else { self.arguments.clone() };
            part = part.on_click(move |_, _, click_app| {
                let outcome = CommandDispatcher::run(command, &arguments, click_app);
                tracing::debug!(%command, ?outcome, "toolbar drop-down clicked");
            });
        }
        Some(div().flex().flex_row().h_full().py(px(1.0)).child(divider).child(part).into_any_element())
    }

    /// Returns whether the button is drawn as checked. While its list is open, it looks like any other button whose list is open (MAINWIN-053).
    fn has_checked_look(&self) -> bool {
        self.is_checked == Some(true) && !self.is_drop_down_open
    }

    /// Returns the box around the glyph of a checked button with an arrow. While the pointer is over the button of `group`, which is enabled when
    /// `is_enabled`, the box around both parts takes its place (MAINWIN-053). It belongs in the part of the glyph, and reaches over the border of the button
    /// and the divider beside that part.
    fn render_checked_box(&self, group: &SharedString, is_enabled: bool, theme: &Theme) -> Option<Div> {
        let has_arrow = matches!(self.drop_down, DropDown::Arrow | DropDown::Split(_));
        if !has_arrow || !self.has_checked_look() {
            return None;
        }
        let command = self.command;
        let checked_box = div()
            .debug_selector(move || format!("{command}-checked-box"))
            .absolute()
            .inset(px(-1.0))
            .border_1()
            .bg(to_color(theme.colors.toolbar_checked_fill))
            .border_color(to_color(theme.colors.accent));
        Some(if is_enabled {
            checked_box.group_hover(group.clone(), |style| style.bg(transparent_black()).border_color(transparent_black()))
        } else {
            checked_box
        })
    }

    /// Returns `button`, the whole button, with its tooltip as `memory` lets it show. It would cover the open list, and a press takes it away (MAINWIN-042).
    fn with_tooltip(&self, button: Stateful<Div>, memory: &TooltipMemory) -> Stateful<Div> {
        if self.is_drop_down_open {
            return button;
        }
        let (tip, shape) = (self.tooltip.clone(), TooltipShape { is_wrapped: false, zoom_factor: self.zoom.factor(), line_height: self.tooltip_line_height });
        match memory.tooltip_from(move |_| tip.clone(), shape) {
            Some(tooltip) => button.tooltip(tooltip),
            None => button,
        }
    }

    /// Returns `button`, the whole button, with the box that says whether its list is open, it is checked, the pointer is over it or it is pressed. A button
    /// that is not enabled does not react to the pointer (MAINWIN-040 to MAINWIN-043, MAINWIN-053).
    fn with_box(&self, button: Stateful<Div>, is_enabled: bool, theme: &Theme) -> Stateful<Div> {
        let colors = &theme.colors;
        let border = to_color(colors.highlight_border);
        if self.is_drop_down_open {
            return button.bg(to_color(colors.menu_fill)).border_color(border).border_b_0();
        }
        let is_checked = self.has_checked_look();
        let at_rest = match self.drop_down {
            DropDown::None | DropDown::Menu if is_checked => button.bg(to_color(colors.toolbar_checked_fill)).border_color(to_color(colors.accent)),
            DropDown::None | DropDown::Menu | DropDown::Arrow | DropDown::Split(_) => button,
        };
        if !is_enabled {
            return at_rest;
        }
        let hover_fill = to_color(if is_checked { colors.toolbar_checked_hover_fill } else { colors.highlight_fill });
        let pressed_fill = to_color(colors.toolbar_pressed_fill);
        at_rest.hover(move |style| style.bg(hover_fill).border_color(border)).active(move |style| style.bg(pressed_fill).border_color(border))
    }
}

impl RenderOnce for ToolbarButton {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app).over_text_at(self.zoom.factor());
        let command = self.command;
        let is_enabled = self.is_enabled(app);
        let height = if self.is_row_height { theme.metrics.toolbar_row_height.get() } else { theme.metrics.toolbar_button_width.get() };
        let group = SharedString::from(format!("toolbar-button-{command}"));
        let drop_down_part = self.render_drop_down_part(&group, &theme, window, app);
        let mut glyph_part = div()
            .id(ElementId::Name(command.as_str().into()))
            .relative()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .children(self.render_checked_box(&group, is_enabled, &theme));
        glyph_part = match (&drop_down_part, &self.text) {
            // The border on the left and the divider on the right belong to its width.
            (Some(_), None) => glyph_part.w(px(theme.metrics.toolbar_button_width.get() - 2.0)),
            (None, None) => glyph_part.px(px(2.0 * self.zoom.factor())),
            // The insets are those of the whole button, whose border is 1 px wide.
            (None | Some(_), Some(_)) => {
                glyph_part.pl(px(theme.metrics.toolbar_text_button_start.get() - 1.0)).pr(px(theme.metrics.toolbar_text_button_end.get() - 1.0))
            }
        };
        let (glyph, text) = (self.render_glyph(is_enabled, &theme, window, app), self.render_text(is_enabled, &theme, app));
        glyph_part = if self.icon.is_some() { glyph_part.child(glyph).children(text) } else { glyph_part.children(text) };
        if is_enabled && self.drop_down != DropDown::Menu {
            let arguments = self.arguments.clone();
            glyph_part = glyph_part.on_click(move |_, _, click_app| {
                let outcome = CommandDispatcher::run(command, &arguments, click_app);
                tracing::debug!(%command, ?outcome, "toolbar button clicked");
            });
        }
        let memory = window.use_keyed_state(format!("{command}-memory"), app, |_, _| TooltipMemory::new(self.bounds.clone().unwrap_or_default()));
        let pressed = memory.clone();
        let mut button: Stateful<Div> = div()
            .id(ElementId::Name(format!("{command}-button").into()))
            .debug_selector(move || format!("{command}-button"))
            .group(group)
            .capture_any_mouse_down(move |_, _, press_app| TooltipMemory::press(&pressed, press_app))
            .relative()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .h(px(height))
            .border_1()
            .border_color(transparent_black())
            .child(glyph_part)
            .children(drop_down_part);
        if let Some(margin) = self.left_margin {
            button = button.ml(to_pixels(margin));
        }
        if self.press_reach == PressReach::Button {
            button = button.on_mouse_down(MouseButton::Left, |_, press_window, press_app| {
                press_app.stop_propagation();
                // The focus stays where it is, also for the frame of a tool window, which hears of every press.
                press_window.prevent_default();
            });
        }
        button = self.with_box(button, is_enabled, &theme);
        self.with_tooltip(button, memory.read(app)).child(TooltipMemory::render_recorder(&memory, app))
    }
}

/// The drop-down a toolbar button has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DropDown {
    /// None.
    None,
    /// A drop-down arrow after a divider; the whole button runs its command.
    Arrow,
    /// A drop-down part after a divider, running this command (MAINWIN-040).
    Split(CommandId),
    /// A single button that runs no command, which its owner makes open a menu of rows (GITREMOTE-001).
    Menu,
}

/// How far a press on a toolbar button goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PressReach {
    /// The button and everything it is in, as the tool window that takes the focus then.
    Surroundings,
    /// The button alone.
    Button,
}

/// One entry of a toolbar, in the order the toolbar draws it.
#[derive(Debug, Clone, IntoElement)]
pub enum ToolbarItem {
    /// A button that runs a command.
    Button(ToolbarButton),
    /// A box that shows a value and opens a list to choose another from.
    DropDownBox(ToolbarDropDownBox),
    /// A box to search in, which takes what is left of the toolbar at its right end.
    SearchBox(ToolbarSearchBox),
    /// A control that a feature draws itself.
    Control(ToolbarControl),
    /// A separator between groups of buttons.
    Separator,
}

impl ToolbarItem {
    /// Returns the entry as one in the toolbar of `tool_window`, whose command acts on that one of several: it is drawn, answers a click and says in the state
    /// what can be done there ([`CommandDispatcher::set_tool_window_enablement`]), also while the command would act on another one.
    #[must_use]
    pub fn of_tool_window(mut self, tool_window: ToolWindowId) -> Self {
        match &mut self {
            Self::Button(button) => button.tool_window = Some(tool_window),
            Self::DropDownBox(drop_down_box) => drop_down_box.tool_window = Some(tool_window),
            Self::SearchBox(search_box) => search_box.tool_window = Some(tool_window),
            // It answers for itself.
            Self::Control(_) | Self::Separator => {}
        }
        self
    }

    /// Returns the command of the entry, or `None` for a separator.
    pub(crate) const fn command(&self) -> Option<CommandId> {
        match self {
            Self::Button(button) => Some(button.command),
            Self::DropDownBox(drop_down_box) => Some(drop_down_box.command),
            Self::SearchBox(search_box) => Some(search_box.command),
            Self::Control(control) => Some(control.command),
            Self::Separator => None,
        }
    }

    /// Returns whether the entry is drawn as implemented, as a separator always is.
    pub(crate) fn is_implemented(&self, app: &App) -> bool {
        match self {
            Self::Button(button) => button.is_implemented(app),
            Self::DropDownBox(_) | Self::SearchBox(_) | Self::Control(_) | Self::Separator => {
                self.command().is_none_or(|command| CommandDispatcher::is_implemented(app, command))
            }
        }
    }

    /// Returns whether the entry can be used right now, which a separator never can.
    pub(crate) fn is_enabled(&self, app: &App) -> bool {
        match self {
            Self::Button(button) => button.is_enabled(app),
            Self::DropDownBox(drop_down_box) => CommandDispatcher::is_enabled_in(app, drop_down_box.command, drop_down_box.tool_window),
            Self::SearchBox(search_box) => CommandDispatcher::is_enabled_in(app, search_box.command, search_box.tool_window),
            Self::Control(control) => CommandDispatcher::is_enabled(app, control.command),
            Self::Separator => false,
        }
    }

    /// Returns whether the list of the entry is open.
    pub(crate) const fn is_list_open(&self) -> bool {
        match self {
            Self::Button(button) => button.is_drop_down_open,
            Self::DropDownBox(drop_down_box) => drop_down_box.is_open,
            Self::SearchBox(_) | Self::Control(_) | Self::Separator => false,
        }
    }

    /// Returns whether the entry is a button as tall as the main window's toolbar row.
    pub(crate) const fn is_row_height(&self) -> bool {
        matches!(self, Self::Button(button) if button.is_row_height)
    }

    /// Records `bounds` as where the entry is, for a list that hangs from it while the entry itself is not drawn.
    pub(crate) fn record_bounds(&self, bounds: Bounds<Pixels>) {
        match self {
            Self::Button(button) => {
                if let Some(recorded) = &button.bounds {
                    recorded.set(Some(bounds));
                }
            }
            Self::DropDownBox(drop_down_box) => drop_down_box.record_bounds(bounds),
            Self::SearchBox(_) | Self::Control(_) | Self::Separator => {}
        }
    }
}

impl RenderOnce for ToolbarItem {
    fn render(self, _window: &mut Window, app: &mut App) -> impl IntoElement {
        match self {
            Self::Button(button) => button.into_any_element(),
            Self::DropDownBox(drop_down_box) => drop_down_box.into_any_element(),
            Self::SearchBox(search_box) => search_box.into_any_element(),
            Self::Control(control) => control.into_any_element(),
            Self::Separator => toolbar_separator(app).into_any_element(),
        }
    }
}

/// Returns the toolbar of a tool window with `items` from left to right. What does not fit is cut off at the right, after the search box has shrunk;
/// [`overflowing_toolbar`](crate::overflowing_toolbar) keeps it in reach instead.
pub fn tool_window_toolbar(items: Vec<ToolbarItem>, app: &App) -> Div {
    let metrics = ActiveTheme::of(app).metrics;
    let inset = to_pixels(metrics.tool_window_toolbar_inset);
    div().flex().flex_row().items_center().h(to_pixels(metrics.tool_window_toolbar_height)).flex_none().px(inset).overflow_hidden().children(items)
}

/// Returns the entries of a toolbar as state, in the order they are drawn: the command of each control, its text, its tooltip and whether its command is
/// implemented and enabled, whether a button is checked, the menu of its drop-down part when it has one, and each separator's kind
/// (NOTDONE-006, FILECMD-041).
pub fn toolbar_state(items: &[ToolbarItem], app: &App) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| match item {
                ToolbarItem::Button(button) => button.state(app),
                ToolbarItem::DropDownBox(drop_down_box) => drop_down_box.state(app),
                ToolbarItem::SearchBox(search_box) => search_box.state(app),
                ToolbarItem::Control(control) => control.state(),
                ToolbarItem::Separator => json!({ "kind": "separator" }),
            })
            .collect(),
    )
}

/// Returns a separator between groups of toolbar buttons: a 1 px line, 20 px tall.
pub fn toolbar_separator(app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    div().w(px(1.0)).h(px(20.0)).mx(px(3.0)).flex_none().bg(to_color(theme.colors.separator))
}

#[cfg(test)]
#[path = "../tests/unit/toolbar.rs"]
mod tests;
