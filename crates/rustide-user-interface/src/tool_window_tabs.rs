//! The [`ToolWindowTab`] type and the tab strip inside a tool window.

use gpui::{
    App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{ThemeColor, ThemeColors};
use serde_json::{Value, json};

use crate::{ActiveTheme, CommandDispatcher, to_color};

/// One tab of a tab strip inside a tool window, such as the lists and the details of the Containers window (CONTAINERS-004): text only, the selected one in
/// a frame.
///
/// Each tab is a command, which a click runs (AGENTS.md rule 22) and which selects the tab; whoever draws the strip says which tab is selected. A tab whose
/// command is not implemented is drawn in the not-implemented red from the moment it shows (NOTDONE-005).
#[derive(Debug, Clone, IntoElement)]
pub struct ToolWindowTab {
    /// The command that selects the tab.
    command: CommandId,
    /// The arguments of the command: none, or the one that says which tab is meant when one command selects them all.
    argument: Option<(&'static str, &'static str)>,
    /// The tab's text.
    label: SharedString,
    /// Whether this is the selected tab.
    is_selected: bool,
}

impl ToolWindowTab {
    /// Creates a tab with the text `label`, which `command` selects.
    pub fn new(command: CommandId, label: impl Into<SharedString>) -> Self {
        Self { command, argument: None, label: label.into(), is_selected: false }
    }

    /// Returns the tab running its command with the argument `name` as `value`, for a command that selects any tab of the strip.
    #[must_use]
    pub const fn with_argument(mut self, name: &'static str, value: &'static str) -> Self {
        self.argument = Some((name, value));
        self
    }

    /// Returns the tab, drawn as the selected one when `is_selected` says so.
    #[must_use]
    pub const fn selected(mut self, is_selected: bool) -> Self {
        self.is_selected = is_selected;
        self
    }

    /// Returns the tab as state: its command, its text, whether it is selected and whether its command is implemented.
    fn state(&self, app: &App) -> Value {
        let mut state = json!({
            "command": self.command.as_str(),
            "label": self.label.as_ref(),
            "isSelected": self.is_selected,
            "isImplemented": CommandDispatcher::is_implemented(app, self.command),
        });
        if let (Some((name, value)), Some(fields)) = (self.argument, state.as_object_mut()) {
            fields.insert("arguments".to_owned(), json!({ name: value }));
        }
        state
    }
}

impl RenderOnce for ToolWindowTab {
    fn render(self, _window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let (command, argument) = (self.command, self.argument);
        // The tabs of one command are told apart by its argument.
        let name = argument.map_or_else(|| format!("{command}-tab"), |(_, value)| format!("{command}-{value}-tab"));
        let selector = name.clone();
        let frame = if self.is_selected { to_color(colors.tool_window_tab_frame) } else { transparent_black() };
        div()
            .id(ElementId::Name(name.into()))
            .debug_selector(move || selector)
            .flex_none()
            .flex()
            .items_center()
            .h(px(metrics.tool_window_tab_height.get()))
            .px(px(metrics.tool_window_tab_text_inset.get()))
            .border_1()
            .border_color(frame)
            .whitespace_nowrap()
            .text_color(to_color(text_color(CommandDispatcher::is_implemented(app, command), self.is_selected, colors)))
            .on_click(move |_, _, click_app| {
                let arguments =
                    argument.map_or_else(CommandArguments::default, |(argument_name, value)| CommandArguments::default().with(argument_name, value));
                let outcome = CommandDispatcher::run(command, &arguments, click_app);
                tracing::debug!(%command, ?outcome, "tab clicked");
            })
            .child(self.label)
    }
}

/// Returns the color of the text of a tab: red while its command is not implemented, otherwise the brighter one for the selected tab (THEMEDARK-503).
const fn text_color(is_implemented: bool, is_selected: bool, colors: &ThemeColors) -> ThemeColor {
    match (is_implemented, is_selected) {
        (false, _) => colors.not_implemented_text,
        (true, true) => colors.text_primary,
        (true, false) => colors.text_dim,
    }
}

/// Returns the tab strip of a tool window with `tabs` from left to right. What does not fit is cut off at the right.
pub fn tool_window_tabs(tabs: Vec<ToolWindowTab>, app: &App) -> Div {
    let height = ActiveTheme::of(app).metrics.tool_window_tab_height.get();
    div().flex().flex_row().items_center().h(px(height)).flex_none().overflow_hidden().children(tabs)
}

/// Returns the tabs of a tab strip as state, in the order they are drawn: the command of each tab, its text, whether it is the selected one and whether its
/// command is implemented (NOTDONE-006).
pub fn tool_window_tabs_state(tabs: &[ToolWindowTab], app: &App) -> Value {
    Value::Array(tabs.iter().map(|tab| tab.state(app)).collect())
}

#[cfg(test)]
#[path = "../tests/unit/tool_window_tabs.rs"]
mod tests;
