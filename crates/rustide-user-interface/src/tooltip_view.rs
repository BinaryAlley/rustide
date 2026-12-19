//! The [`TooltipView`] type.

use gpui::{
    Anchor, AnyView, App, AppContext as _, Bounds, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    Styled as _, Window, anchored, div, point, px, size,
};

use crate::{ActiveTheme, ToolbarButtonBounds, to_color};

/// A tooltip: dark text, one line or more below each other, in a light box with a gray border (MAINWIN-042, THEMEDARK-105).
#[derive(Debug, Clone)]
pub struct TooltipView {
    /// The text.
    text: SharedString,
    /// What the tooltip opens below; `None` when it opens at the pointer.
    target: Option<Bounds<Pixels>>,
}

impl TooltipView {
    /// Returns a tooltip builder that shows `text` at the pointer, for gpui's `tooltip` method.
    pub fn builder(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, app| app.new(|_| Self { text: text.clone(), target: None }).into()
    }

    /// Returns a tooltip builder that shows what `text` returns then below the toolbar button, or another control, drawn at
    /// `button`, with its left edge at the pointer (MAINWIN-042), for gpui's `tooltip` method. Where there is no room below
    /// the button it opens above it, and it never leaves the window.
    pub fn builder_below(text: impl Fn(&App) -> SharedString + 'static, button: ToolbarButtonBounds) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        move |window, app| {
            let left = window.mouse_position().x;
            let target = button.get().map(|bounds| Bounds::new(point(left, bounds.top()), size(px(0.0), bounds.size.height)));
            let text = text(app);
            app.new(|_| Self { text, target }).into()
        }
    }
}

impl Render for TooltipView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        // Each line adds the height of a tooltip with one line, whose border belongs to it.
        let lines: Vec<Div> = self.text.split('\n').map(|line| div().flex_1().flex().items_center().child(line.to_owned())).collect();
        let line_count = f32::from(u16::try_from(lines.len()).unwrap_or(u16::MAX));
        let tooltip = div()
            .debug_selector(|| "tooltip".to_owned())
            .flex()
            .flex_col()
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(theme.colors.tooltip_fill))
            .border_1()
            .border_color(to_color(theme.colors.tooltip_border))
            .text_color(to_color(theme.colors.tooltip_text))
            .h(px(metrics.tooltip_height.get() * line_count))
            .px(px(metrics.tooltip_text_inset.get()))
            .whitespace_nowrap()
            .children(lines);
        match self.target {
            Some(target) => {
                anchored().attach(target, Anchor::BottomLeft).offset(point(px(0.0), px(metrics.tooltip_gap.get()))).child(tooltip).into_any_element()
            }
            None => tooltip.into_any_element(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/tooltip_view.rs"]
mod tests;
