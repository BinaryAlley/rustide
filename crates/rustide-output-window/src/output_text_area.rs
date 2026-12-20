//! Drawing the text of the Output window: only the lines and columns that can be seen (OUTPUT-003, OUTPUT-040, OUTPUT-043), their colors (OUTCOLOR-001), the
//! box of the line opened last (OUTPUT-053), the selection and the caret (OUTPUT-030).

use std::ops::Range;

use gpui::{
    AnyElement, Bounds, Context, Div, Font, Hsla, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Pixels, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _, px, size,
};
use rustide_editor::text_columns;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{
    ActiveTheme, AreaColumns, ColoredMarks, MarkTrack, OutputPlace, OutputReading, OutputScroll, ShownLine, character_width, editor_font, pointer_capture,
    to_color, to_float,
};
use rustide_workspace::{OUTPUT_TAB_SIZE, OutputLine, OutputLineKind, OutputSnapshot};

use crate::{OutputWindow, line_color, output_scroll_bar::ScrollAxis, shown_text, text_geometry::TextGeometry};

/// What the rows of one frame have in common.
struct FrameRows {
    /// Where the rows and columns are.
    geometry: TextGeometry,
    /// Which part of the text is visible.
    scroll: OutputScroll,
    /// What is selected.
    selection: Option<(OutputPlace, OutputPlace)>,
    /// The line whose place was opened last.
    opened_line: Option<usize>,
    /// The marks of features, with the line of each and the columns that it covers.
    marks: Vec<ColoredMarks<(usize, Range<usize>)>>,
    /// The part of the text that a search is limited to, with the line of each piece.
    searched_area: Vec<(usize, AreaColumns)>,
    /// Where the caret is, while it shows.
    caret: Option<OutputPlace>,
    /// The theme.
    theme: Theme,
    /// The font of the text.
    font: Font,
}

impl OutputWindow {
    /// Returns the text and its scroll bars for the area `bounds` of the window, as they are now.
    pub(crate) fn render_text(&mut self, bounds: Bounds<Pixels>, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let font = editor_font(&theme.fonts, window, context);
        let bar_width = px(theme.metrics.editor_scroll_bar_width.get());
        let area = Bounds::new(bounds.origin, size((bounds.size.width - bar_width).max(px(0.0)), (bounds.size.height - bar_width).max(px(0.0))));
        let geometry = TextGeometry {
            area,
            row_height: theme.metrics.editor_line_height.get(),
            column_width: character_width(&font, px(theme.fonts.editor_size.get()), window).max(1.0),
            inset: theme.metrics.output_text_inset.get(),
        };
        self.geometry = Some(geometry);
        self.show_waiting_range(context);
        let (snapshot, reading) = self.service.update(context, |service, _| {
            service.set_viewport(geometry.viewport());
            service.chosen_text()
        });
        let is_caret_shown = self.focus_handle.is_focused(window) && self.caret_blink.is_visible();
        let frame = self.frame_rows((geometry, theme, font), (&snapshot, &reading), is_caret_shown);
        let rows: Vec<Div> = reading
            .visible_lines(&snapshot)
            .filter_map(|index| {
                let line = snapshot.line(index)?;
                let color = line_color(line.kind.unwrap_or(OutputLineKind::BuildText), context);
                Some(frame.render_row(index, line, to_color(color)))
            })
            .collect();
        let bar_marks = self.render_scroll_bar_marks(&geometry, &frame.theme);
        let bars = [ScrollAxis::Vertical, ScrollAxis::Horizontal]
            .map(|axis| Self::render_scroll_bar(axis, axis.thumb(&reading, &snapshot, &geometry), &geometry, &frame.theme, context));
        let corner = self.render_corner(bar_width, context);
        let drag = self.drag.map(|_| pointer_capture(context.listener(Self::drag_to), context.listener(Self::stop_dragging)));
        let text = div()
            .debug_selector(|| "output-text".to_owned())
            .absolute()
            .top_0()
            .left_0()
            .w(area.size.width)
            .h(area.size.height)
            .overflow_hidden()
            .cursor_text()
            .bg(to_color(frame.theme.colors.output_fill))
            .on_mouse_down(MouseButton::Left, context.listener(Self::press_text))
            .on_mouse_down(MouseButton::Right, context.listener(Self::press_text_for_menu))
            .on_scroll(context.listener(Self::turn_wheel))
            .children(rows);
        div()
            .relative()
            .size_full()
            .bg(to_color(frame.theme.colors.scroll_bar_track))
            .child(text)
            .children(bars)
            .children(bar_marks)
            .children(corner)
            .children(drag)
            .into_any_element()
    }
}

impl OutputWindow {
    /// Returns what the rows of `snapshot` show, where `reading` says what the user has before them, in the text area that `geometry` describes.
    fn frame_rows(
        &self,
        (geometry, theme, font): (TextGeometry, Theme, Font),
        (snapshot, reading): (&OutputSnapshot, &OutputReading),
        is_caret_shown: bool,
    ) -> FrameRows {
        let scroll = reading.scroll(snapshot);
        let shown_lines = || self.shown_lines(snapshot, reading.visible_lines(snapshot), scroll.column..end_column(&geometry, scroll));
        let searchable = self.searchable.as_ref();
        FrameRows {
            geometry,
            marks: searchable.map_or_default(|text| self.marks.behind_text(text, shown_lines(), &theme.colors)),
            searched_area: searchable.map_or_default(|text| self.marks.searched_area(text, shown_lines())),
            scroll,
            selection: reading.selection(snapshot),
            opened_line: reading.opened_line(snapshot),
            caret: is_caret_shown.then(|| reading.caret(snapshot)),
            theme,
            font,
        }
    }

    /// Returns the box in the corner beside the vertical scroll bar, which is `bar_width` wide.
    fn render_corner(&self, bar_width: Pixels, context: &Context<'_, Self>) -> Option<AnyElement> {
        let shown = context.entity();
        self.corner.render(f32::from(bar_width), move |app| {
            shown.update(app, |window_view, shown_context| {
                window_view.show_waiting_range(shown_context);
                shown_context.notify();
            });
        })
    }

    /// Returns what is in view in `columns` of the lines at `indexes` of `lines`, with the index of each, as far as features know them.
    fn shown_lines(&self, lines: &OutputSnapshot, indexes: Range<usize>, columns: Range<usize>) -> Vec<(usize, ShownLine)> {
        let Some(text) = self.searchable.as_ref().filter(|text| text.output() == self.chosen) else { return Vec::new() };
        indexes.filter_map(|index| Some((index, ShownLine::new(text, text.line_of(index, lines)?, columns.clone())?))).collect()
    }

    /// Returns the marks of features in the vertical scroll bar beside the text area of `geometry`.
    fn render_scroll_bar_marks(&mut self, geometry: &TextGeometry, theme: &Theme) -> Vec<Div> {
        let Some(text) = self.searchable.as_ref() else { return Vec::new() };
        let metrics = &theme.metrics;
        let height = f32::from(geometry.area.size.height);
        self.marks.follow_scroll_bar(text, MarkTrack { top: 0.0, height, mark_height: metrics.editor_scroll_mark_height.get(), hint_height: 0.0 });
        let mark_at = |color: ThemeColor, place: Range<f32>| {
            let left = geometry.area.size.width + px(metrics.editor_scroll_mark_left.get());
            div().absolute().left(left).w(px(metrics.editor_scroll_mark_width.get())).top(px(place.start)).h(px(place.end - place.start)).bg(to_color(color))
        };
        self.marks.in_scroll_bar(&theme.colors).into_iter().flat_map(|marks| marks.places.into_iter().map(move |place| mark_at(marks.color, place))).collect()
    }
}

impl FrameRows {
    /// Returns the row of the line `index`, whose text has the color `color`.
    fn render_row(&self, index: usize, line: OutputLine<'_>, color: Hsla) -> Div {
        let (geometry, scroll) = (&self.geometry, self.scroll);
        let row_height = px(geometry.row_height);
        let end_column = end_column(geometry, scroll);
        let shown: SharedString = shown_text(line.text, scroll.column..end_column).into();
        let text = piece(geometry.inset, row_height)
            .debug_selector(move || format!("output-line-text-{index}"))
            .whitespace_nowrap()
            .font(self.font.clone())
            .text_size(px(self.theme.fonts.editor_size.get()))
            .line_height(row_height)
            .text_color(color)
            .when(!shown.is_empty(), |drawn| drawn.child(shown));
        div()
            .debug_selector(move || format!("output-line-{index}"))
            .absolute()
            .left_0()
            .w(geometry.area.size.width)
            .top(px(geometry.row_top(index, scroll)))
            .h(row_height)
            .children(self.render_opened_box(index))
            .children(self.render_searched_area(index))
            .children(self.render_selection(index, line, end_column))
            .children(self.render_marks(index))
            .child(text)
            .children(self.render_caret(index, line, end_column))
    }

    /// Returns the box of the line `index` when that is the one whose place was opened last.
    fn render_opened_box(&self, index: usize) -> Option<Div> {
        let colors = &self.theme.colors;
        let opened_box = || {
            let border = to_color(colors.output_opened_line_border);
            div().absolute().inset_0().bg(to_color(colors.output_opened_line_fill)).border_1().border_color(border)
        };
        (self.opened_line == Some(index)).then(opened_box)
    }

    /// Returns the pieces in the line `index` of the part of the text that a search is limited to (QUICKFIND-038).
    fn render_searched_area(&self, index: usize) -> impl Iterator<Item = Div> {
        self.searched_area.iter().filter(move |(line, _)| *line == index).map(|(_, AreaColumns { columns, is_cut_at_left })| {
            let beyond = if *is_cut_at_left { self.geometry.column_width } else { 0.0 };
            let left = self.geometry.column_left(columns.start, self.scroll) - beyond;
            let width = to_float(columns.len()) * self.geometry.column_width + beyond;
            let colors = &self.theme.colors;
            piece(left, px(self.geometry.row_height))
                .w(px(width))
                .bg(to_color(colors.searched_area))
                .border_1()
                .border_color(to_color(colors.searched_area_border))
        })
    }

    /// Returns the marks behind the text of the line `index`, the one to be drawn last at the end. An empty mark is as thin as the caret.
    fn render_marks(&self, index: usize) -> impl Iterator<Item = Div> {
        self.marks.iter().flat_map(move |marks| {
            marks.places.iter().filter(move |(line, _)| *line == index).map(|(_, columns)| {
                let covered = to_float(columns.len()) * self.geometry.column_width;
                let width = if columns.is_empty() { self.theme.metrics.editor_caret_width.get() } else { covered };
                piece(self.geometry.column_left(columns.start, self.scroll), px(self.geometry.row_height)).w(px(width)).bg(to_color(marks.color))
            })
        })
    }

    /// Returns the fill of what is selected in the line `index` up to the column `end_column`, with one column for the line break when that is selected too.
    fn render_selection(&self, index: usize, line: OutputLine<'_>, end_column: usize) -> Option<Div> {
        let (start, end) = self.selection.filter(|(start, end)| (start.line..=end.line).contains(&index))?;
        let first = if start.line == index { columns_before(line, start.offset) } else { 0 }.max(self.scroll.column);
        let last = if end.line == index { columns_before(line, end.offset) } else { columns_before(line, line.text.len()).saturating_add(1) };
        let (left, right) = (self.geometry.column_left(first, self.scroll), self.geometry.column_left(last.min(end_column), self.scroll));
        (right > left).then(|| piece(left, px(self.geometry.row_height)).w(px(right - left)).bg(to_color(self.theme.colors.selection_fill)))
    }

    /// Returns the caret when it shows, is in the line `index` and before the column `end_column`.
    fn render_caret(&self, index: usize, line: OutputLine<'_>, end_column: usize) -> Option<Div> {
        let caret = self.caret.filter(|caret| caret.line == index)?;
        let column = Some(columns_before(line, caret.offset)).filter(|column| (self.scroll.column..end_column).contains(column))?;
        let left = self.geometry.column_left(column, self.scroll);
        Some(piece(left, px(self.geometry.row_height)).w(px(self.theme.metrics.editor_caret_width.get())).bg(to_color(self.theme.colors.caret)))
    }
}

/// Returns the column behind the last one that is drawn when the text is scrolled to `scroll`: one more than fits, which is cut off at the right.
fn end_column(geometry: &TextGeometry, scroll: OutputScroll) -> usize {
    scroll.column.saturating_add(geometry.viewport().columns).saturating_add(1)
}

/// Returns an element as tall as a row, `left` right of the row's left side.
fn piece(left: f32, row_height: Pixels) -> Div {
    div().absolute().top_0().h(row_height).left(px(left))
}

/// Returns the columns that the first `offset` bytes of `line` take.
fn columns_before(line: OutputLine<'_>, offset: usize) -> usize {
    text_columns(line.text.get(..offset).unwrap_or_default(), OUTPUT_TAB_SIZE)
}
