//! The [`StatusBarItem`] type.

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use rustide_commands::{CommandArguments, CommandId};
use serde_json::{Value, json};

use crate::{ActiveTheme, CommandDispatcher, icon, to_color, toolbar::DISABLED_ICON_OPACITY};

/// An item of the status bar: a text, with an icon before it and a command that a click runs when it has them.
///
/// The text of an item whose command is not implemented is red (NOTDONE-004), and an item whose command is disabled right now is dimmed and does not react to
/// the pointer. An item without a command only shows something.
#[derive(Debug, Clone, IntoElement)]
pub struct StatusBarItem {
    /// The text.
    text: SharedString,
    /// The icon's name, if the item has one.
    icon: Option<&'static str>,
    /// The command a click runs, if the item has one.
    command: Option<CommandId>,
}

impl StatusBarItem {
    /// Creates an item that shows `text`.
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), icon: None, command: None }
    }

    /// Returns the item with the icon `icon` before its text.
    #[must_use]
    pub const fn with_icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Returns the item running `command` when it is clicked.
    #[must_use]
    pub const fn with_command(mut self, command: CommandId) -> Self {
        self.command = Some(command);
        self
    }

    /// Returns the item as state: the `side` of the status bar it stands at, its text and, when it has a command, that command and whether it is implemented
    /// and enabled (NOTDONE-006).
    pub(crate) fn state(&self, side: &str, app: &App) -> Value {
        match self.command {
            Some(command) => json!({
                "side": side,
                "text": self.text.as_ref(),
                "command": command.as_str(),
                "isImplemented": CommandDispatcher::is_implemented(app, command),
                "isEnabled": CommandDispatcher::is_enabled(app, command),
            }),
            None => json!({ "side": side, "text": self.text.as_ref() }),
        }
    }
}

impl RenderOnce for StatusBarItem {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let is_implemented = self.command.is_none_or(|command| CommandDispatcher::is_implemented(app, command));
        let is_enabled = self.command.is_none_or(|command| CommandDispatcher::is_enabled(app, command));
        let text_color = if is_implemented { colors.status_bar_text } else { colors.not_implemented_text };
        let item = div()
            // Without this, a press would move the focus to the main window (FILECMD-005).
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .h_full()
            .px(px(metrics.status_bar_item_padding.get()))
            .gap(px(metrics.status_bar_item_icon_gap.get()))
            .whitespace_nowrap()
            .text_color(to_color(text_color))
            .opacity(if is_implemented && !is_enabled { DISABLED_ICON_OPACITY } else { 1.0 })
            .children(self.icon.map(|name| icon(name, window)))
            .child(self.text);
        let Some(command) = self.command else { return item.into_any_element() };
        let mut clickable = item.id(ElementId::Name(format!("{command}-status-bar-item").into())).debug_selector(move || format!("{command}-status-bar-item"));
        if is_enabled {
            clickable = clickable.on_click(move |_, _, click_app| {
                let outcome = CommandDispatcher::run(command, &CommandArguments::default(), click_app);
                tracing::debug!(%command, ?outcome, "status bar item clicked");
            });
        }
        clickable.into_any_element()
    }
}
