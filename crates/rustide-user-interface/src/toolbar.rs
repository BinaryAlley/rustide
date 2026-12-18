//! Toolbar buttons and separators (SETOOL-001 to SETOOL-005, MAINWIN-012), marked while their commands are not
//! implemented (NOTDONE-003).

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId};
use serde_json::{Value, json};

use crate::{ActiveTheme, CommandDispatcher, TooltipView, icon, to_color};

/// The width the drop-down arrow of a button takes.
const DROP_DOWN_WIDTH: f32 = 8.0;

/// An icon button of a toolbar that runs a command.
#[derive(Debug, Clone, IntoElement)]
pub struct ToolbarButton {
    /// The command the button runs.
    command: CommandId,
    /// The icon's name.
    icon: &'static str,
    /// The tooltip text.
    tooltip: SharedString,
    /// Whether the button shows a drop-down arrow after its icon.
    has_drop_down: bool,
    /// Whether the button is drawn in its checked state.
    is_checked: bool,
}

impl ToolbarButton {
    /// Creates a button with the icon `icon` that runs `command`, with the tooltip `tooltip`.
    pub fn new(command: CommandId, icon: &'static str, tooltip: impl Into<SharedString>) -> Self {
        Self { command, icon, tooltip: tooltip.into(), has_drop_down: false, is_checked: false }
    }

    /// Returns the button with a drop-down arrow after its icon.
    #[must_use]
    pub const fn with_drop_down(mut self) -> Self {
        self.has_drop_down = true;
        self
    }

    /// Returns the button drawn in its checked state.
    #[must_use]
    pub const fn checked(mut self, is_checked: bool) -> Self {
        self.is_checked = is_checked;
        self
    }
}

impl RenderOnce for ToolbarButton {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let colors = &theme.colors;
        let command = self.command;
        let height = theme.metrics.toolbar_button_width.get();
        let mut button = div()
            .id(ElementId::Name(command.as_str().into()))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .h(px(height))
            .px(px(2.0))
            .border_1()
            .border_color(transparent_black())
            .hover(|style| style.bg(to_color(theme.colors.highlight_fill)).border_color(to_color(theme.colors.highlight_border)))
            .tooltip(TooltipView::builder(self.tooltip))
            .on_click(move |_, _, click_app| {
                let outcome = CommandDispatcher::run(command, &CommandArguments::default(), click_app);
                tracing::debug!(%command, ?outcome, "toolbar button clicked");
            });
        let mut content = div().relative().flex().flex_row().items_center().child(icon(self.icon, window));
        if self.has_drop_down {
            content = content
                .child(div().w(px(DROP_DOWN_WIDTH)).h_full().flex().items_center().justify_center().overflow_hidden().child(icon("dropdown-arrow", window)));
        }
        if !CommandDispatcher::is_implemented(app, command) {
            content = content.child(div().absolute().inset_0().bg(to_color(colors.not_implemented_icon_wash)));
        }
        button = button.child(content);
        if self.is_checked {
            button = button.bg(to_color(colors.toolbar_checked_fill)).border_color(to_color(colors.accent));
        }
        button
    }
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
/// its command is implemented, and each separator's kind (NOTDONE-006).
pub fn toolbar_state(items: &[ToolbarItem], app: &App) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| match item {
                ToolbarItem::Button(button) => json!({
                    "kind": "button",
                    "command": button.command.as_str(),
                    "tooltip": button.tooltip.as_ref(),
                    "isImplemented": CommandDispatcher::is_implemented(app, button.command),
                }),
                ToolbarItem::Separator => json!({ "kind": "separator" }),
            })
            .collect(),
    )
}

/// Returns a separator between groups of toolbar buttons: a 1 px line, 20 px tall.
pub fn toolbar_separator(app: &App) -> impl IntoElement {
    let theme = ActiveTheme::of(app);
    div().w(px(1.0)).h(px(20.0)).mx(px(3.0)).bg(to_color(theme.colors.separator))
}

#[cfg(test)]
#[path = "../tests/unit/toolbar.rs"]
mod tests;
