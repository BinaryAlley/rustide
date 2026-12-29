//! The [`ToolbarDropDownBox`] type.

use std::{fmt, rc::Rc};

use gpui::{
    App, Bounds, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString, StatefulInteractiveElement,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::LogicalPixels;
use serde_json::{Value, json};

use crate::{ActiveTheme, CommandDispatcher, ToolWindowId, ToolbarButtonBounds, TooltipMemory, icon, text_width, to_color, to_pixels};

/// The width of the part with the arrow at the right end.
const ARROW_WIDTH: f32 = 16.0;

/// A drop-down box of a toolbar: the value chosen, and an arrow, after a text if it has one (THEMEDARK-042, THEMEDARK-200). A click runs its command, or opens
/// a list whose rows run the command with what they stand for ([`Self::opening`]).
///
/// While the command is not implemented, the value is drawn in the not-implemented red and the arrow under its wash (NOTDONE-003).
#[derive(Debug, Clone, IntoElement)]
pub struct ToolbarDropDownBox {
    /// The command.
    pub(crate) command: CommandId,
    /// The value shown.
    text: SharedString,
    /// The tooltip text.
    tooltip: SharedString,
    /// How wide the box is, with its border.
    width: LogicalPixels,
    /// How narrow it gets where there is less room, or `None` when it never shrinks.
    minimum_width: Option<LogicalPixels>,
    /// The text before the box.
    label: Option<SharedString>,
    /// The name of the box for tests, when it is not the one of its command.
    debug_name: Option<&'static str>,
    /// What opens its list, when its command needs to know what was chosen from it.
    list: Option<ToolbarBoxList>,
    /// The tool window whose toolbar it is in, if its command acts on that one of several.
    pub(crate) tool_window: Option<ToolWindowId>,
    /// Whether its list is open, which draws the box with the fill and border of THEMEDARK-201.
    pub(crate) is_open: bool,
    /// The space before the box from the left, for a gap after what stands before it.
    left_margin: Option<LogicalPixels>,
}

/// Opens the list of a drop-down box.
type ListOpener = Rc<dyn Fn(&mut Window, &mut App)>;

/// What opens the list of a drop-down box.
#[derive(Clone)]
struct ToolbarBoxList {
    /// Where the box records the bounds it is drawn at, so that the list can hang from it.
    bounds: ToolbarButtonBounds,
    /// Opens the list.
    open: ListOpener,
}

impl fmt::Debug for ToolbarBoxList {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ToolbarBoxList").field("bounds", &self.bounds).finish_non_exhaustive()
    }
}

impl ToolbarDropDownBox {
    /// Creates a box `width` wide that shows `text` and runs `command`, with the tooltip `tooltip`.
    pub fn new(command: CommandId, text: impl Into<SharedString>, tooltip: impl Into<SharedString>, width: LogicalPixels) -> Self {
        Self {
            command,
            text: text.into(),
            tooltip: tooltip.into(),
            width,
            minimum_width: None,
            label: None,
            debug_name: None,
            list: None,
            tool_window: None,
            is_open: false,
            left_margin: None,
        }
    }

    /// Returns the box with `label` before it. The tests of its window find the box as `debug_name`.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<SharedString>, debug_name: &'static str) -> Self {
        self.label = Some(label.into());
        self.debug_name = Some(debug_name);
        self
    }

    /// Returns the box drawn with its list open, or closed (THEMEDARK-201).
    #[must_use]
    pub const fn open_when(mut self, is_open: bool) -> Self {
        self.is_open = is_open;
        self
    }

    /// Returns the box with `margin` of space before it.
    #[must_use]
    pub const fn with_left_margin(mut self, margin: LogicalPixels) -> Self {
        self.left_margin = Some(margin);
        self
    }

    /// Returns the box as one that gets narrower, down to `minimum_width`, before anything of the toolbar is cut off.
    #[must_use]
    pub const fn shrinking_to(mut self, minimum_width: LogicalPixels) -> Self {
        self.minimum_width = Some(minimum_width);
        self
    }

    /// Returns the box as one that calls `open` when it is clicked, instead of running its command. It records where it is in `bounds`, so that the list can
    /// hang from it.
    #[must_use]
    pub fn opening(mut self, bounds: ToolbarButtonBounds, open: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.list = Some(ToolbarBoxList { bounds, open: Rc::new(open) });
        self
    }

    /// Records `bounds` as where the box is, for a list that hangs from it.
    pub(crate) fn record_bounds(&self, bounds: Bounds<Pixels>) {
        if let Some(list) = &self.list {
            list.bounds.set(Some(bounds));
        }
    }

    /// Returns the box as state: its command, its label, its value, its tooltip, whether its list is open, and whether its command is implemented and enabled
    /// (NOTDONE-006, BUILDCONFIG-060).
    pub(crate) fn state(&self, app: &App) -> Value {
        json!({
            "kind": "dropDownBox",
            "command": self.command.as_str(),
            "label": CommandDispatcher::label(app, self.command).as_ref(),
            "text": self.text.as_ref(),
            "tooltip": self.tooltip.as_ref(),
            "isOpen": self.is_open,
            "isImplemented": CommandDispatcher::is_implemented(app, self.command),
            "isEnabled": CommandDispatcher::is_enabled_in(app, self.command, self.tool_window),
        })
    }
}

impl RenderOnce for ToolbarDropDownBox {
    #[expect(
        clippy::too_many_lines,
        reason = "one box's colors, width, tooltip, hover, click and optional label are set up in order, which reads best in one place"
    )]
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = ActiveTheme::of(app);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let command = self.command;
        let (is_enabled, is_implemented) = (CommandDispatcher::is_enabled_in(app, command, self.tool_window), CommandDispatcher::is_implemented(app, command));
        let text_color = match (is_implemented, is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, true) => colors.text_primary,
            (true, false) => colors.text_disabled,
        };
        let bounds = self.list.as_ref().map_or_default(|list| Rc::clone(&list.bounds));
        let memory = window.use_keyed_state(format!("{command}-memory"), app, |_, _| TooltipMemory::new(bounds));
        let pressed = memory.clone();
        let hover_fill = to_color(colors.toolbar_box_hover_fill);
        let wash = (!is_implemented).then(|| to_color(colors.not_implemented_icon_wash));
        let is_empty_disabled = !is_enabled && self.text.is_empty();
        let fill = if self.is_open {
            colors.toolbar_box_hover_fill
        } else if is_empty_disabled {
            colors.toolbar_box_empty_fill
        } else {
            colors.toolbar_box_fill
        };
        let border = if self.is_open {
            colors.toolbar_box_open_border
        } else if is_empty_disabled {
            colors.toolbar_box_empty_border
        } else {
            colors.toolbar_box_border
        };
        let tooltip = memory.read(app).tooltip(self.tooltip);
        let debug_name = self.debug_name.map_or_else(|| format!("{command}-button"), ToOwned::to_owned);
        let label_width = self.label.as_ref().map(|label| text_width(window, &theme, label) + px(metrics.toolbar_box_text_inset.get()));
        let list = self.list;
        let drop_down_box = div()
            .id(ElementId::Name(format!("{command}-button").into()))
            .debug_selector(move || debug_name)
            .capture_any_mouse_down(move |_, _, press_app| TooltipMemory::press(&pressed, press_app))
            .relative()
            .map(|sized| match self.minimum_width {
                Some(minimum_width) => sized.flex_shrink(1.0).min_w(px(minimum_width.get())),
                None => sized.flex_none(),
            })
            .flex()
            .flex_row()
            .items_center()
            .w(px(self.width.get()))
            .h(px(metrics.toolbar_box_height.get()))
            .bg(to_color(fill))
            .border_1()
            .border_color(to_color(border))
            .pl(px(metrics.toolbar_box_text_inset.get()))
            .text_color(to_color(text_color))
            .when_some(tooltip, StatefulInteractiveElement::tooltip)
            .when(is_enabled && !self.is_open, |enabled| enabled.hover(move |style| style.bg(hover_fill)))
            .when(is_enabled, |enabled| enabled.on_click(move |_, click_window, click_app| press_box(command, list.as_ref(), click_window, click_app)))
            .child(div().flex_1().min_w_0().truncate().child(self.text))
            .child(arrow(wash, window))
            .child(TooltipMemory::render_recorder(&memory, app));
        let drop_down_box = match self.left_margin {
            Some(margin) => drop_down_box.ml(to_pixels(margin)),
            None => drop_down_box,
        };
        let Some(label) = self.label else { return drop_down_box.into_any_element() };
        // Its share of the toolbar is worked out here, because a box inside another one does not say how narrow it can get.
        let box_width = self.minimum_width.unwrap_or(self.width);
        div()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink(1.0)
            .min_w(label_width.unwrap_or_default() + px(box_width.get()))
            .child(div().flex_none().w(label_width.unwrap_or_default()).whitespace_nowrap().text_color(to_color(colors.text_primary)).child(label))
            .child(drop_down_box)
            .into_any_element()
    }
}

/// Returns the part with the arrow, under `wash` if there is one.
fn arrow(wash: Option<Hsla>, window: &Window) -> Div {
    div()
        .relative()
        .w(px(ARROW_WIDTH))
        .flex_none()
        .flex()
        .items_center()
        .child(icon("dropdown-arrow", window))
        .when_some(wash, |washed, color| washed.child(div().absolute().inset_0().bg(color)))
}

/// Opens `list`, or runs `command` for a box without one.
fn press_box(command: CommandId, list: Option<&ToolbarBoxList>, window: &mut Window, app: &mut App) {
    if let Some(opened) = list {
        (opened.open)(window, app);
        return;
    }
    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
    tracing::debug!(%command, ?outcome, "toolbar drop-down box clicked");
}
