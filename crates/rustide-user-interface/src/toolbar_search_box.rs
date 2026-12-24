//! The [`ToolbarSearchBox`] type.

use gpui::{
    App, Div, ElementId, Entity, Focusable as _, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, RenderOnce, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{LogicalPixels, Theme};
use serde_json::{Value, json};

use crate::{ActiveTheme, CommandDispatcher, TextField, ToolWindowId, icon, to_color, to_pixels};

/// The search box at the right end of a toolbar, or at its place among the others ([`Self::in_its_place`]): a text, and a magnifier. In a narrow window it is
/// the first control to shrink, and the only one (ERRORLIST-002).
///
/// The text is that of a [`TextField`] of the window, which runs the command with what is typed ([`Self::with_field`]). Without one the box shows its
/// placeholder only, in the not-implemented red while its command is not implemented (NOTDONE-003), and a click runs the command.
#[derive(Debug, Clone, IntoElement)]
pub struct ToolbarSearchBox {
    /// The command.
    pub(crate) command: CommandId,
    /// What the empty box says.
    placeholder: SharedString,
    /// How wide the box is where there is room.
    width: LogicalPixels,
    /// The text.
    field: Option<Entity<TextField>>,
    /// Whether a cross that empties the box stands in place of the magnifier while there is a text.
    has_cross: bool,
    /// Whether the box stands where it is among the controls, and not at the right end.
    is_in_its_place: bool,
    /// The tool window whose toolbar it is in, if its command acts on that one of several.
    pub(crate) tool_window: Option<ToolWindowId>,
}

impl ToolbarSearchBox {
    /// Creates a box up to `width` wide that says `placeholder` and runs `command`.
    pub fn new(command: CommandId, placeholder: impl Into<SharedString>, width: LogicalPixels) -> Self {
        Self { command, placeholder: placeholder.into(), width, field: None, has_cross: false, is_in_its_place: false, tool_window: None }
    }

    /// Returns the box as one that the user types into: with the text of `field`, which belongs to the window and tells it what is typed.
    #[must_use]
    pub fn with_field(mut self, field: Entity<TextField>) -> Self {
        self.field = Some(field);
        self
    }

    /// Returns the box as one with a cross in place of the magnifier while there is a text (FINDREF-019). A click on it runs the command with an empty `text`,
    /// and the focus is in the box then.
    #[must_use]
    pub const fn with_cross(mut self) -> Self {
        self.has_cross = true;
        self
    }

    /// Returns the box as one that stands right behind the control before it, or at the left end when it is the first, for a toolbar that begins with it
    /// (DEBUGRUN-111).
    #[must_use]
    pub const fn in_its_place(mut self) -> Self {
        self.is_in_its_place = true;
        self
    }

    /// Returns how wide the box is where there is room.
    pub(crate) const fn width(&self) -> LogicalPixels {
        self.width
    }

    /// Returns the box `width` wide.
    #[must_use]
    pub(crate) fn resized(mut self, width: Pixels) -> Self {
        self.width = LogicalPixels::new(width.as_f32());
        self
    }

    /// Returns the box as state: its command, its placeholder, and whether its command is implemented and enabled (NOTDONE-006).
    pub(crate) fn state(&self, app: &App) -> Value {
        json!({
            "kind": "searchBox",
            "command": self.command.as_str(),
            "text": self.placeholder.as_ref(),
            "isImplemented": CommandDispatcher::is_implemented(app, self.command),
            "isEnabled": CommandDispatcher::is_enabled_in(app, self.command, self.tool_window),
        })
    }
}

impl RenderOnce for ToolbarSearchBox {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let command = self.command;
        let (is_enabled, is_implemented) = (CommandDispatcher::is_enabled_in(app, command, self.tool_window), CommandDispatcher::is_implemented(app, command));
        let text_color = if is_implemented { colors.text_secondary } else { colors.not_implemented_text };
        let hover_fill = to_color(colors.search_box_hover_fill);
        let wash = to_color(colors.not_implemented_icon_wash);
        let field = self.field;
        let state = field.as_ref().map(|shown| (shown.focus_handle(app).is_focused(window), shown.read(app).text().is_empty()));
        let (fill, border) = match state {
            Some((true, _)) => (colors.search_box_focused_fill, colors.search_box_focused_border),
            Some((false, false)) => (colors.search_box_with_text_fill, colors.search_box_border),
            Some((false, true)) | None => (colors.search_box_fill, colors.search_box_border),
        };
        let placeholder = matches!(state, Some((false, true)) | None).then_some(self.placeholder);
        let button_width = px(metrics.search_box_button_width.get());
        let end = if self.has_cross && matches!(state, Some((_, false))) {
            cross(command, window).w(button_width).into_any_element()
        } else {
            let magnifier = div().relative().flex_none().w(button_width).child(icon("search", window));
            magnifier.when(!is_implemented, |glyph| glyph.child(div().absolute().inset_0().bg(wash))).into_any_element()
        };
        div()
            .id(ElementId::Name(format!("{command}-button").into()))
            .debug_selector(move || format!("{command}-button"))
            .when(!self.is_in_its_place, Styled::ml_auto)
            .flex_shrink(1.0)
            .w(px(self.width.get()))
            .min_w(px(metrics.toolbar_search_box_minimum_width.get()))
            .h(px(metrics.toolbar_box_height.get()))
            .flex()
            .flex_row()
            .items_center()
            .bg(to_color(fill))
            .border_1()
            .border_color(to_color(border))
            .pl(px(metrics.search_box_text_inset.get()))
            .text_color(to_color(text_color))
            .map(|search_box| match field {
                Some(shown) => with_text(search_box, shown, placeholder, &theme),
                None => search_box
                    .when(is_enabled, |enabled| enabled.on_click(move |_, _, click_app| press_box(command, click_app)))
                    .child(div().flex_1().min_w_0().truncate().children(placeholder)),
            })
            .when(is_enabled, |enabled| enabled.hover(move |style| style.bg(hover_fill)))
            .child(end)
    }
}

/// Returns `search_box` with the text of `field`, under `placeholder` if there is one. A press anywhere in the box gives the field the focus.
fn with_text(search_box: Stateful<Div>, field: Entity<TextField>, placeholder: Option<SharedString>, theme: &Theme) -> Stateful<Div> {
    let shown_placeholder = placeholder.map(|text| div().absolute().inset_0().flex().items_center().overflow_hidden().whitespace_nowrap().child(text));
    let text = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .line_height(to_pixels(theme.metrics.search_box_caret_height))
        .child(div().size_full().text_color(to_color(theme.colors.search_box_text)).child(field.clone()))
        .children(shown_placeholder);
    let pressed = move |_: &_, window: &mut Window, app: &mut App| {
        if !window.default_prevented() {
            window.focus(&field.focus_handle(app), app);
            window.prevent_default();
        }
    };
    search_box.on_mouse_down(MouseButton::Left, pressed).child(text)
}

/// Returns the cross that empties the box of `command`. The press before the click gives the box the focus.
fn cross(command: CommandId, window: &mut Window) -> Stateful<Div> {
    div()
        .id(ElementId::Name(format!("{command}-clear").into()))
        .debug_selector(move || format!("{command}-clear"))
        .flex_none()
        .child(icon("close", window))
        .on_click(move |_, _, app| {
            let outcome = CommandDispatcher::run(command, &CommandArguments::default().with("text", ""), app);
            tracing::debug!(%command, ?outcome, "cross of a toolbar search box clicked");
        })
}

/// Runs `command`, for a box that nobody types into.
fn press_box(command: CommandId, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
    tracing::debug!(%command, ?outcome, "toolbar search box clicked");
}
