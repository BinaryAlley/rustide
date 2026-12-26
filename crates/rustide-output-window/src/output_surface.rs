//! The text of the Output window as a [`TextSurface`]: what Quick Find reads, marks and shows in it (OUTPUT-034, QUICKFIND-036).

use std::ops::Range;

use gpui::{AppContext as _, Context, Entity, Window};
use rustide_editor::{TextMarks, text_columns};
use rustide_text::{Bias, ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{
    CornerBox, CoveredCorner, LineFiles, MarkedText, OutputPlace, OutputReading, OutputScroll, OutputViewport, ScrollPlace, Span, TextMarkKind, TextSurface,
    TextSurfaceFocus, TypingReceiver, drop_in_background, first_beside_corner, first_to_show, to_count, to_float,
};
use rustide_workspace::{OUTPUT_TAB_SIZE, OutputSnapshot};

use crate::{OutputWindow, searchable_text::SearchableText};

/// A range of the text at a version that is to be shown as soon as that is possible.
pub(crate) type WaitingRange = (Range<ByteOffset>, TextVersion);

impl OutputWindow {
    /// Makes the text that features search follow the chosen output, as long as somebody could search it: while the text has the focus or the box is there.
    /// That is worked out in the background, one step after the other, however much is written meanwhile.
    pub(crate) fn follow_output(&mut self, context: &mut Context<'_, Self>) {
        if self.corner.corner_box().is_none() && !self.has_focus {
            self.following = None;
            // What was found in the output can still be gone to, until that is emptied or another one is shown.
            if self.current_text().is_none()
                && let Some(text) = self.searchable.take()
            {
                self.last_version = text.version();
                drop_in_background(text, context);
            }
            return;
        }
        let last_version = self.last_version;
        let text = self.searchable.get_or_insert_with(|| SearchableText::after(last_version));
        let service = self.service.read(context);
        let (lines, output) = (service.chosen_text().0, service.chosen_name());
        if self.following.is_some() || text.is_of(output, &lines) {
            return;
        }
        let next = text.next(output, lines);
        let working_out = context.background_spawn(async move { next() });
        self.following = Some(context.spawn(async move |window, task_context| {
            let next_text = working_out.await;
            let followed = window.update(task_context, |this, update_context| {
                this.following = None;
                match next_text.map(|known| this.searchable.as_mut().map(|searched| searched.take_over(known))) {
                    Ok(Some(Ok(earlier))) => drop_in_background(earlier, update_context),
                    Ok(None) => {}
                    Ok(Some(Err(error))) | Err(error) => {
                        tracing::warn!(%error, "the text to search did not follow the output and begins anew");
                        this.last_version = this.searchable.take().map_or(this.last_version, |searched| searched.version());
                    }
                }
                this.follow_output(update_context);
                update_context.notify();
            });
            if followed.is_err() {
                tracing::debug!("the Output window was gone before its text was ready to search");
            }
        }));
    }

    /// Gives the focus to what was to get it with the next drawing, which is this one.
    pub(crate) fn take_wanted_focus(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let target = match self.wanted_focus.take() {
            Some(TextSurfaceFocus::Text) => Some(self.focus_handle.clone()),
            Some(TextSurfaceFocus::CornerBox) => self.corner.corner_box().map(|corner_box| corner_box.focus_handle.clone()),
            None => None,
        };
        if let Some(handle) = target {
            // What is around the window was drawn without it already, and is drawn again afterwards.
            window.defer(context, move |deferred_window, app| deferred_window.focus(&handle, app));
        }
    }

    /// Shows the range that waits for something to be drawn, if there is one.
    pub(crate) fn show_waiting_range(&mut self, context: &mut Context<'_, Self>) {
        if let Some((range, version)) = self.waiting_range.take() {
            self.show_at_version(range, version, context);
        }
    }

    /// Scrolls so that `range` of the text at `version` is in view and not below the box in the corner, as well as that is possible now, and again once the
    /// text or the box was drawn. The output does not follow its end any more then, unless the range is the place at the end, where the caret goes along.
    fn show_at_version(&mut self, range: Range<ByteOffset>, version: TextVersion, context: &mut Context<'_, Self>) {
        let Some(text) = self.current_text() else { return };
        let (Some(start), Some(end)) = (text.offset_now(range.start, version, Bias::Left), text.offset_now(range.end, version, Bias::Right)) else { return };
        if self.reading.is_following() && start == MarkedText::snapshot(text).length() {
            return;
        }
        let Some(geometry) = self.geometry else {
            self.waiting_range = Some((range, version));
            return;
        };
        let (first, last) = (text.place_of(start), text.place_of(end));
        let covered = self.corner.covered(geometry.area, geometry.inset, (geometry.column_width, geometry.row_height));
        self.change_text_reading(context, |reading, lines| {
            let place = first_to_show_range((first, last), lines, reading.scroll(lines), (geometry.viewport(), covered));
            reading.show_from(place, lines);
        });
        self.waiting_range = self.corner.is_waiting().then_some((range, version));
    }

    /// Changes how the user reads the output with `change`, which gets the lines of the text that features search. Nothing happens while these are those of
    /// another output.
    fn change_text_reading(&mut self, context: &mut Context<'_, Self>, change: impl FnOnce(&mut OutputReading, &OutputSnapshot)) {
        if let Some(lines) = self.current_text().map(|text| text.lines().clone()) {
            self.change_reading(context, |reading, _| change(reading, &lines));
        }
    }

    /// Returns the text that features search, or `None` while it is that of another output than the chosen one, or from before that was emptied.
    fn current_text(&self) -> Option<&SearchableText> {
        self.searchable.as_ref().filter(|text| text.output().is_some() && text.output() == self.chosen && self.reading.is_of(text.lines()))
    }

    /// Returns which files the messages in the lines of the text that features search are about, or `None` while there is no such text (OUTPUT-063).
    pub(crate) fn line_files(&self) -> Option<LineFiles> {
        let lines = self.current_text()?.lines().clone();
        Some(LineFiles::new(move |index| Some(lines.line(index)?.message?.place.as_ref()?.path.clone())))
    }

    /// Returns where `place` is in the text that features search, with what finds the place in its lines.
    fn offset_at(&self, place: impl FnOnce(&OutputReading, &OutputSnapshot) -> OutputPlace) -> Option<ByteOffset> {
        let text = self.current_text()?;
        Some(text.offset_of(place(&self.reading, text.lines())))
    }
}

impl TextSurface for OutputWindow {
    fn text_snapshot(&self) -> Option<TextSnapshot> {
        self.current_text().map(MarkedText::snapshot)
    }

    fn map_offset(&self, offset: ByteOffset, version: TextVersion, bias: Bias) -> Option<ByteOffset> {
        self.searchable.as_ref()?.offset_now(offset, version, bias)
    }

    fn selected_range(&self) -> Option<Range<ByteOffset>> {
        let text = self.current_text()?;
        let caret = self.reading.caret(text.lines());
        let (start, end) = self.reading.selection(text.lines()).unwrap_or((caret, caret));
        Some(text.offset_of(start)..text.offset_of(end))
    }

    fn caret(&self) -> Option<ByteOffset> {
        self.offset_at(OutputReading::caret)
    }

    fn click_count(&self) -> u64 {
        self.click_count
    }

    fn visible_range(&self) -> Option<Range<ByteOffset>> {
        let text = self.current_text().filter(|_| self.geometry.is_some())?;
        let lines = self.reading.visible_lines(text.lines());
        let last = lines.end.saturating_sub(1);
        let length = text.lines().line(last).map_or(0, |line| line.text.len());
        Some(text.offset_of(OutputPlace { line: lines.start, offset: 0 })..text.offset_of(OutputPlace { line: last, offset: length }))
    }

    fn select_range(&mut self, range: Range<ByteOffset>, context: &mut Context<'_, Self>) {
        let Some((version, places)) =
            self.current_text().map(|text| (MarkedText::snapshot(text).version(), [range.start, range.end].map(|end| text.place_of(end))))
        else {
            return;
        };
        let [start, end] = places;
        self.change_text_reading(context, |reading, lines| {
            reading.place_caret(start, false, lines);
            reading.place_caret(end, true, lines);
        });
        self.show_at_version(range, version, context);
    }

    fn show_range(&mut self, range: Range<ByteOffset>, context: &mut Context<'_, Self>) {
        if let Some(version) = self.text_snapshot().map(|text| text.version()) {
            self.show_at_version(range, version, context);
        }
        context.notify();
    }

    fn scroll_place(&self) -> ScrollPlace {
        let scroll = self.current_text().map_or_default(|text| self.reading.scroll(text.lines()));
        ScrollPlace::new(to_float(scroll.line) + scroll.hidden_part, to_float(scroll.column))
    }

    fn scroll_to_place(&mut self, place: ScrollPlace, context: &mut Context<'_, Self>) {
        self.change_text_reading(context, |reading, lines| {
            reading.scroll_to_row(f64::from(place.rows()), lines);
            reading.scroll_to_column(to_count(place.columns()), lines);
        });
    }

    fn set_marks(&mut self, kind: &'static TextMarkKind, marks: Option<TextMarks>, context: &mut Context<'_, Self>) {
        self.marks.set(kind, marks);
        context.notify();
    }

    fn set_searched_area(&mut self, area: Option<TextMarks>, context: &mut Context<'_, Self>) {
        self.marks.set_area(area);
        context.notify();
    }

    fn set_corner_box(&mut self, corner_box: Option<CornerBox>, context: &mut Context<'_, Self>) {
        self.corner.set(corner_box);
        self.follow_output(context);
        context.notify();
    }

    fn set_typing_receiver(&mut self, receiver: Option<Entity<TypingReceiver>>, context: &mut Context<'_, Self>) {
        self.typing_receiver = receiver;
        context.notify();
    }

    fn focus(&mut self, target: TextSurfaceFocus, context: &mut Context<'_, Self>) {
        self.wanted_focus = Some(target);
        context.notify();
    }
}

/// Returns the first row and column of the view that shows what is between `first` and `last` of `lines` beside the corner that a box covers, when the view is
/// at `scroll` now and has room for `viewport`.
fn first_to_show_range(
    (first, last): (OutputPlace, OutputPlace),
    lines: &OutputSnapshot,
    scroll: OutputScroll,
    (viewport, covered): (OutputViewport, Option<CoveredCorner>),
) -> (f32, f32) {
    let column_of = |place: OutputPlace| {
        let before = lines.line(place.line).and_then(|line| line.text.get(..place.offset)).unwrap_or_default();
        to_float(text_columns(before, OUTPUT_TAB_SIZE))
    };
    let start = column_of(first);
    let is_in_line = first.line == last.line;
    let columns = Span { start, end: if is_in_line { column_of(last).max(start + 1.0) } else { start + 1.0 } };
    let rows = Span { start: to_float(first.line), end: to_float(last.line) + 1.0 };
    let top = first_to_show(rows, to_float(scroll.line) + scroll.hidden_part, viewport.rows);
    let left = first_to_show(columns, to_float(scroll.column), to_float(viewport.columns));
    // What goes on in the next line can reach the right edge.
    let taken = if is_in_line { columns } else { Span { end: f32::INFINITY, ..columns } };
    covered.map_or((top, left), |corner| first_beside_corner(rows, taken, (top, left), viewport.rows, corner))
}
