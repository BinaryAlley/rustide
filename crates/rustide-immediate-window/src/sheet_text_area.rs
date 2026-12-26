//! Drawing the sheet: only the lines and columns that can be seen, the selection, the caret, the remark behind an agent's input, and the scroll bars
//! (IMMEDIATE-002, IMMEDIATE-026).

use std::ops::Range;

use gpui::{
    AnyElement, Bounds, Context, Div, Font, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _, Pixels, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _, px, size,
};
use rustide_editor::text_columns;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{
    ActiveTheme, OutputPlace, OutputScroll, ScrollAxis, TextGeometry, character_width, editor_font, pointer_capture, shown_text, to_color,
};
use rustide_workspace::OUTPUT_TAB_SIZE;

use crate::{
    immediate_window::ImmediateWindow,
    sheet::{AGENT_REMARK, Sheet, SheetLine},
};

/// What the rows of one frame have in common.
struct FrameRows {
    /// Where the rows and columns are.
    geometry: TextGeometry,
    /// Which part of the text is visible.
    scroll: OutputScroll,
    /// What is selected.
    selection: Option<(OutputPlace, OutputPlace)>,
    /// Where the caret is, while it shows.
    caret: Option<OutputPlace>,
    /// The theme.
    theme: Theme,
    /// The font of the text.
    font: Font,
}

impl ImmediateWindow {
    /// Returns the text and its scroll bars for the area `bounds` of the window, as they are now.
    pub(crate) fn render_text(&mut self, bounds: Bounds<Pixels>, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let font = editor_font(&theme.fonts, window, context);
        let bar_width = px(theme.metrics.editor_scroll_bar_width.get());
        let area = Bounds::new(bounds.origin, size((bounds.size.width - bar_width).max(px(0.0)), (bounds.size.height - bar_width).max(px(0.0))));
        let geometry = TextGeometry {
            area,
            row_height: theme.metrics.immediate_line_height.get(),
            column_width: character_width(&font, px(theme.fonts.editor_size.get()), window).max(1.0),
            inset: theme.metrics.immediate_text_inset.get(),
        };
        self.geometry = Some(geometry);
        self.service.update(context, |service, _| service.set_viewport(geometry.viewport()));
        let is_caret_shown = self.focus_handle.is_focused(window) && self.caret_blink.is_visible();
        let service = self.service.read(context);
        let (sheet, reading) = (service.sheet(), service.reading());
        let frame = FrameRows {
            geometry,
            scroll: reading.scroll(sheet),
            selection: reading.selection(sheet),
            caret: is_caret_shown.then(|| reading.caret(sheet)),
            theme,
            font,
        };
        let rows: Vec<Div> = reading.visible_lines(sheet).map(|index| frame.render_row(index, sheet)).collect();
        let bars = [
            (ScrollAxis::Vertical, ["immediate-vertical-bar", "immediate-vertical-thumb"]),
            (ScrollAxis::Horizontal, ["immediate-horizontal-bar", "immediate-horizontal-thumb"]),
        ]
        .map(|(axis, debug_names)| {
            let press = context.listener(move |this, event: &MouseDownEvent, _, press_context| this.press_scroll_bar(axis, event, press_context));
            axis.render(axis.thumb(reading, sheet, &geometry), &geometry, &frame.theme, debug_names).on_mouse_down(MouseButton::Left, press)
        });
        let drag = self.drag.map(|_| pointer_capture(context.listener(Self::drag_to), context.listener(Self::stop_dragging)));
        let text = div()
            .debug_selector(|| "immediate-text".to_owned())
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
        div().relative().size_full().bg(to_color(frame.theme.colors.scroll_bar_track)).child(text).children(bars).children(drag).into_any_element()
    }
}

impl FrameRows {
    /// Returns the row of the line `index` of `sheet`.
    fn render_row(&self, index: usize, sheet: &Sheet) -> Div {
        let (geometry, scroll) = (&self.geometry, self.scroll);
        let line = sheet.text_at(index);
        let shown = shown_text(line, scroll.column..geometry.end_column(scroll));
        let has_remark = sheet.line(index).is_some_and(SheetLine::has_remark);
        div()
            .debug_selector(move || format!("immediate-line-{index}"))
            .absolute()
            .left_0()
            .w(geometry.area.size.width)
            .top(px(geometry.row_top(index, scroll)))
            .h(px(geometry.row_height))
            .children(self.render_selection(index, line))
            .child(
                self.render_words(geometry.inset, shown.into(), self.theme.colors.output_text).debug_selector(move || format!("immediate-line-text-{index}")),
            )
            .children(has_remark.then(|| self.render_remark(index, line)).flatten())
            .children(self.render_caret(index, line))
    }

    /// Returns `words` in the font of the text and in `color`, `left` right of the row's left side.
    fn render_words(&self, left: f32, words: SharedString, color: ThemeColor) -> Div {
        self.piece(left)
            .whitespace_nowrap()
            .font(self.font.clone())
            .text_size(px(self.theme.fonts.editor_size.get()))
            .line_height(px(self.geometry.row_height))
            .text_color(to_color(color))
            .when(!words.is_empty(), |drawn| drawn.child(words))
    }

    /// Returns the remark behind the text `line` of an agent's input, one column after it, as far as it is in view.
    fn render_remark(&self, index: usize, line: &str) -> Option<Div> {
        let start = text_columns(line, OUTPUT_TAB_SIZE).saturating_add(1);
        let end = self.geometry.end_column(self.scroll);
        let hidden = self.scroll.column.saturating_sub(start);
        let shown = shown_text(AGENT_REMARK, hidden..end.saturating_sub(start));
        let words = (start < end && !shown.is_empty())
            .then(|| self.render_words(self.geometry.column_left(start, self.scroll), shown.into(), self.theme.colors.text_dim));
        words.map(|remark| remark.debug_selector(move || format!("immediate-remark-{index}")))
    }

    /// Returns the fill of what is selected in the line `index` with the text `line`, with one column for the line break when that is selected too.
    fn render_selection(&self, index: usize, line: &str) -> Option<Div> {
        let Range { start, end } = self.geometry.selection_in(self.selection?, (index, line), self.scroll)?;
        Some(self.piece(start).w(px(end - start)).bg(to_color(self.theme.colors.selection_fill)))
    }

    /// Returns the caret when it shows and is in the line `index` with the text `line` and in view.
    fn render_caret(&self, index: usize, line: &str) -> Option<Div> {
        let left = self.geometry.caret_in(self.caret.filter(|caret| caret.line == index)?.offset, line, self.scroll)?;
        let width = px(self.theme.metrics.editor_caret_width.get());
        Some(self.piece(left).debug_selector(|| "immediate-caret".to_owned()).w(width).bg(to_color(self.theme.colors.caret)))
    }

    /// Returns an element as tall as a row, `left` right of the row's left side.
    fn piece(&self, left: f32) -> Div {
        div().absolute().top_0().h(px(self.geometry.row_height)).left(px(left))
    }
}
