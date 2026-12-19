//! The [`ToolbarSearchBox`] type.

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::LogicalPixels;
use serde_json::{Value, json};

use crate::{ActiveTheme, CommandDispatcher, icon, to_color};

/// The search box at the right end of a toolbar: what can be searched for, and a magnifier. Its command gives it the focus. In a narrow window it is the first
/// control to shrink, and the only one (ERRORLIST-002).
///
/// No tool window searches from its toolbar yet, so the box shows its placeholder only, in the not-implemented red while its command is not implemented
/// (NOTDONE-003).
#[derive(Debug, Clone, IntoElement)]
pub struct ToolbarSearchBox {
    /// The command.
    command: CommandId,
    /// What the empty box says.
    placeholder: SharedString,
    /// How wide the box is where there is room.
    width: LogicalPixels,
}

impl ToolbarSearchBox {
    /// Creates a box up to `width` wide that says `placeholder` and runs `command`.
    pub fn new(command: CommandId, placeholder: impl Into<SharedString>, width: LogicalPixels) -> Self {
        Self { command, placeholder: placeholder.into(), width }
    }

    /// Returns the box as state: its command, its placeholder, and whether its command is implemented and enabled (NOTDONE-006).
    pub(crate) fn state(&self, app: &App) -> Value {
        json!({
            "kind": "searchBox",
            "command": self.command.as_str(),
            "text": self.placeholder.as_ref(),
            "isImplemented": CommandDispatcher::is_implemented(app, self.command),
            "isEnabled": CommandDispatcher::is_enabled(app, self.command),
        })
    }
}

impl RenderOnce for ToolbarSearchBox {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let command = self.command;
        let (is_enabled, is_implemented) = (CommandDispatcher::is_enabled(app, command), CommandDispatcher::is_implemented(app, command));
        let text_color = if is_implemented { colors.text_secondary } else { colors.not_implemented_text };
        let hover_fill = to_color(colors.search_box_hover_fill);
        let wash = to_color(colors.not_implemented_icon_wash);
        let magnifier = div()
            .relative()
            .flex_none()
            .w(px(metrics.search_box_button_width.get()))
            .child(icon("search", window))
            .when(!is_implemented, |glyph| glyph.child(div().absolute().inset_0().bg(wash)));
        div()
            .id(ElementId::Name(format!("{command}-button").into()))
            .debug_selector(move || format!("{command}-button"))
            .ml_auto()
            .flex_shrink(1.0)
            .w(px(self.width.get()))
            .min_w(px(metrics.toolbar_search_box_minimum_width.get()))
            .h(px(metrics.toolbar_box_height.get()))
            .flex()
            .flex_row()
            .items_center()
            .bg(to_color(colors.search_box_fill))
            .border_1()
            .border_color(to_color(colors.search_box_border))
            .pl(px(metrics.search_box_text_inset.get()))
            .text_color(to_color(text_color))
            .when(is_enabled, |enabled| {
                enabled.hover(move |style| style.bg(hover_fill)).on_click(move |_, _, click_app| {
                    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), click_app);
                    tracing::debug!(%command, ?outcome, "toolbar search box clicked");
                })
            })
            .child(div().flex_1().min_w_0().truncate().child(self.placeholder))
            .child(magnifier)
    }
}
