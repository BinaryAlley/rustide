//! Where the text of a diagnostic has its wavy line (DIAG-022 to DIAG-026), for drawing and for the box that tells what is wrong there (DIAG-033).

use std::ops::Range;

use gpui::{Pixels, UnderlineStyle, Window, px};
use rustide_editor::{ColumnLayout, EditorModel, shown_characters, text_columns};
use rustide_language::{Diagnostic, DiagnosticSeverity};
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};
use rustide_theme::ThemeColors;
use rustide_user_interface::to_color;

use crate::{
    editor_frame::{EditorFrame, FrameRow},
    editor_geometry::to_float,
    editor_painter::EditorPaint,
};

/// How many times as high as its stroke a wavy line is, as gpui draws one.
const WAVE_HEIGHT: f32 = 3.0;

/// A wavy line in a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiagnosticLine {
    /// The number of its line of the text.
    pub(crate) number: usize,
    /// The columns that it runs under.
    pub(crate) columns: Range<usize>,
    /// The severity of the worst diagnostic there, which decides the color.
    pub(crate) severity: DiagnosticSeverity,
}

/// The text under which a diagnostic has its line, on however many lines of the text.
#[derive(Debug)]
struct DrawnPlace {
    /// Where the text is. It is empty when the diagnostic has no text that can be seen, and is shown in the cell that begins there then (DIAG-023).
    range: Range<ByteOffset>,
}

impl DrawnPlace {
    /// Returns the one of a diagnostic at `range` of `snapshot`.
    fn new(snapshot: &TextSnapshot, range: &Range<ByteOffset>) -> Self {
        if !is_blank(snapshot, range) {
            return Self { range: range.clone() };
        }
        let line_end = snapshot.line_end(snapshot.line_of(range.start)).unwrap_or_default();
        let place = range.start.min(line_end);
        Self { range: place..place }
    }

    /// Returns the part of it on the line with the text `text` that begins at `line_start`, in bytes of that text, from the first character that is not white
    /// space to the last one, or `None` when it has none. It is empty where it stands for the cell that begins there.
    fn on_line(&self, line_start: ByteOffset, text: &str) -> Option<Range<usize>> {
        let line_end = line_start.get().saturating_add(text.len());
        if self.range.start.get() > line_end || self.range.end < line_start {
            return None;
        }
        let in_line = |offset: ByteOffset| offset.get().min(line_end).saturating_sub(line_start.get());
        let (start, end) = (in_line(self.range.start), in_line(self.range.end));
        if self.range.is_empty() {
            return Some(start..end);
        }
        let part = text.get(start..end)?;
        let trimmed = part.trim_start();
        let first = end.saturating_sub(trimmed.len());
        let length = trimmed.trim_end().len();
        (length > 0).then_some(first..first.saturating_add(length))
    }
}

/// Returns whether `range` of `snapshot` has no character that can be seen.
fn is_blank(snapshot: &TextSnapshot, range: &Range<ByteOffset>) -> bool {
    let mut left = range.end.get().saturating_sub(range.start.get());
    let inside = snapshot.chars_after(range.start).take_while(|character| {
        let is_inside = left > 0;
        left = left.saturating_sub(character.len_utf8());
        is_inside
    });
    inside.into_iter().all(char::is_whitespace)
}

/// Returns the lines of `diagnostics` in `frame`, which shows `model`, of each line of the text at most `column_count` columns. They are in order and none is
/// over another: where several diagnostics cover the same text, the worst has it (DIAG-024). `diagnostics` are in the order of the text.
pub(crate) fn lines_in_view(diagnostics: &[Diagnostic], model: &EditorModel, frame: &EditorFrame, column_count: usize) -> Vec<DiagnosticLine> {
    let snapshot = model.snapshot();
    let (Some(first), Some(last)) = (frame.rows.first(), frame.rows.last()) else { return Vec::new() };
    let (Some(start), Some(end)) = (snapshot.line_start(line_of(first)), snapshot.line_end(line_of(last))) else { return Vec::new() };
    let in_view: Vec<(DrawnPlace, DiagnosticSeverity)> = diagnostics
        .iter()
        .take_while(|diagnostic| diagnostic.range.start <= end)
        .filter(|diagnostic| diagnostic.range.end >= start)
        .map(|diagnostic| (DrawnPlace::new(&snapshot, &diagnostic.range), diagnostic.severity))
        .collect();
    let mut lines = Vec::new();
    if in_view.is_empty() {
        return lines;
    }
    // The name of a collapsed region stands in the place of its line, whose text is not drawn then.
    for row in frame.rows.iter().filter(|row| row.collapsed_box.is_none() || !row.text.is_empty()) {
        let (Some(line_start), Some(text)) = (snapshot.line_start(line_of(row)), snapshot.line_text(line_of(row))) else { continue };
        let mut parts: Vec<(Range<usize>, DiagnosticSeverity)> =
            in_view.iter().filter_map(|(place, severity)| Some((place.on_line(line_start, &text)?, *severity))).collect();
        if parts.is_empty() {
            continue;
        }
        parts.sort_by_key(|(part, _)| part.start);
        let shown = row.first_column..row.first_column.saturating_add(column_count);
        add_lines_of_row(&mut lines, &parts, row.number, &text, shown, model.settings().column_layout());
    }
    lines
}

/// Adds the lines under `parts` of the line with the number `number` and the text `text` to `lines`, as far as they are in the columns `shown`. `parts` are in
/// the order in which they begin; an empty one is under one cell, also behind the last character.
fn add_lines_of_row(
    lines: &mut Vec<DiagnosticLine>,
    parts: &[(Range<usize>, DiagnosticSeverity)],
    number: usize,
    text: &str,
    shown: Range<usize>,
    layout: ColumnLayout,
) {
    let mut worst_there: Vec<Option<DiagnosticSeverity>> = vec![None; shown.len()];
    let mut put = |column: usize, severity: DiagnosticSeverity| {
        if let Some(there) = column.checked_sub(shown.start).and_then(|index| worst_there.get_mut(index)) {
            *there = Some(there.map_or(severity, |known| known.min(severity)));
        }
    };
    let mut parts_left = parts.iter().peekable();
    // Up to where the diagnostics of each severity cover the text, the worst first.
    let mut covered = [(DiagnosticSeverity::Error, 0_usize), (DiagnosticSeverity::Warning, 0), (DiagnosticSeverity::Message, 0)];
    let mut last_shown = None;
    for character in shown_characters(text, shown.clone(), layout) {
        while let Some((part, severity)) = parts_left.next_if(|(part, _)| part.start <= character.offset) {
            if part.is_empty() && part.start == character.offset {
                put(character.column, *severity);
            }
            for (_, until) in covered.iter_mut().filter(|(kind, _)| kind == severity) {
                *until = part.end.max(*until);
            }
        }
        let behind = character.column.saturating_add(character.count);
        if let Some((severity, _)) = covered.iter().find(|(_, until)| character.offset < *until) {
            (character.column..behind).for_each(|column| put(column, *severity));
        }
        last_shown = Some((character.offset, behind));
    }
    let mut behind_text = parts_left.filter(|(part, _)| part.is_empty() && part.start == text.len()).peekable();
    if behind_text.peek().is_some() {
        // The line ends in view, or is so far left of it that no character of it is shown.
        let end = match last_shown {
            Some((offset, behind)) => text.get(offset..).is_some_and(|rest| rest.chars().nth(1).is_none()).then_some(behind),
            None => Some(text_columns(text, layout)),
        };
        behind_text.for_each(|(_, severity)| end.into_iter().for_each(|column| put(column, *severity)));
    }
    for (column, severity) in shown.zip(worst_there).filter_map(|(column, worst)| Some((column, worst?))) {
        match lines.last_mut().filter(|line| line.number == number && line.severity == severity && line.columns.end == column) {
            Some(line) => line.columns.end = column.saturating_add(1),
            None => lines.push(DiagnosticLine { number, columns: column..column.saturating_add(1), severity }),
        }
    }
}
/// Returns the line of the text that `row` shows.
const fn line_of(row: &FrameRow) -> LineIndex {
    LineIndex::new(row.number.saturating_sub(1))
}

/// Returns the diagnostics of `model` whose line runs under the character at `offset`, or in the cell that begins there when that is the end of the line, or
/// also under the character before it when `is_end_included`, the worst first and then in the order of the text (DIAG-030, DIAG-033).
pub(crate) fn diagnostics_at(model: &EditorModel, offset: ByteOffset, is_end_included: bool) -> Vec<&Diagnostic> {
    let Some(found) = model.diagnostics() else { return Vec::new() };
    let snapshot = model.snapshot();
    let line = snapshot.line_of(offset);
    let (Some(line_start), Some(line_end)) = (snapshot.line_start(line), snapshot.line_end(line)) else { return Vec::new() };
    let mut on_line = found.diagnostics.iter().filter(|diagnostic| diagnostic.range.start <= line_end && diagnostic.range.end >= line_start).peekable();
    if on_line.peek().is_none() {
        return Vec::new();
    }
    let text = snapshot.line_text(line).unwrap_or_default();
    let mut there: Vec<&Diagnostic> =
        on_line.filter(|diagnostic| is_drawn_at(&snapshot, &diagnostic.range, offset, (line_start, &text), is_end_included)).collect();
    there.sort_by_key(|diagnostic| diagnostic.severity);
    there
}

/// Returns whether the line of a diagnostic at `range` of `snapshot` runs under the character at `offset`, as [`diagnostics_at`] has it.
pub(crate) fn is_marked_at(snapshot: &TextSnapshot, range: &Range<ByteOffset>, offset: ByteOffset) -> bool {
    let line = snapshot.line_of(offset);
    let on_line = snapshot.line_start(line).zip(snapshot.line_text(line));
    on_line.is_some_and(|(line_start, text)| is_drawn_at(snapshot, range, offset, (line_start, &text), false))
}

/// Does what [`is_marked_at`] does on the line that begins at `line_start` and has the text `text`, also for the character before `offset` when
/// `is_end_included`.
fn is_drawn_at(snapshot: &TextSnapshot, range: &Range<ByteOffset>, offset: ByteOffset, (line_start, text): (ByteOffset, &str), is_end_included: bool) -> bool {
    let in_line = offset.get().saturating_sub(line_start.get());
    let part = DrawnPlace::new(snapshot, range).on_line(line_start, text);
    part.is_some_and(|part| part.contains(&in_line) || (part.end == in_line && (is_end_included || part.is_empty())))
}

/// Paints the lines of `paint`, each directly under its text, which is in the middle of the row, however high that is (DIAG-022). `at` says where a place of
/// the text area is in the window. They take no room (DIAG-025).
pub(crate) fn paint_diagnostic_lines(paint: &EditorPaint, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window) {
    let geometry = &paint.geometry;
    let thickness = paint.diagnostic_line_thickness;
    let mut rows = paint.frame.rows.iter().peekable();
    for line in &paint.diagnostic_lines {
        while rows.next_if(|row| row.number < line.number).is_some() {}
        let Some(row) = rows.peek() else { return };
        let left = row.text_left + to_float(line.columns.start.saturating_sub(row.first_column)) * geometry.character_width;
        let top = row.top + f32::midpoint(geometry.line_height, geometry.text_height) - thickness * WAVE_HEIGHT;
        let style = UnderlineStyle { thickness: px(thickness), color: Some(to_color(color_of(line.severity, &paint.colors))), wavy: true };
        window.paint_underline(at(left, top), px(to_float(line.columns.len()) * geometry.character_width), &style);
    }
}

/// Returns the color of the line under a diagnostic of `severity`.
const fn color_of(severity: DiagnosticSeverity, colors: &ThemeColors) -> rustide_theme::ThemeColor {
    match severity {
        DiagnosticSeverity::Error => colors.error_line,
        DiagnosticSeverity::Warning => colors.warning_line,
        DiagnosticSeverity::Message => colors.message_line,
    }
}

#[cfg(test)]
#[path = "../tests/unit/diagnostic_lines.rs"]
mod tests;
