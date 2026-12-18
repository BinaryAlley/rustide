//! The [`DialogButton`] type: a labelled button at the bottom of a dialog (EDITOR-121).

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use rustide_commands::{CommandArguments, CommandId};

use crate::{ActiveTheme, CommandDispatcher, to_color};

/// Whether a dialog button is the default one, which Enter presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogButtonRole {
    /// The default button, drawn with a light border.
    Default,
    /// Any other button.
    Plain,
}

/// A labelled dialog button that runs a command with fixed arguments when clicked.
#[derive(Debug, Clone, IntoElement)]
pub(crate) struct DialogButton {
    /// The text on the button, which also names its element.
    label: &'static str,
    /// The command the button runs.
    command: CommandId,
    /// The arguments it runs the command with.
    arguments: CommandArguments,
    /// Whether it is the default button.
    role: DialogButtonRole,
}

impl DialogButton {
    /// Creates a button labelled `label` that runs `command` with `arguments`.
    pub(crate) const fn new(label: &'static str, command: CommandId, arguments: CommandArguments, role: DialogButtonRole) -> Self {
        Self { label, command, arguments, role }
    }
}

impl RenderOnce for DialogButton {
    fn render(self, _window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let command = self.command;
        let arguments = self.arguments;
        let selector = format!("dialog-button-{}", self.label);
        let button = div()
            .id(ElementId::Name(selector.clone().into()))
            .debug_selector(|| selector)
            .w(px(metrics.dialog_button_width.get()))
            .h(px(metrics.dialog_button_height.get()))
            .flex()
            .items_center()
            .justify_center()
            .text_color(to_color(colors.text_primary))
            .child(self.label)
            .on_click(move |_, _, click_app| {
                let outcome = CommandDispatcher::run(command, &arguments, click_app);
                tracing::debug!(%command, ?outcome, "dialog button clicked");
            });
        match self.role {
            DialogButtonRole::Default => {
                button.bg(to_color(colors.dialog_default_button_fill)).border_1().border_color(to_color(colors.dialog_default_button_border))
            }
            DialogButtonRole::Plain => button.bg(to_color(colors.dialog_button_fill)),
        }
    }
}
