//! The [`DialogButton`] type: a labelled button at the bottom of a dialog (EDITOR-121).

use std::{fmt, rc::Rc};

use gpui::{
    App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{LogicalPixels, Theme};

use crate::{ActiveTheme, CommandDispatcher, text_measure::text_width, to_color, to_pixels};

/// What a dialog button is among those beside it, which says how it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogButtonRole {
    /// The default button, which Enter presses, drawn with a light border.
    Default,
    /// The button in the accent color, without a border, of a window or a part of one that is no dialog (BREAKPOINT-090, FINDFILES-004).
    Accent,
    /// Any other button.
    Plain,
}

/// A labelled dialog button that runs a command with fixed arguments when clicked. It is as wide as its label needs, and drawn with an outline while it has the
/// focus. While its command is not implemented, the label is red, and a click says so. A button without arguments is disabled, and does nothing when it is
/// clicked, while its command is ([`CommandDispatcher::is_enabled`]); one with arguments says itself what to act on. Pressing it with a key is up to the
/// dialog, which knows what each key means ([`crate::DialogKey`]).
#[derive(Clone, IntoElement)]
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
    /// How wide and tall it is, when that depends neither on its label nor on the theme's dialogs.
    size: Option<(LogicalPixels, LogicalPixels)>,
    /// The name of its element, if the label is not enough.
    selector: Option<SharedString>,
    /// Whether the dialog lets it be pressed now.
    is_enabled: bool,
    /// What the window that the button is in does when it is clicked, when that is more than running the command.
    press: Option<ButtonPress>,
}

/// What a click on a [`DialogButton`] does instead of running its command.
type ButtonPress = Rc<dyn Fn(&mut Window, &mut App)>;

impl fmt::Debug for DialogButton {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DialogButton")
            .field("label", &self.label)
            .field("command", &self.command)
            .field("arguments", &self.arguments)
            .field("role", &self.role)
            .field("is_enabled", &self.is_enabled)
            .finish_non_exhaustive()
    }
}

impl DialogButton {
    /// Creates a button labelled `label` that runs `command` with `arguments`.
    pub const fn new(label: SharedString, command: CommandId, arguments: CommandArguments, role: DialogButtonRole, focus_handle: FocusHandle) -> Self {
        Self { label, command, arguments, role, focus_handle, minimum_width: None, size: None, selector: None, is_enabled: true, press: None }
    }

    /// Returns it at least `minimum_width` wide.
    #[must_use]
    pub const fn with_minimum_width(mut self, minimum_width: LogicalPixels) -> Self {
        self.minimum_width = Some(minimum_width);
        self
    }

    /// Returns it `width` wide and `height` tall, whatever its label.
    #[must_use]
    pub const fn with_size(mut self, width: LogicalPixels, height: LogicalPixels) -> Self {
        self.size = Some((width, height));
        self
    }

    /// Returns it with its element named `selector`, for a button that is not one of those at the bottom of the dialog.
    #[must_use]
    pub fn with_selector(mut self, selector: impl Into<SharedString>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    /// Returns it as one that calls `press` when it is clicked, for a window that does more than running the command, or whose arguments are only known then.
    /// The window still runs the command (AGENTS.md rule 22), and says itself whether the button is enabled ([`Self::enabled_when`]).
    #[must_use]
    pub fn pressed_by(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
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
        let press = self.press;
        let can_run = !is_implemented || press.is_some() || !arguments.is_empty() || CommandDispatcher::is_enabled(app, command);
        let is_enabled = self.is_enabled && can_run;
        let (fill, border) = match self.role {
            DialogButtonRole::Default | DialogButtonRole::Accent | DialogButtonRole::Plain if !is_enabled => {
                (colors.dialog_disabled_button_fill, to_color(colors.dialog_disabled_button_border))
            }
            DialogButtonRole::Default => (colors.dialog_default_button_fill, to_color(colors.dialog_default_button_border)),
            DialogButtonRole::Accent => (colors.dialog_accent_button_fill, transparent_black()),
            DialogButtonRole::Plain => (colors.dialog_button_fill, transparent_black()),
        };
        let text = match (is_implemented, is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, false) => colors.dialog_disabled_button_text,
            (true, true) => colors.text_primary,
        };
        let is_focused = self.focus_handle.is_focused(window);
        let border = if is_focused { to_color(colors.focus_outline) } else { border };
        // The border of the default button is as light as the outline, so the focus shows as a second one inside it.
        let inner_outline = (is_focused && self.role == DialogButtonRole::Default)
            .then(|| div().absolute().inset_0p5().border_1().border_color(to_color(colors.focus_outline)));
        let (width, height) = self.size.map_or_else(
            || {
                let minimum = self.minimum_width.map_or(px(0.0), to_pixels);
                (Self::width(&self.label, &theme, window).max(minimum), to_pixels(theme.metrics.dialog_button_height))
            },
            |(width, height)| (to_pixels(width), to_pixels(height)),
        );
        // gpui clicks the focused element itself when Enter or Space is released, also when the key went down before the dialog opened (QUESTION-026). So the
        // focus is on this element, and the click on the one inside it.
        div().track_focus(&self.focus_handle).w(width).h(height).min_w_0().child(
            div()
                .id(ElementId::Name(selector.clone()))
                .debug_selector(move || selector.to_string())
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(to_color(fill))
                .border_1()
                .border_color(border)
                .text_color(to_color(text))
                .child(div().min_w_0().truncate().child(self.label))
                .children(inner_outline)
                .when(is_enabled, |button| {
                    button.on_click(move |_, click_window, click_app| {
                        if let Some(press) = &press {
                            press(click_window, click_app);
                            return;
                        }
                        let outcome = CommandDispatcher::run(command, &arguments, click_app);
                        tracing::debug!(%command, ?outcome, "dialog button clicked");
                    })
                }),
        )
    }
}
