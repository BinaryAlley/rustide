//! The [`TooltipView`] type.

use gpui::{
    Anchor, AnyView, App, AppContext as _, Bounds, Context, Div, EmptyView, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, Styled as _, TextLayout, Window, anchored, div, point, px, size,
};
use rustide_theme::Theme;

use crate::{ActiveTheme, SettingsRegistry, ToolbarButtonBounds, environment_settings::TOOLTIP_COLORS, to_color, tooltip_colors::TooltipColors};

/// The most characters of a cut-off text that its tooltip shows, which is more than fits a screen.
const MOST_CHARACTERS: usize = 10_000;

/// How a tooltip is laid out, besides where it opens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TooltipShape {
    /// Whether a line that is too long goes on in the next one, instead of making the tooltip wider.
    pub is_wrapped: bool,
    /// How many times as large as usual it is, for a control that lies over a zoomed text and grows with it (QUICKFIND-039).
    pub zoom_factor: f32,
    /// The height of each line of a tooltip with several lines, when it is not the usual one (STARTBAR-005); `None` for the usual lines of
    /// [`ThemeMetrics::tooltip_height`](rustide_theme::ThemeMetrics::tooltip_height) each.
    pub line_height: Option<rustide_theme::LogicalPixels>,
}

impl From<bool> for TooltipShape {
    /// Returns the shape of the usual size that is wrapped or not.
    fn from(is_wrapped: bool) -> Self {
        Self { is_wrapped, zoom_factor: 1.0, line_height: None }
    }
}

/// A tooltip: dark text, one line or more below each other, in a light box with a gray border (MAINWIN-042, THEMEDARK-105).
#[derive(Debug, Clone)]
pub struct TooltipView {
    /// The text.
    text: SharedString,
    /// What the tooltip opens below; `None` when it opens at the pointer.
    target: Option<Bounds<Pixels>>,
    /// How it is laid out.
    shape: TooltipShape,
}

impl TooltipView {
    /// Creates a tooltip that shows `text` at the pointer, wrapped at the theme's width, for whoever finds out more while it shows ([`Self::set_text`]).
    pub fn wrapped(text: &str) -> Self {
        Self { text: described_text(text), target: None, shape: true.into() }
    }

    /// Shows `text` in place of what it shows, laid out as before.
    pub fn set_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.text = described_text(text);
        context.notify();
    }

    /// Returns a tooltip builder that shows `text` at the pointer, for gpui's `tooltip` method.
    pub fn builder(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, app| app.new(|_| Self { text: text.clone(), target: None, shape: false.into() }).into()
    }

    /// Returns a tooltip builder that shows what `text` returns then below the toolbar button, or another control, drawn at
    /// `button`, with its left edge at the pointer (MAINWIN-042), for gpui's `tooltip` method. Where there is no room below
    /// the button it opens above it, and it never leaves the window. It is laid out as `shape` says.
    pub fn builder_below(
        text: impl Fn(&App) -> SharedString + 'static,
        button: ToolbarButtonBounds,
        shape: impl Into<TooltipShape>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let shape = shape.into();
        move |window, app| {
            let left = window.mouse_position().x;
            let target = button.get().map(|bounds| Bounds::new(point(left, bounds.top()), size(px(0.0), bounds.size.height)));
            let text = if shape.is_wrapped { described_text(&text(app)) } else { text(app) };
            app.new(|_| Self { text, target, shape }).into()
        }
    }

    /// Returns a tooltip builder for a text that may be cut off where it is drawn, for gpui's `tooltip` method (ERRORLIST-028). `shown` is the text that the
    /// element with the layout `layout` was given. When the pointer rests on it and it did not fit, the tooltip shows what `full_text` returns, wrapped at the
    /// theme's width; when it did fit, or there is no such text, nothing shows.
    pub fn builder_for_cut_text(
        layout: TextLayout,
        shown: SharedString,
        full_text: impl Fn(&App) -> Option<SharedString> + 'static,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        move |_, app| match full_text(app).filter(|_| layout.text() != shown) {
            Some(text) => app.new(|_| Self { text: described_text(&text), target: None, shape: true.into() }).into(),
            None => app.new(|_| EmptyView).into(),
        }
    }

    /// Returns a tooltip builder for a text that is drawn whole at `drawn` and can be seen only inside of `visible`, as in a tree that scrolls to the side, for
    /// gpui's `tooltip` method (SETREE-040). When the pointer rests on it and a part of it is outside, the tooltip shows `text` in one line over what is drawn,
    /// moved to the left as far as it must to stay inside the window; otherwise nothing shows.
    pub(crate) fn builder_over_text_out_of_view(
        text: SharedString,
        drawn: ToolbarButtonBounds,
        visible: ToolbarButtonBounds,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        move |_, app| {
            let is_outside = |(text_bounds, view): &(Bounds<Pixels>, Bounds<Pixels>)| text_bounds.left() < view.left() || text_bounds.right() > view.right();
            let Some((text_bounds, view)) = drawn.get().zip(visible.get()).filter(is_outside) else { return app.new(|_| EmptyView).into() };
            let metrics = ActiveTheme::of(app).metrics;
            // The letters of the tooltip stand on those of the row. It opens below an edge that is as far above as the usual gap.
            let left = text_bounds.left().max(view.left()) - px(metrics.tooltip_text_inset.get());
            let top = text_bounds.center().y - px(metrics.tooltip_height.get() / 2.0 + metrics.tooltip_gap.get());
            let target = Some(Bounds::new(point(left, top), size(px(0.0), px(0.0))));
            app.new(|_| Self { text: text.clone(), target, shape: false.into() }).into()
        }
    }

    /// Returns the box in `colors`, without the text.
    fn render_box(theme: &Theme, colors: TooltipColors) -> Div {
        let (fill, border, text) = colors.of(&theme.colors);
        div()
            .debug_selector(|| "tooltip".to_owned())
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(fill))
            .border_1()
            .border_color(to_color(border))
            .text_color(to_color(text))
            .px(px(theme.metrics.tooltip_text_inset.get()))
    }
}

impl Render for TooltipView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context).over_text_at(self.shape.zoom_factor);
        let metrics = &theme.metrics;
        // The colors are the user's choice (OPTENV-023), read for each tooltip, so a change shows with the next one.
        let colors = SettingsRegistry::get(context, &TOOLTIP_COLORS);
        let tooltip = if self.shape.is_wrapped {
            let text = div().max_w(px(metrics.tooltip_wrap_width.get())).whitespace_normal().child(self.text.clone());
            Self::render_box(&theme, colors).py(px(metrics.tooltip_text_inset.get())).child(text)
        } else {
            let lines: Vec<Div> = self.text.split('\n').map(|line| div().flex_1().flex().items_center().child(line.to_owned())).collect();
            let line_count = f32::from(u16::try_from(lines.len()).unwrap_or(u16::MAX));
            let line_height = self.shape.line_height.map_or_else(|| metrics.tooltip_height.get(), rustide_theme::LogicalPixels::get);
            Self::render_box(&theme, colors).flex().flex_col().h(px(line_height * line_count)).whitespace_nowrap().children(lines)
        };
        match self.target {
            Some(target) => {
                anchored().attach(target, Anchor::BottomLeft).offset(point(px(0.0), px(metrics.tooltip_gap.get()))).child(tooltip).into_any_element()
            }
            None => tooltip.into_any_element(),
        }
    }
}

/// Returns what a wrapped tooltip shows of `text`: not more than fits a screen.
fn described_text(text: &str) -> SharedString {
    text.chars().filter(|character| *character != '\r').take(MOST_CHARACTERS).collect::<String>().into()
}

#[cfg(test)]
#[path = "../tests/unit/tooltip_view.rs"]
mod tests;
