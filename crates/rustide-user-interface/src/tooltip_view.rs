//! The [`TooltipView`] type.

use gpui::{AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div, px};

use crate::{ActiveTheme, to_color};

/// A tooltip: one line of text in a small box.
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
        div()
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(theme.colors.menu_fill))
            .border_1()
            .border_color(to_color(theme.colors.menu_border))
            .text_color(to_color(theme.colors.text_secondary))
            .px(px(6.0))
            .py(px(3.0))
            .child(self.text.clone())
    }
}
