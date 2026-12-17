//! The [`EditorFrame`] type.

use std::{iter, ops::Range};

use rustide_editor::{DisplayRow, EditorModel, Outlining, StructureRegion, visual_column};
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::editor_geometry::{EditorGeometry, to_count, to_float};

/// What one frame of the editor shows, worked out from the model without drawing: the visible rows, the selection,
/// the caret, the structure guides and the outlining marks, in pixels from the editor's top left corner. Only the
/// visible rows and columns are worked out, so a frame costs the same in a 100,000-line file as in a small one.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct EditorFrame {
    /// The visible rows, top to bottom.
    pub(crate) rows: Vec<FrameRow>,
    /// The selection's fill, a rectangle per row (EDITOR-034).
    pub(crate) selection: Vec<FrameRectangle>,
    /// The caret's top left corner, when its row is visible (EDITOR-031).
    pub(crate) caret: Option<(f32, f32)>,
    /// The top of the caret's row, when the caret line's box is drawn (EDITOR-032, EDITOR-033).
    pub(crate) caret_line_top: Option<f32>,
    /// The structure guides (EDITOR-020 to EDITOR-022).
    pub(crate) guides: Vec<FrameGuide>,
    /// The outlining glyphs and region lines (EDITOR-010 to EDITOR-012).
    pub(crate) outlines: Vec<FrameOutline>,
}

/// One visible row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FrameRow {
    /// The row's top.
    pub(crate) top: f32,
    /// The line's 1-based number (EDITOR-004).
    pub(crate) number: usize,
    /// Whether the caret is on this row (EDITOR-005).
    pub(crate) is_caret_line: bool,
    /// The visible part of the line's text, with tabs drawn as spaces.
    pub(crate) text: String,
    /// Where the visible text starts.
    pub(crate) text_left: f32,
    /// The box that stands for the hidden text, when the row is a collapsed region (EDITOR-016).
    pub(crate) collapsed_box: Option<FrameRectangle>,
}

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FrameRectangle {
    /// The left edge.
    pub(crate) left: f32,
    /// The top edge.
    pub(crate) top: f32,
    /// The width.
    pub(crate) width: f32,
    /// The height.
    pub(crate) height: f32,
}

/// A dashed structure guide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FrameGuide {
    /// The guide's horizontal position.
    pub(crate) left: f32,
    /// Where it starts; the dash pattern starts here.
    pub(crate) top: f32,
    /// Where it ends.
    pub(crate) bottom: f32,
}

/// The outlining mark of a collapsible region.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FrameOutline {
    /// The top of the header row, where the glyph is.
    pub(crate) header_top: f32,
    /// Whether the region is collapsed: a right-pointing glyph and no line.
    pub(crate) is_collapsed: bool,
    /// The bottom of the region's last row, where the line turns right.
    pub(crate) bottom: f32,
}

/// The text a collapsed region's box shows (EDITOR-016; the replacement text of code blocks is open in the spec).
pub(crate) const COLLAPSED_TEXT: &str = "...";

/// Where the view is and how large it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Viewport {
    /// How many rows the view is scrolled down.
    pub(crate) scroll_top: f32,
    /// How many columns the view is scrolled right.
    pub(crate) scroll_left: f32,
    /// The text area's width, from the editor's left edge.
    pub(crate) width: f32,
    /// The text area's height.
    pub(crate) height: f32,
}

impl EditorFrame {
    /// Works out the frame of `model` in `viewport`.
    pub(crate) fn build(model: &EditorModel, geometry: &EditorGeometry, viewport: Viewport) -> Self {
        let display = model.outlining().display_map();
        let first_row = to_count(viewport.scroll_top.floor());
        let end_row = first_row.saturating_add(geometry.rows_in(viewport.height)).saturating_add(2).min(display.row_count());
        let mut frame = Self::default();
        if first_row >= end_row {
            return frame;
        }
        let input = FrameInput { model, snapshot: model.snapshot(), geometry, viewport };
        for row in (first_row..end_row).map(DisplayRow::new) {
            frame.add_row(&input, row);
        }
        let first_line = display.line_of_row(DisplayRow::new(first_row));
        let last_line = display.line_of_row(DisplayRow::new(end_row.saturating_sub(1)));
        frame.add_regions(&input, first_line, last_line);
        frame
    }

    /// Adds the row `row`, with its share of the selection and the caret.
    fn add_row(&mut self, input: &FrameInput<'_>, row: DisplayRow) {
        let FrameInput { model, snapshot, geometry, viewport } = input;
        let tab_size = model.settings().tab_size;
        let line = model.outlining().display_map().line_of_row(row);
        let top = geometry.y_of_row(row, viewport.scroll_top);
        let text = snapshot.line_text(line).unwrap_or_default();
        let first_column = to_count(viewport.scroll_left.floor());
        let (visible, visible_start) = visible_columns(&text, tab_size, first_column, geometry.columns_in(viewport.width).saturating_add(2));
        let line_end_column = text_columns(&text, tab_size);
        let collapsed = collapsed_region_at(model.outlining(), snapshot, line);
        let collapsed_box = collapsed.as_ref().map(|_| FrameRectangle {
            left: geometry.x_of_column(to_float(line_end_column.saturating_add(1)), viewport.scroll_left),
            top,
            width: geometry.character_width * to_float(COLLAPSED_TEXT.len()),
            height: geometry.line_height,
        });
        let selection = model.selection();
        if !selection.is_empty() {
            let row_start = snapshot.line_start(line).unwrap_or_default();
            let row_end = collapsed.as_ref().map_or_else(|| snapshot.line_end(line).unwrap_or_default(), |hidden| hidden.end);
            let span = selection_span(snapshot, selection.range(), row_start..row_end, tab_size, collapsed_box.map(|_| line_end_column));
            self.selection.extend(span.map(|(start, end)| FrameRectangle {
                left: geometry.x_of_column(to_float(start), viewport.scroll_left),
                top,
                width: to_float(end.saturating_sub(start)) * geometry.character_width,
                height: geometry.line_height,
            }));
        }
        let is_caret_line = line == model.caret_line();
        if is_caret_line {
            self.caret = Some((geometry.x_of_column(to_float(visual_column(snapshot, selection.head, tab_size)), viewport.scroll_left), top));
            self.caret_line_top = selection.is_empty().then_some(top);
        }
        self.rows.push(FrameRow {
            top,
            number: line.get().saturating_add(1),
            is_caret_line,
            text: visible,
            text_left: geometry.x_of_column(to_float(visible_start), viewport.scroll_left),
            collapsed_box,
        });
    }

    /// Adds the structure guides and outlining marks of the regions that reach the lines `first_line` to `last_line`.
    fn add_regions(&mut self, input: &FrameInput<'_>, first_line: LineIndex, last_line: LineIndex) {
        let FrameInput { model, snapshot, geometry, viewport } = input;
        let outlining = model.outlining();
        let display = outlining.display_map();
        let visible_range = snapshot.line_start(first_line).unwrap_or_default()..snapshot.line_end(last_line).unwrap_or_default();
        let visible_regions = outlining.regions().iter().filter(|region| region.header <= visible_range.end && region.close >= visible_range.start);
        for region in visible_regions {
            if model.settings().should_show_structure_guides
                && let Some(guide) = guide_of(region, model, geometry, *viewport, snapshot)
            {
                self.guides.push(guide);
            }
            if model.settings().should_show_outlining && region.is_collapsible() && !display.is_hidden(region.header_line(snapshot)) {
                let header_row = display.row_of_line(region.header_line(snapshot));
                let close_row = display.row_of_line(region.close_line(snapshot));
                self.outlines.push(FrameOutline {
                    header_top: geometry.y_of_row(header_row, viewport.scroll_top),
                    is_collapsed: outlining.is_collapsed(region),
                    bottom: geometry.y_of_row(close_row, viewport.scroll_top) + geometry.line_height,
                });
            }
        }
    }
}

/// What a frame is worked out from.
struct FrameInput<'model> {
    /// The document.
    model: &'model EditorModel,
    /// Its text.
    snapshot: TextSnapshot,
    /// Where the margins, rows and columns are.
    geometry: &'model EditorGeometry,
    /// Where the view is.
    viewport: Viewport,
}

/// Returns the hidden text of the collapsed region whose header is `line`, if there is one.
fn collapsed_region_at(outlining: &Outlining, snapshot: &TextSnapshot, line: LineIndex) -> Option<Range<ByteOffset>> {
    let header = outlining.region_at_header(line, snapshot).filter(|region| outlining.is_collapsed(region))?;
    Some(Outlining::collapsed_range(&header, snapshot))
}

/// Returns the structure guide of `region`, when it is expanded and has lines between its delimiters.
fn guide_of(region: &StructureRegion, model: &EditorModel, geometry: &EditorGeometry, viewport: Viewport, snapshot: &TextSnapshot) -> Option<FrameGuide> {
    let outlining = model.outlining();
    let display = outlining.display_map();
    let lines = region.guide_lines(snapshot);
    if lines.is_empty() || outlining.is_collapsed(region) || display.is_hidden(region.header_line(snapshot)) {
        return None;
    }
    let header_text = snapshot.line_text(region.header_line(snapshot)).unwrap_or_default();
    let indentation: String = header_text.chars().take_while(|character| *character == ' ' || *character == '\t').collect();
    let column = text_columns(&indentation, model.settings().tab_size);
    let left = (geometry.x_of_column(to_float(column), viewport.scroll_left) + geometry.character_width / 3.0).round();
    if left < geometry.text_left {
        return None;
    }
    Some(FrameGuide {
        left,
        top: geometry.y_of_row(display.row_of_line(*lines.start()), viewport.scroll_top),
        bottom: geometry.y_of_row(display.row_of_line(*lines.end()), viewport.scroll_top) + geometry.line_height,
    })
}

/// Returns the columns of the selection `selected` on the row showing `row`: from its start to its end, one column
/// further when it goes on past the row's end. On a collapsed row, whose text ends at column `collapsed_after`, a
/// selection reaching into the hidden text covers the box.
fn selection_span(
    snapshot: &TextSnapshot,
    selected: Range<ByteOffset>,
    row: Range<ByteOffset>,
    tab_size: usize,
    collapsed_after: Option<usize>,
) -> Option<(usize, usize)> {
    if selected.end < row.start || selected.start > row.end || (selected.end == row.start && selected.start < row.start) {
        return None;
    }
    let column = |offset: ByteOffset| match collapsed_after {
        Some(text_end) if offset > snapshot.line_end(snapshot.line_of(row.start)).unwrap_or(row.end) => {
            text_end.saturating_add(1).saturating_add(COLLAPSED_TEXT.len())
        }
        _ => visual_column(snapshot, offset, tab_size),
    };
    let start = column(selected.start.max(row.start));
    let mut end = column(selected.end.min(row.end));
    if selected.end > row.end {
        end = end.saturating_add(1);
    }
    (end > start).then_some((start, end))
}

/// Returns the columns `text` spans, with tabs reaching the next tab stop.
fn text_columns(text: &str, tab_size: usize) -> usize {
    text.chars().fold(0, |column, character| next_column(column, character, tab_size))
}

/// Returns the column after `character` drawn at `column`.
fn next_column(column: usize, character: char, tab_size: usize) -> usize {
    if character == '\t' {
        let size = tab_size.max(1);
        column.saturating_add(size).saturating_sub(column % size)
    } else {
        column.saturating_add(1)
    }
}

/// Returns the part of `text` drawn in the `count` columns from `first`, with tabs as spaces and other control
/// characters as a replacement mark, and the column it starts at.
fn visible_columns(text: &str, tab_size: usize, first: usize, count: usize) -> (String, usize) {
    let end = first.saturating_add(count);
    let mut visible = String::new();
    let mut start = None;
    let mut column = 0_usize;
    for character in text.chars() {
        if column >= end {
            break;
        }
        let next = next_column(column, character, tab_size);
        if next > first {
            let shown_from = column.max(first);
            start.get_or_insert(shown_from);
            match character {
                '\t' => visible.extend(iter::repeat_n(' ', next.saturating_sub(shown_from))),
                character if character.is_control() => visible.push('\u{fffd}'),
                character => visible.push(character),
            }
        }
        column = next;
    }
    (visible, start.unwrap_or(first))
}

#[cfg(test)]
#[path = "../tests/unit/editor_frame.rs"]
mod tests;
