//! The [`TooltipView`] type.

use gpui::{AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div, px};

use crate::{ActiveTheme, to_color};

/// A tooltip: one line of dark text in a light box with a gray border (MAINWIN-042, THEMEDARK-105).
#[derive(Debug, Clone)]
pub struct TooltipView {
    /// The text.
    text: SharedString,
}

impl TooltipView {
    /// Returns a tooltip builder that shows `text`, for gpui's `tooltip` method.
    pub fn builder(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, app| app.new(|_| Self { text: text.clone() }).into()
    }
}

impl Render for TooltipView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        div()
            .flex()
            .items_center()
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(theme.colors.tooltip_fill))
            .border_1()
            .border_color(to_color(theme.colors.tooltip_border))
            .text_color(to_color(theme.colors.tooltip_text))
            .h(px(metrics.tooltip_height.get()))
            .px(px(metrics.tooltip_text_inset.get()))
            .whitespace_nowrap()
            .child(self.text.clone())
    }
}
