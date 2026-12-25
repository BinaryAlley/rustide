//! The tab in the strip above what is embedded in an editor, which a peek view and an embedded box share (PEEK-009, BREAKPOINT-091).

use std::{fmt, rc::Rc};

use gpui::{App, Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, TooltipView, icon, to_color, to_pixels};

/// A button on the tab in the strip above what is embedded in an editor.
#[derive(Clone)]
pub struct EmbeddedTabButton {
    /// What tests find it by.
    name: &'static str,
    /// The name of its icon.
    icon: &'static str,
    /// What it says while the pointer is on it.
    tooltip: &'static str,
    /// Runs its command.
    press: Rc<dyn Fn(&mut App)>,
}

impl fmt::Debug for EmbeddedTabButton {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("EmbeddedTabButton").field("name", &self.name).finish_non_exhaustive()
    }
}

impl EmbeddedTabButton {
    /// Creates a button that tests find as `name`, with the icon called `icon` and `tooltip`. A click calls `press`, which runs its command.
    pub fn new(name: &'static str, icon: &'static str, tooltip: &'static str, press: impl Fn(&mut App) + 'static) -> Self {
        Self { name, icon, tooltip, press: Rc::new(press) }
    }
}

/// Returns the strip above what is embedded in an editor, with its content at the right end: what an [`EmbeddedStrip`](crate::EmbeddedStrip) draws.
pub fn embedded_strip_row(theme: &Theme) -> Div {
    let fonts = &theme.fonts;
    div().size_full().flex().items_center().justify_end().font_family(fonts.user_interface_family).text_size(to_pixels(fonts.user_interface_size))
}

/// Returns the tab in that strip, which tests find as `name`: `title` and then `buttons`.
pub fn embedded_tab(
    name: &'static str,
    title: SharedString,
    buttons: impl IntoIterator<Item = EmbeddedTabButton>,
    window: &Window,
    app: &App,
) -> Stateful<Div> {
    let theme = ActiveTheme::of(app);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let frame = to_pixels(metrics.embedded_editor_frame);
    let draw = |button: EmbeddedTabButton| {
        div()
            .id(button.name)
            .debug_selector(move || button.name.to_owned())
            .flex_none()
            .tooltip(TooltipView::builder(button.tooltip))
            .child(icon(button.icon, window))
            .on_click(move |_, _, click_app| (button.press)(click_app))
    };
    div()
        .id(name)
        .debug_selector(move || name.to_owned())
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .gap(to_pixels(metrics.peek_tab_button_gap))
        .px(to_pixels(metrics.peek_tab_text_inset))
        .bg(to_color(colors.peek_tab_fill))
        .border_t(frame)
        .border_l(frame)
        .border_r(frame)
        .border_color(to_color(colors.embedded_editor_frame))
        .text_color(to_color(colors.peek_tab_text))
        .child(title)
        .children(buttons.into_iter().map(draw))
}
