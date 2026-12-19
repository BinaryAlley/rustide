//! The [`DialogButton`] type: a labelled button at the bottom of a dialog (EDITOR-121).

use gpui::{
    App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{LogicalPixels, Theme};

use crate::{ActiveTheme, CommandDispatcher, text_measure::text_width, to_color};

/// Whether a dialog button is the default one, which Enter presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogButtonRole {
    /// The default button, drawn with a light border.
    Default,
    /// Any other button.
    Plain,
}

/// A labelled dialog button that runs a command with fixed arguments when clicked. It is as wide as its label needs, and drawn with an outline while it has the
/// focus. While its command is not implemented, the label is red, and a click says so. A button without arguments is disabled, and does nothing when it is
/// clicked, while its command is ([`CommandDispatcher::is_enabled`]); one with arguments says itself what to act on. Pressing it with a key is up to the
/// dialog, which knows what each key means ([`crate::DialogKey`]).
#[derive(Debug, Clone, IntoElement)]
pub struct DialogButton {
    /// The text on the button, which also names its element.
    label: SharedString,
    /// The command the button runs.
    command: CommandId,
    /// The arguments it runs the command with.
    arguments: CommandArguments,
    /// Whether it is the default button.
    role: DialogButtonRole,
    /// The button's focus.
    focus_handle: FocusHandle,
    /// The width it has at least, if that is not the one of the theme's dialogs.
    minimum_width: Option<LogicalPixels>,
    /// The name of its element, if the label is not enough.
    selector: Option<SharedString>,
    /// Whether the dialog lets it be pressed now.
    is_enabled: bool,
}

impl DialogButton {
    /// Creates a button labelled `label` that runs `command` with `arguments`.
    pub const fn new(label: SharedString, command: CommandId, arguments: CommandArguments, role: DialogButtonRole, focus_handle: FocusHandle) -> Self {
        Self { label, command, arguments, role, focus_handle, minimum_width: None, selector: None, is_enabled: true }
    }

    /// Returns it at least `minimum_width` wide.
    #[must_use]
    pub const fn with_minimum_width(mut self, minimum_width: LogicalPixels) -> Self {
        self.minimum_width = Some(minimum_width);
        self
    }

    /// Returns it with its element named `selector`, for a button that is not one of those at the bottom of the dialog.
    #[must_use]
    pub fn with_selector(mut self, selector: impl Into<SharedString>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    /// Returns it disabled unless it `is_enabled`, whatever its command says, for a dialog with a reason of its own.
    #[must_use]
    pub const fn enabled_when(mut self, is_enabled: bool) -> Self {
        self.is_enabled = is_enabled;
        self
    }

    /// Returns how wide the button labelled `label` is in `theme`.
    pub fn width(label: &str, theme: &Theme, window: &Window) -> Pixels {
        let metrics = &theme.metrics;
        let needed = text_width(window, theme, label).ceil() + px(2.0 * metrics.dialog_button_padding.get());
        needed.max(px(metrics.dialog_button_width.get()))
    }
}

impl RenderOnce for DialogButton {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let colors = &theme.colors;
        let command = self.command;
        let arguments = self.arguments;
        let selector = self.selector.unwrap_or_else(|| format!("dialog-button-{}", self.label).into());
        let is_implemented = CommandDispatcher::is_implemented(app, command);
        let can_run = !is_implemented || !arguments.is_empty() || CommandDispatcher::is_enabled(app, command);
        let is_enabled = self.is_enabled && can_run;
        let (fill, border) = match self.role {
            DialogButtonRole::Default | DialogButtonRole::Plain if !is_enabled => {
                (colors.dialog_disabled_button_fill, to_color(colors.dialog_disabled_button_border))
            }
            DialogButtonRole::Default => (colors.dialog_default_button_fill, to_color(colors.dialog_default_button_border)),
            DialogButtonRole::Plain => (colors.dialog_button_fill, transparent_black()),
        };
        let text = match (is_implemented, is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, false) => colors.dialog_disabled_button_text,
            (true, true) => colors.text_primary,
        };
        let border = if self.focus_handle.is_focused(window) { to_color(colors.focus_outline) } else { border };
        let width = Self::width(&self.label, &theme, window).max(self.minimum_width.map_or(px(0.0), |minimum| px(minimum.get())));
        // gpui clicks the focused element itself when Enter or Space is released, also when the key went down before the dialog opened (QUESTION-026). So the
        // focus is on this element, and the click on the one inside it.
        div().track_focus(&self.focus_handle).w(width).h(px(theme.metrics.dialog_button_height.get())).min_w_0().child(
            div()
                .id(ElementId::Name(selector.clone()))
                .debug_selector(move || selector.to_string())
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(to_color(fill))
                .border_1()
                .border_color(border)
                .text_color(to_color(text))
                .child(div().min_w_0().truncate().child(self.label))
                .when(is_enabled, |button| {
                    button.on_click(move |_, _, click_app| {
                        let outcome = CommandDispatcher::run(command, &arguments, click_app);
                        tracing::debug!(%command, ?outcome, "dialog button clicked");
                    })
                }),
        )
    }
}
