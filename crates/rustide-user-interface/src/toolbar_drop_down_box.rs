//! The [`ToolbarDropDownBox`] type.

use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString, StatefulInteractiveElement, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::LogicalPixels;
use serde_json::{Value, json};

use crate::{ActiveTheme, CommandDispatcher, TooltipMemory, icon, to_color};

/// The width of the part with the arrow at the right end.
const ARROW_WIDTH: f32 = 16.0;

/// A drop-down box of a toolbar: the value chosen, and an arrow. Its command opens the list to choose from (THEMEDARK-042, THEMEDARK-200).
///
/// While the command is not implemented, the value is drawn in the not-implemented red and the arrow under its wash (NOTDONE-003).
#[derive(Debug, Clone, IntoElement)]
pub struct ToolbarDropDownBox {
    /// The command.
    command: CommandId,
    /// The value shown.
    text: SharedString,
    /// The tooltip text.
    tooltip: SharedString,
    /// How wide the box is, with its border. It never shrinks.
    width: LogicalPixels,
}

impl ToolbarDropDownBox {
    /// Creates a box `width` wide that shows `text` and runs `command`, with the tooltip `tooltip`.
    pub fn new(command: CommandId, text: impl Into<SharedString>, tooltip: impl Into<SharedString>, width: LogicalPixels) -> Self {
        Self { command, text: text.into(), tooltip: tooltip.into(), width }
    }

    /// Returns the box as state: its command, its value, its tooltip, and whether its command is implemented and enabled (NOTDONE-006).
    pub(crate) fn state(&self, app: &App) -> Value {
        json!({
            "kind": "dropDownBox",
            "command": self.command.as_str(),
            "text": self.text.as_ref(),
            "tooltip": self.tooltip.as_ref(),
            "isImplemented": CommandDispatcher::is_implemented(app, self.command),
            "isEnabled": CommandDispatcher::is_enabled(app, self.command),
        })
    }
}

impl RenderOnce for ToolbarDropDownBox {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let command = self.command;
        let (is_enabled, is_implemented) = (CommandDispatcher::is_enabled(app, command), CommandDispatcher::is_implemented(app, command));
        let text_color = match (is_implemented, is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, true) => colors.text_primary,
            (true, false) => colors.text_disabled,
        };
        let memory = window.use_keyed_state(format!("{command}-memory"), app, |_, _| TooltipMemory::new(Rc::default()));
        let pressed = memory.clone();
        let hover_fill = to_color(colors.toolbar_box_hover_fill);
        let wash = to_color(colors.not_implemented_icon_wash);
        let arrow = div()
            .relative()
            .w(px(ARROW_WIDTH))
            .flex_none()
            .flex()
            .items_center()
            .child(icon("dropdown-arrow", window))
            .when(!is_implemented, |arrow| arrow.child(div().absolute().inset_0().bg(wash)));
        let tooltip = memory.read(app).tooltip(self.tooltip);
        div()
            .id(ElementId::Name(format!("{command}-button").into()))
            .debug_selector(move || format!("{command}-button"))
            .capture_any_mouse_down(move |_, _, press_app| TooltipMemory::press(&pressed, press_app))
            .relative()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .w(px(self.width.get()))
            .h(px(metrics.toolbar_box_height.get()))
            .bg(to_color(colors.toolbar_box_fill))
            .border_1()
            .border_color(to_color(colors.toolbar_box_border))
            .pl(px(metrics.toolbar_box_text_inset.get()))
            .text_color(to_color(text_color))
            .when_some(tooltip, StatefulInteractiveElement::tooltip)
            .when(is_enabled, |enabled| {
                enabled.hover(move |style| style.bg(hover_fill)).on_click(move |_, _, click_app| {
                    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), click_app);
                    tracing::debug!(%command, ?outcome, "toolbar drop-down box clicked");
                })
            })
            .child(div().flex_1().min_w_0().truncate().child(self.text))
            .child(arrow)
            .child(TooltipMemory::render_recorder(&memory, app))
    }
}
