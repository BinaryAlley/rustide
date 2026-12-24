//! The [`CompletionDescriptionBox`] type.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Size, Styled as _, Window, div, point, px,
};
use rustide_language::CompletionDescription;
use rustide_theme::Theme;
use rustide_user_interface::{to_color, to_pixels};

use crate::description_text::DescriptionLine;

/// How many line heights the text needs beside the list at least. With less room the box is left out (COMPLETION-141).
const LEAST_TEXT_WIDTH_IN_LINES: f32 = 5.0;

/// The box describing the selected item beside the completion list, its code colored like the editor's (COMPLETION-141 to COMPLETION-147).
#[derive(Debug)]
pub(crate) struct CompletionDescriptionBox {
    /// The lines of the description, which wrap only where the room beside the list ends.
    lines: Vec<DescriptionLine>,
    /// The theme the box is drawn with, as large as the text is zoomed.
    theme: Theme,
}

impl CompletionDescriptionBox {
    /// Returns the box that shows `description`, drawn with `theme`.
    pub(crate) fn new(description: &CompletionDescription, theme: &Theme) -> Self {
        Self { lines: DescriptionLine::all_of(&description.parts, theme), theme: theme.clone() }
    }

    /// Returns the box laid out beside `list`, its top at `row_top`, ready to be painted, or `None` when no side has room for a text. It is on the right when
    /// it fits there, else on the left when it fits there, else on the side with more room.
    pub(crate) fn place(self, list: Bounds<Pixels>, row_top: Pixels, window: &mut Window, app: &mut App) -> Option<AnyElement> {
        let window_size = window.viewport_size();
        let around_text = self.width_around_text();
        // A pixel more than the measured width, so that rounding wraps nothing that fits.
        let text_widths: Vec<Pixels> = self.lines.iter().map(|line| line.width(&self.theme, window).ceil() + px(1.0)).collect();
        let full_width = text_widths.iter().fold(px(0.0), |widest, width| widest.max(*width)) + around_text;
        let (room_left, room_right) = (list.left(), window_size.width - list.right());
        let is_on_the_right = full_width <= room_right || (full_width > room_left && room_right >= room_left);
        let text_room = if is_on_the_right { room_right } else { room_left } - around_text;
        let least_room = px(self.theme.metrics.completion_description_line_height.get() * LEAST_TEXT_WIDTH_IN_LINES);
        if full_width > room_left.max(room_right) && text_room < least_room {
            return None;
        }
        let mut element = self.into_element(&text_widths, text_room);
        let taken = element.layout_as_root(Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, app);
        let left = if is_on_the_right { list.right() } else { list.left() - taken.width };
        let top = row_top.min(window_size.height - taken.height).max(px(0.0));
        element.prepaint_at(point(left, top), window, app);
        Some(element)
    }

    /// Returns how much wider the box is than its text: its border and its padding on both sides.
    fn width_around_text(&self) -> Pixels {
        let metrics = &self.theme.metrics;
        px(metrics.completion_border_width.get() * 2.0 + metrics.completion_description_padding_left.get() + metrics.completion_description_padding_right.get())
    }

    /// Returns the box, each line as wide as `text_widths` says but no wider than `text_room`.
    fn into_element(self, text_widths: &[Pixels], text_room: Pixels) -> AnyElement {
        let (metrics, colors) = (&self.theme.metrics, &self.theme.colors);
        let line_height = to_pixels(metrics.completion_description_line_height);
        let lines = self.lines.into_iter().zip(text_widths);
        div()
            .debug_selector(|| "completion-description".to_owned())
            .pl(to_pixels(metrics.completion_description_padding_left))
            .pt(to_pixels(metrics.completion_description_padding_top))
            .pr(to_pixels(metrics.completion_description_padding_right))
            .pb(to_pixels(metrics.completion_description_padding_top))
            .bg(to_color(colors.completion_description_fill))
            .border(to_pixels(metrics.completion_border_width))
            .border_color(to_color(colors.completion_description_border))
            .font_family(self.theme.fonts.user_interface_family)
            .text_size(to_pixels(self.theme.fonts.user_interface_size))
            .line_height(line_height)
            .flex()
            .flex_col()
            .text_color(to_color(colors.completion_description_text))
            .children(lines.map(|(line, width)| div().flex_none().w((*width).min(text_room)).min_h(line_height).child(line.styled_text())))
            .into_any_element()
    }
}
