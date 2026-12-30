//! Laying out and drawing the text of a text field: its rows, of which only the visible ones are drawn, the selection, the caret and the scroll bar
//! (TEXTFIELD-020, TEXTFIELD-025, TEXTFIELD-026).

use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, Context, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Pixels, Point, ScrollHandle, ShapedLine,
    Size, StatefulInteractiveElement, Styled as _, TextAlign, Window, canvas, div, fill, point, prelude::FluentBuilder as _, px, size,
};

use crate::{
    ActiveTheme, TextField, TextFieldStyle,
    list_scroll_bar::ListScrollBar,
    pointer_capture,
    scroll_source::Scrolled as _,
    text_field::{FieldLines, scroll_to_caret},
    text_field_caret::DrawnText,
    text_rows::TextRows,
    text_wrapping::TextWrapping,
    to_count, to_float,
};

/// The debug selector of the scroll bar.
const SCROLL_BAR: &str = "text-field-scroll-bar";

/// How a text field is scrolled.
#[derive(Debug, Default)]
pub(crate) struct FieldScrolling {
    /// How far, and where the text is in the window.
    pub(crate) handle: ScrollHandle,
    /// The scroll bar.
    bar: ListScrollBar,
    /// Whether the scroll bar is there: the text is higher than the field.
    has_bar: bool,
    /// Whether the caret comes into view the next time the field is drawn.
    pub(crate) follows_caret: bool,
}

impl FieldScrolling {
    /// Returns the scrolling of a new field, which shows the caret first.
    pub(crate) fn to_caret() -> Self {
        Self { follows_caret: true, ..Self::default() }
    }
}

/// The row with the caret, which each step of drawing the field needs. It can be long, so it is laid out once.
struct CaretRow {
    /// Which row it is.
    row: usize,
    /// Its text.
    line: ShapedLine,
    /// How far the caret is from the left side of the text.
    caret_left: Pixels,
}

/// A visible row, ready to be drawn.
struct VisibleRow {
    /// Where it starts below the top of the text.
    top: Pixels,
    /// Its text.
    line: ShapedLine,
    /// The left and the right side of what is selected in it.
    selected: Option<Range<Pixels>>,
}

/// What is drawn of a text field.
struct VisibleText {
    /// The visible rows.
    rows: Vec<VisibleRow>,
    /// Where the caret is in the text, while it shows.
    caret: Option<Point<Pixels>>,
    /// The height of a row.
    line_height: Pixels,
    /// How the caret and the selection are drawn.
    style: TextFieldStyle,
}

impl TextField {
    /// Returns the text with its scroll bar for the area `bounds` of the window, as they are now.
    pub(crate) fn render_area(&mut self, bounds: Bounds<Pixels>, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let style = window.text_style();
        let (font_size, line_height) = (style.font_size.to_pixels(window.rem_size()), style.line_height_in_pixels(window.rem_size()));
        let drawn = DrawnText { style, font_size, line_height };
        self.drawn = Some(drawn.clone());
        self.wrap(&drawn, bounds.size, window, context);
        let row = self.caret_row();
        let line = drawn.shape(self.row_text(row), window);
        let caret_row = CaretRow { row, caret_left: self.left_in_row(row, self.head.offset, &line), line };
        let bar_width = if self.scrolling.has_bar { ListScrollBar::WIDTH } else { 0.0 };
        let area = size((bounds.size.width - px(bar_width)).max(px(0.0)), bounds.size.height);
        let text_size = self.content_size(&drawn, area, &caret_row);
        self.scroll(&drawn, text_size, area, &caret_row);
        let text = self.visible_text(&drawn, (text_size, area), &caret_row, window);
        let text = canvas(|_, _, _| {}, move |drawn_bounds, (), text_window, app| text.paint(drawn_bounds.origin, text_window, app));
        let text_area = div()
            .id("text-field-text")
            .w(area.width)
            .h_full()
            .overflow_hidden()
            .when(self.lines == FieldLines::Several, StatefulInteractiveElement::overflow_y_scroll)
            .track_scroll(&self.scrolling.handle)
            .on_mouse_down(MouseButton::Left, context.listener(Self::pointer_down))
            .child(text.w(text_size.width).h(text_size.height));
        let theme = ActiveTheme::of(context);
        let bar = self.scrolling.has_bar.then(|| {
            self.scrolling.bar.render(
                &self.scrolling.handle.with_rows_of(line_height),
                SCROLL_BAR,
                |field: &mut Self| &mut field.scrolling.bar,
                &theme,
                context,
            )
        });
        let drag = self.is_dragging.then(|| pointer_capture(context.listener(Self::drag_to), context.listener(Self::pointer_up)));
        div().relative().size_full().child(text_area).children(bar).children(drag).into_any_element()
    }

    /// Wraps the lines of a field with several at the width that its size and font leave for them, which is narrower while the text is too high and needs the
    /// scroll bar. Only a change of that width touches rows that have not changed. Rows that a change left for later are worked out here, some in each frame.
    fn wrap(&mut self, drawn: &DrawnText, field: Size<Pixels>, window: &Window, app: &App) {
        if let Some(wrapping) = self.wrapping.as_ref().filter(|_| !self.rows.is_checked()) {
            self.rows.check_more(&self.text, wrapping.row_length(app));
            window.request_animation_frame();
        }
        let fitted = (drawn.clone(), field);
        if self.lines == FieldLines::One || self.fitted.as_ref() == Some(&fitted) {
            return;
        }
        let wrapping_at =
            |width: Pixels| TextWrapping { font: drawn.style.font(), font_size: drawn.font_size, width: (width - self.style.caret_width).max(px(1.0)) };
        let wide = wrapping_at(field.width);
        let rows_in_view = to_count(field.height / drawn.line_height).max(1);
        self.scrolling.has_bar = !TextRows::fits(&self.text, rows_in_view, wide.row_length(app));
        let wrapping = if self.scrolling.has_bar { wrapping_at(field.width - px(ListScrollBar::WIDTH)) } else { wide };
        if self.wrapping.as_ref() != Some(&wrapping) {
            self.rows = TextRows::of(&self.text, wrapping.row_length(app));
            self.wrapping = Some(wrapping);
        }
        self.fitted = Some(fitted);
    }

    /// Returns how much room all the text takes in the area `area`, the caret after the only line included.
    fn content_size(&self, drawn: &DrawnText, area: Size<Pixels>, caret_row: &CaretRow) -> Size<Pixels> {
        match self.lines {
            FieldLines::One => size(caret_row.line.width + self.style.caret_width, area.height),
            FieldLines::Several => size(area.width, drawn.line_height * to_float(self.rows.count())),
        }
    }

    /// Scrolls the text, which takes the room `content`, so that no room stays empty in `area` while text is hidden, and the caret is in view when it moved.
    /// The only line of a field, which nothing else scrolls, always shows the caret.
    fn scroll(&mut self, drawn: &DrawnText, content: Size<Pixels>, area: Size<Pixels>, caret_row: &CaretRow) {
        let scrolled = self.scrolling.handle.offset();
        let offset = match self.lines {
            FieldLines::One => {
                let caret_width = self.style.caret_width;
                point(-scroll_to_caret(-scrolled.x, caret_row.caret_left, content.width - caret_width, area.width - caret_width), px(0.0))
            }
            FieldLines::Several if self.scrolling.follows_caret => {
                let (caret_top, caret_height) = (drawn.line_height * to_float(caret_row.row), drawn.line_height);
                point(px(0.0), -scroll_to_caret(-scrolled.y, caret_top, content.height - caret_height, area.height - caret_height))
            }
            FieldLines::Several => point(px(0.0), scrolled.y.max(area.height - content.height).min(px(0.0))),
        };
        self.scrolling.handle.set_offset(offset);
        self.scrolling.follows_caret = false;
    }

    /// Returns what is visible in `area` of the text, which takes the room `content`.
    fn visible_text(&self, drawn: &DrawnText, (content, area): (Size<Pixels>, Size<Pixels>), caret_row: &CaretRow, window: &Window) -> VisibleText {
        let line_height = drawn.line_height;
        let is_focused = self.focus_handle.is_focused(window);
        let selection = Some(self.selection()).filter(|range| is_focused && !range.is_empty());
        let above = (-self.scrolling.handle.offset().y).max(px(0.0));
        let first = to_count(above / line_height);
        let end = to_count(((above + area.height) / line_height).ceil()).min(self.rows.count()).max(1);
        let first_top = self.first_row_top(line_height, area.height);
        let top_of = |row: usize| first_top + line_height * to_float(row);
        let rows = (first..end).map(|row| {
            let line = if row == caret_row.row { caret_row.line.clone() } else { drawn.shape(self.row_text(row), window) };
            let sides = selection.as_ref().and_then(|range| self.selected_in_row(row, range, &line, drawn, window));
            let selected = sides.map(|found| found.start..found.end.min(content.width)).filter(|found| found.end > found.start);
            VisibleRow { top: top_of(row), line, selected }
        });
        let shows_caret = is_focused && self.is_enabled && self.blink.is_visible() && (first..end).contains(&caret_row.row);
        // After spaces that go over the end of a row, the caret stays at its end.
        let furthest = content.width - self.style.caret_width;
        let caret = shows_caret.then(|| point(caret_row.caret_left.min(furthest), top_of(caret_row.row)));
        VisibleText { rows: rows.collect(), caret, line_height, style: self.style }
    }

    /// Returns where the first row starts below the top of the field, which is `height` high: one line stands in the middle.
    pub(crate) fn first_row_top(&self, line_height: Pixels, height: Pixels) -> Pixels {
        match self.lines {
            FieldLines::One => (height - line_height) / 2.0,
            FieldLines::Several => px(0.0),
        }
    }

    /// Returns the left and the right side of what `selection` covers of the row `row`, drawn as `line`. A line break counts as a space.
    fn selected_in_row(&self, row: usize, selection: &Range<usize>, line: &ShapedLine, drawn: &DrawnText, window: &Window) -> Option<Range<Pixels>> {
        let range = self.rows.range(row, &self.text);
        let (start, end) = (selection.start.max(range.start), selection.end.min(range.end));
        if start > end {
            return None;
        }
        let [left, right] = [start, end].map(|offset| self.left_in_row(row, offset, line));
        let has_break = selection.end > range.end && !self.rows.goes_on(row, &self.text);
        let text_system = window.text_system();
        let space = if has_break { text_system.layout_width(text_system.resolve_font(&drawn.style.font()), drawn.font_size, ' ') } else { px(0.0) };
        Some(left..right + space)
    }
}

impl VisibleText {
    /// Draws the text, which starts at `origin`.
    fn paint(&self, origin: Point<Pixels>, window: &mut Window, app: &mut App) {
        for row in &self.rows {
            let row_origin = origin + point(px(0.0), row.top);
            if let Some(sides) = &row.selected {
                let selected = Bounds::new(row_origin + point(sides.start, px(0.0)), size(sides.end - sides.start, self.line_height));
                window.paint_quad(fill(selected, self.style.selection));
            }
            if let Err(error) = row.line.paint(row_origin, self.line_height, TextAlign::Left, None, window, app) {
                tracing::warn!(%error, "a text field's text could not be painted");
            }
        }
        if let Some(caret) = self.caret {
            window.paint_quad(fill(Bounds::new(origin + caret, size(self.style.caret_width, self.line_height)), self.style.caret));
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_field_area.rs"]
mod tests;
