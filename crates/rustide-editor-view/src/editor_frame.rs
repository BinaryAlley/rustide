//! The [`EditorFrame`] type.

use std::{iter, ops::Range};

use gpui::Window;
use rustide_editor::{
    ColumnLayout, DisplayRow, EditorModel, LineLayout, Outlining, Selection, ShownCharacter, StructureKind, StructureRegion, VirtualSpace, next_column,
    region_directive_name, shown_characters, text_columns, visual_column,
};
use rustide_language::ReferenceCount;
use rustide_syntax::{Classification, ClassifiedSpan};
use rustide_text::{ByteOffset, FoldedLines, LineIndex, TextSnapshot};
use rustide_user_interface::HintPart;

use crate::{
    editor_geometry::{EditorGeometry, to_count, to_float},
    editor_painter::EditorPaint,
    hint_layout::HintLayout,
    overwrite_mode::columns_of_wide_caret,
    placeholder_marks::with_codes,
};

/// What one frame of the editor shows, worked out from the model without drawing: the visible rows, the selection,
/// the caret, the structure guides and the outlining marks, in pixels from the editor's top left corner. Only the
/// visible rows and columns are worked out, so a frame costs the same in a 100,000-line file as in a small one.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct EditorFrame {
    /// The visible rows, top to bottom.
    pub(crate) rows: Vec<FrameRow>,
    /// The selection's fill, a rectangle per row (EDITOR-034).
    pub(crate) selection: Vec<FrameRectangle>,
    /// The top left corner of every thin caret on a visible row (EDITOR-031, EDITOR-096).
    pub(crate) carets: Vec<(f32, f32)>,
    /// The carets that cover the character that typing would replace (OVERWRITE-020).
    pub(crate) wide_carets: Vec<FrameRectangle>,
    /// The top of the caret's row, when the caret line's box is drawn (EDITOR-032, EDITOR-033).
    pub(crate) caret_line_top: Option<f32>,
    /// The structure guides (EDITOR-020 to EDITOR-022).
    pub(crate) guides: Vec<FrameGuide>,
    /// The outlining glyphs and region lines (EDITOR-010 to EDITOR-012).
    pub(crate) outlines: Vec<FrameOutline>,
    /// The reference hints between the rows (REFHINT-001).
    pub(crate) hints: Vec<FrameHint>,
}

impl FrameHint {
    /// Returns where the parts of the line stand as `paint` paints them.
    pub(crate) fn layout(&self, paint: &EditorPaint, window: &Window) -> HintLayout {
        HintLayout::new(&self.text, &self.parts, &paint.hint_font, paint.hint_glyph, window)
    }
}

/// A reference hint.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FrameHint {
    /// The left edge, where the declaration below it begins.
    pub(crate) left: f32,
    /// The top edge.
    pub(crate) top: f32,
    /// The line of the declaration below it.
    pub(crate) line: LineIndex,
    /// The parts that a feature has put around the text (REFHINT-070).
    pub(crate) parts: Vec<HintPart>,
    /// What it says.
    pub(crate) text: String,
    /// How many references there are when a press on the text opens the list of them: not while that is not known, and not when there are none (REFHINT-006).
    pub(crate) listed: Option<ReferenceCount>,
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
    /// The visible text's classified runs, in order, together covering all of it.
    pub(crate) runs: Vec<ClassifiedRun>,
    /// Where the visible text starts.
    pub(crate) text_left: f32,
    /// The column of the line at which the visible text starts.
    pub(crate) first_column: usize,
    /// The byte of the line and the column at which the visible text goes on that is not the rest of a placeholder; `None` when there is no such text. What
    /// looks at the visible characters begins there, and not at the start of the line.
    pub(crate) first_character: Option<(usize, usize)>,
    /// Whether a character of the line is drawn as a placeholder in it (INVISCHAR-011).
    pub(crate) has_placeholders: bool,
    /// The box that stands for the hidden text, when the row is a collapsed region (EDITOR-016).
    pub(crate) collapsed_box: Option<CollapsedBox>,
    /// Whether the row stands for the folded lines of a comparison, with `number` that of the first one, and shows how many there are in its box
    /// (COMPARE-055).
    pub(crate) is_folded: bool,
    /// How many lines the row stands for: one, unless it stands for folded ones.
    pub(crate) line_count: usize,
}

/// A run of a row's visible text and its classification, which decides its color (specs/editor/syntax-coloring.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClassifiedRun {
    /// The run's length in bytes of the visible text.
    pub(crate) length: usize,
    /// What the run's text is; `None` for plain text.
    pub(crate) classification: Option<Classification>,
}

/// The box of a collapsed region and the replacement text in it (EDITOR-016, EDITOR-089).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CollapsedBox {
    /// Where the box is.
    pub(crate) rectangle: FrameRectangle,
    /// The replacement text.
    pub(crate) text: String,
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
    /// Where it starts.
    pub(crate) top: f32,
    /// Where the guide's dash pattern starts: the top of the whole guide, which may lie above this piece of it, so
    /// the dashes stay in step with the text while it scrolls (EDITOR-023).
    pub(crate) pattern_top: f32,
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

/// The directive that opens a named region, whose name a collapsed region shows (EDITOR-089).
const REGION_DIRECTIVE: &str = "#region";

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
        let first_row = geometry.place_at(display, 0.0, viewport.scroll_top).row.get();
        let end_row = first_row.saturating_add(geometry.rows_in(viewport.height)).saturating_add(2).min(display.row_count());
        let mut frame = Self::default();
        if first_row >= end_row {
            return frame;
        }
        let input = FrameInput { model, snapshot: model.snapshot(), geometry, viewport };
        for row in (first_row..end_row).map(DisplayRow::new) {
            frame.add_row(&input, row);
        }
        for row in display.hint_rows(DisplayRow::new(first_row)..DisplayRow::new(end_row)) {
            frame.add_hint(&input, *row);
        }
        let first_line = display.line_of_row(DisplayRow::new(first_row));
        let last_line = display.line_of_row(DisplayRow::new(end_row.saturating_sub(1)));
        frame.add_regions(&input, first_line, last_line, first_row..end_row);
        frame
    }

    /// Works out the text of `rows` of `model` alone, without the carets, the selection and the marks of the lines, each with its top in the frame in place of
    /// the one that it has in the text (STICKY-011).
    pub(crate) fn of_lines_alone(model: &EditorModel, geometry: &EditorGeometry, viewport: Viewport, rows: &[(DisplayRow, f32)]) -> Self {
        let input = FrameInput { model, snapshot: model.snapshot(), geometry, viewport };
        let mut whole = Self::default();
        for (row, _) in rows {
            whole.add_row(&input, *row);
        }
        let with_places = whole.rows.into_iter().zip(rows);
        let placed = with_places.map(|(row, (_, top))| FrameRow { top: *top, is_caret_line: false, collapsed_box: None, ..row });
        Self { rows: placed.collect(), ..Self::default() }
    }

    /// Adds the hint above `row`. It begins at the column where the declaration begins (REFHINT-003).
    fn add_hint(&mut self, input: &FrameInput<'_>, row: DisplayRow) {
        let FrameInput { model, geometry, viewport, .. } = input;
        let outlining = model.outlining();
        let line = outlining.display_map().line_of_row(row);
        let Some(hint) = outlining.reference_hints().at_line(line) else { return };
        let column = model.visual_column(hint.declaration.start);
        self.hints.push(FrameHint {
            left: geometry.x_of_column(to_float(column), viewport.scroll_left),
            top: geometry.y_of_shown_row(outlining.display_map(), row, viewport.scroll_top) - geometry.hint_height,
            line,
            parts: Vec::new(),
            text: hint.text(),
            listed: hint.count.filter(|_| hint.has_references()),
        });
    }

    /// Adds the row `row`, with its share of the selection and the caret.
    fn add_row(&mut self, input: &FrameInput<'_>, row: DisplayRow) {
        let FrameInput { model, snapshot, geometry, viewport } = input;
        let line = model.outlining().display_map().line_of_row(row);
        let layout = model.line_layout(line);
        let top = geometry.y_of_shown_row(model.outlining().display_map(), row, viewport.scroll_top);
        if let Some(folded) = model.outlining().display_map().folded_at(line) {
            self.add_folded_row(input, folded, top);
            return;
        }
        let text = snapshot.line_text(line).unwrap_or_default();
        let first_column = to_count(viewport.scroll_left.floor());
        let shown = ShownColumns { first: first_column, count: geometry.columns_in(viewport.width).saturating_add(2), layout };
        let VisibleText { text: visible, first_column: visible_start, first_character, runs, has_placeholders } =
            visible_columns(&text, &model.colored_spans_on_line(line), shown);
        let collapsed = collapsed_region_at(model.outlining(), snapshot, line, layout);
        let collapsed_box = collapsed.as_ref().map(|(_, replacement)| CollapsedBox {
            rectangle: FrameRectangle {
                left: geometry.x_of_column(to_float(replacement.column), viewport.scroll_left),
                top,
                width: geometry.character_width * to_float(replacement.text.chars().count()),
                height: geometry.line_height,
            },
            text: replacement.text.clone(),
        });
        let (visible, runs) = match &collapsed {
            Some((_, replacement)) if !replacement.keeps_line_text => (String::new(), Vec::new()),
            Some(_) | None => (visible, runs),
        };
        let row_text = RowText::new(snapshot, line, collapsed.as_ref(), layout);
        for (selection, space) in model.selections().overlapping(row_text.range.clone()) {
            self.selection.extend(row_text.selected_columns(snapshot, selection, space).map(|(start, end)| FrameRectangle {
                left: geometry.x_of_column(to_float(start), viewport.scroll_left),
                top,
                width: to_float(end.saturating_sub(start)) * geometry.character_width,
                height: geometry.line_height,
            }));
            if snapshot.line_of(selection.head) == line {
                self.add_caret(input, selection, space, top);
            }
        }
        let is_caret_line = line == model.caret_line();
        if is_caret_line {
            self.caret_line_top = (model.selections().is_single() && model.selection().is_empty()).then_some(top);
        }
        self.rows.push(FrameRow {
            top,
            number: line.get().saturating_add(1),
            is_caret_line,
            text: visible,
            runs,
            text_left: geometry.x_of_column(to_float(visible_start), viewport.scroll_left),
            first_column: visible_start,
            first_character,
            has_placeholders,
            collapsed_box,
            is_folded: false,
            line_count: 1,
        });
    }

    /// Adds the row at `top` that stands for `folded`, lines of a comparison that are not shown (COMPARE-055). A caret in them is at its start.
    fn add_folded_row(&mut self, input: &FrameInput<'_>, folded: FoldedLines, top: f32) {
        let FrameInput { model, snapshot, geometry, viewport } = input;
        let text = format!("{} equal lines", folded.count);
        let left = geometry.x_of_column(0.0, viewport.scroll_left);
        let width = geometry.character_width * to_float(text.chars().count());
        let rectangle = FrameRectangle { left, top, width, height: geometry.line_height };
        let lines = folded.first..LineIndex::new(folded.first.get().saturating_add(folded.count));
        let start = snapshot.line_start(lines.start).unwrap_or_default();
        let end = snapshot.line_start(lines.end).unwrap_or_else(|| snapshot.length());
        for (selection, _) in model.selections().overlapping(start..end) {
            if selection.start() < end && start < selection.end() {
                self.selection.push(rectangle);
            }
            if lines.contains(&snapshot.line_of(selection.head)) {
                self.carets.push((left, top));
            }
        }
        let is_caret_line = lines.contains(&model.caret_line());
        if is_caret_line {
            self.caret_line_top = (model.selections().is_single() && model.selection().is_empty()).then_some(top);
        }
        self.rows.push(FrameRow {
            top,
            number: folded.first.get().saturating_add(1),
            is_caret_line,
            text: String::new(),
            runs: Vec::new(),
            text_left: left,
            first_column: 0,
            first_character: None,
            has_placeholders: false,
            collapsed_box: Some(CollapsedBox { rectangle, text }),
            is_folded: true,
            line_count: folded.count,
        });
    }

    /// Adds the caret of `selection` on the row at `top`, `space` past the end of its line: as wide as the character that typing would replace, if there is
    /// one.
    fn add_caret(&mut self, input: &FrameInput<'_>, selection: Selection, space: VirtualSpace, top: f32) {
        let FrameInput { model, geometry, viewport, .. } = input;
        let column = model.visual_column(selection.head).saturating_add(space.head);
        let left = geometry.x_of_column(to_float(column), viewport.scroll_left);
        let Some(columns) = columns_of_wide_caret(model, selection) else {
            self.carets.push((left, top));
            return;
        };
        let width = to_float(columns) * geometry.character_width;
        if left + width > geometry.text_left {
            self.wide_carets.push(FrameRectangle { left, top, width, height: geometry.line_height });
        }
    }

    /// Adds the structure guides and outlining marks of the regions that reach the lines `first_line` to `last_line`.
    fn add_regions(&mut self, input: &FrameInput<'_>, first_line: LineIndex, last_line: LineIndex, rows: Range<usize>) {
        let FrameInput { model, snapshot, geometry, viewport } = input;
        let outlining = model.outlining();
        let display = outlining.display_map();
        let visible_range = snapshot.line_start(first_line).unwrap_or_default()..snapshot.line_end(last_line).unwrap_or_default();
        let visible_regions = outlining.regions().reaching(visible_range.clone()).filter(|region| region.header <= visible_range.end);
        for region in visible_regions {
            if model.settings().should_show_structure_guides {
                add_guide(&mut self.guides, &region, input, &rows);
            }
            if model.settings().should_show_outlining && region.is_collapsible() && !display.is_hidden(region.header_line(snapshot)) {
                let header_row = display.row_of_line(region.header_line(snapshot));
                let close_row = display.row_of_line(region.close_line(snapshot));
                self.outlines.push(FrameOutline {
                    header_top: geometry.y_of_shown_row(display, header_row, viewport.scroll_top),
                    is_collapsed: outlining.is_collapsed(&region),
                    bottom: geometry.y_of_shown_row(display, close_row, viewport.scroll_top) + geometry.line_height,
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

/// The text that a row stands for, of which selections cover a part.
struct RowText<'names> {
    /// The line, with the text that is hidden behind it.
    range: Range<ByteOffset>,
    /// The column where the box ends that stands for the hidden text, when there is some.
    box_end: Option<usize>,
    /// How the line is drawn.
    layout: LineLayout<'names>,
}

impl<'names> RowText<'names> {
    /// Returns the text of the row of `line`, with what [`collapsed_region_at`] found there.
    fn new(snapshot: &TextSnapshot, line: LineIndex, collapsed: Option<&(Range<ByteOffset>, Replacement)>, layout: LineLayout<'names>) -> Self {
        let start = snapshot.line_start(line).unwrap_or_default();
        let end = collapsed.map_or_else(|| snapshot.line_end(line).unwrap_or_default(), |(hidden, _)| hidden.end);
        Self { range: start..end, box_end: collapsed.map(|(_, replacement)| replacement.end_column()), layout }
    }

    /// Returns the columns of the row that `selection` covers with `space` past the end of the line, or `None` when it covers none.
    fn selected_columns(&self, snapshot: &TextSnapshot, selection: Selection, space: VirtualSpace) -> Option<(usize, usize)> {
        if space == VirtualSpace::default() {
            selection_span(snapshot, selection.range(), self.range.clone(), self.layout, self.box_end).filter(|_| !selection.is_empty())
        } else {
            virtual_span(snapshot, selection, space, self.layout)
        }
    }
}

/// Returns whether the character cell at a line and a visual column is drawn as selected, a selected line break and the box of a collapsed region included
/// (TEXTDRAG-001).
pub(crate) fn is_selected_at(model: &EditorModel, (line, column): (LineIndex, usize)) -> bool {
    let snapshot = model.snapshot();
    if line > snapshot.last_line() {
        return false;
    }
    let layout = model.line_layout(line);
    let row = RowText::new(&snapshot, line, collapsed_region_at(model.outlining(), &snapshot, line, layout).as_ref(), layout);
    let mut covered = model.selections().overlapping(row.range.clone()).filter_map(|(selection, space)| row.selected_columns(&snapshot, selection, space));
    covered.any(|(start, end)| (start..end).contains(&column))
}

/// Returns the line and the visual column at which `offset` shows: in a collapsed region, those at the end of the box that stands for it (TEXTDRAG-010).
pub(crate) fn shown_cell(model: &EditorModel, offset: ByteOffset) -> (LineIndex, usize) {
    let snapshot = model.snapshot();
    let display = model.outlining().display_map();
    let line = snapshot.line_of(offset);
    let shown_line = display.line_of_row(display.row_of_line(line));
    let collapsed = if shown_line == line { None } else { collapsed_region_at(model.outlining(), &snapshot, shown_line, model.line_layout(shown_line)) };
    let column = collapsed.map_or_else(|| model.visual_column(offset), |(_, replacement)| replacement.end_column());
    (shown_line, column)
}

/// The text a collapsed region shows in its box, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Replacement {
    /// The text in the box.
    text: String,
    /// The column where the box starts.
    column: usize,
    /// Whether the header line's own text shows before the box; a `#region` shows only its name (EDITOR-089).
    keeps_line_text: bool,
}

impl Replacement {
    /// Returns the column where the box ends.
    fn end_column(&self) -> usize {
        self.column.saturating_add(self.text.chars().count())
    }
}

/// Returns the hidden text of the collapsed region whose header is `line`, and what its box shows, if there is one.
fn collapsed_region_at(outlining: &Outlining, snapshot: &TextSnapshot, line: LineIndex, layout: LineLayout<'_>) -> Option<(Range<ByteOffset>, Replacement)> {
    let header = outlining.region_at_header(line, snapshot).filter(|region| outlining.is_collapsed(region))?;
    let text = snapshot.line_text(line).unwrap_or_default();
    let trimmed = text.trim_start();
    let region_name = region_directive_name(&text).filter(|_| header.kind == StructureKind::Directive);
    let replacement = match region_name {
        Some(name) => Replacement {
            text: if name.is_empty() { REGION_DIRECTIVE.to_owned() } else { with_codes(name, layout.characters()) },
            column: text_columns(text.get(..text.len().saturating_sub(trimmed.len())).unwrap_or_default(), layout),
            keeps_line_text: false,
        },
        None => Replacement { text: COLLAPSED_TEXT.to_owned(), column: text_columns(&text, layout).saturating_add(1), keeps_line_text: true },
    };
    Some((Outlining::collapsed_range(&header, snapshot), replacement))
}

/// Adds the visible pieces of `region`'s structure guide to `guides`, when it is expanded and has lines between its
/// delimiters. The guide sits at the indentation of the line where the construct begins (EDITOR-021), and leaves out
/// the rows whose text reaches its column, so it never crosses a character (EDITOR-087).
fn add_guide(guides: &mut Vec<FrameGuide>, region: &StructureRegion, input: &FrameInput<'_>, rows: &Range<usize>) {
    let FrameInput { model, snapshot, geometry, viewport } = input;
    let outlining = model.outlining();
    let display = outlining.display_map();
    let lines = region.guide_lines(snapshot);
    if lines.is_empty() || outlining.is_collapsed(region) || display.is_hidden(region.header_line(snapshot)) {
        return;
    }
    let layout = model.settings().column_layout();
    let column = indentation_columns(&snapshot.line_text(region.start_line(snapshot)).unwrap_or_default(), layout);
    let left = (geometry.x_of_column(to_float(column), viewport.scroll_left) + geometry.character_width / 3.0).round();
    if left < geometry.text_left {
        return;
    }
    let (first_row, last_row) = (display.row_of_line(*lines.start()).get(), display.row_of_line(*lines.end()).get());
    // A guide goes on through the hints beside it, but not through that of a row that it does not go on beside (REFHINT-004).
    let top_of = |row: usize| top_with_hint(input, DisplayRow::new(row));
    let pattern_top = top_of(first_row);
    let mut piece_start = None;
    for row in first_row.max(rows.start)..=last_row.min(rows.end.saturating_sub(1)) {
        let text = snapshot.line_text(display.line_of_row(DisplayRow::new(row))).unwrap_or_default();
        let is_crossed = !text.trim().is_empty() && indentation_columns(&text, layout) <= column;
        match (is_crossed, piece_start) {
            (false, None) => piece_start = Some(row),
            (true, Some(start)) => {
                guides.push(FrameGuide { left, top: top_of(start), pattern_top, bottom: top_of(row) });
                piece_start = None;
            }
            (false, Some(_)) | (true, None) => {}
        }
    }
    if let Some(start) = piece_start {
        let end = last_row.min(rows.end.saturating_sub(1)).saturating_add(1);
        guides.push(FrameGuide { left, top: top_of(start), pattern_top, bottom: top_of(end) });
    }
}

/// Returns the top of `row`, or that of the hint above it when it has one.
fn top_with_hint(input: &FrameInput<'_>, row: DisplayRow) -> f32 {
    let display = input.model.outlining().display_map();
    let top = input.geometry.y_of_shown_row(display, row, input.viewport.scroll_top);
    if display.has_hint(row) { top - input.geometry.hint_height } else { top }
}

/// Returns the columns the leading spaces and tabs of `text` span.
fn indentation_columns(text: &str, layout: ColumnLayout) -> usize {
    text.chars().take_while(|character| *character == ' ' || *character == '\t').fold(0, |column, character| next_column(column, character, layout))
}

/// Returns the columns of the selection `selected` on the row showing `row`: from its start to its end, one column
/// further when it goes on past the row's end. On a collapsed row, whose box ends at column `box_end`, a selection
/// reaching into the hidden text covers the box.
fn selection_span(
    snapshot: &TextSnapshot,
    selected: Range<ByteOffset>,
    row: Range<ByteOffset>,
    layout: LineLayout<'_>,
    box_end: Option<usize>,
) -> Option<(usize, usize)> {
    if selected.end < row.start || selected.start > row.end || (selected.end == row.start && selected.start < row.start) {
        return None;
    }
    let column = |offset: ByteOffset| match box_end {
        Some(end) if offset > snapshot.line_end(snapshot.line_of(row.start)).unwrap_or(row.end) => end,
        _ => visual_column(snapshot, offset, layout),
    };
    let start = column(selected.start.max(row.start));
    let mut end = column(selected.end.min(row.end));
    if selected.end > row.end {
        end = end.saturating_add(1);
    }
    (end > start).then_some((start, end))
}

/// Returns the columns a column caret's selection covers on its line, `space` past the line's end at either end, or
/// `None` when it covers none (EDITOR-034, EDITOR-104).
fn virtual_span(snapshot: &TextSnapshot, selection: Selection, space: VirtualSpace, layout: LineLayout<'_>) -> Option<(usize, usize)> {
    let anchor = visual_column(snapshot, selection.anchor, layout).saturating_add(space.anchor);
    let head = visual_column(snapshot, selection.head, layout).saturating_add(space.head);
    let (start, end) = (anchor.min(head), anchor.max(head));
    (end > start).then_some((start, end))
}

/// Which columns of a line a row shows.
#[derive(Debug, Clone, Copy)]
struct ShownColumns<'names> {
    /// The first column shown.
    first: usize,
    /// How many columns are shown.
    count: usize,
    /// How the line is drawn.
    layout: LineLayout<'names>,
}

/// The part of a line that a row shows.
struct VisibleText {
    /// The text as it is drawn.
    text: String,
    /// The column at which it starts.
    first_column: usize,
    /// The byte and the column of the first character that is not drawn as a placeholder, of which only the rest may be shown.
    first_character: Option<(usize, usize)>,
    /// Its classified runs, in order, together covering all of it.
    runs: Vec<ClassifiedRun>,
    /// Whether a placeholder is in it.
    has_placeholders: bool,
}

/// Returns the part of the line `text` that `shown` shows, with tabs drawn as spaces, placeholders as their codes and control characters as a
/// replacement character, the column it starts at, and its runs classified by `spans`, the line's classified spans
/// counted in bytes from the line's start.
fn visible_columns(text: &str, spans: &[ClassifiedSpan], shown: ShownColumns<'_>) -> VisibleText {
    let mut visible = String::new();
    let mut runs: Vec<ClassifiedRun> = Vec::new();
    let mut remaining_spans = spans.iter().peekable();
    let mut start = None;
    let mut first_character = None;
    let mut has_placeholders = false;
    for ShownCharacter { offset, column, glyph, count } in shown_characters(text, shown.first..shown.first.saturating_add(shown.count), shown.layout) {
        start.get_or_insert(column);
        visible.extend(iter::repeat_n(glyph, count));
        // Only the letters of a code stand for a character of another kind than they are. Those of a name that is typed stand for all of the one before.
        if shown.layout.name_at(offset).is_some() {
            // What goes on in the middle of a name is not known by its byte.
        } else if glyph.is_ascii() && text.as_bytes().get(offset).is_some_and(|byte| !byte.is_ascii()) {
            has_placeholders = true;
        } else {
            first_character.get_or_insert((offset, column));
        }
        while remaining_spans.next_if(|span| span.range.end.get() <= offset).is_some() {}
        let classification = remaining_spans.peek().filter(|span| span.range.start.get() <= offset).map(|span| span.classification);
        let length = glyph.len_utf8().saturating_mul(count);
        match runs.last_mut() {
            Some(run) if run.classification == classification => run.length = run.length.saturating_add(length),
            Some(_) | None => runs.push(ClassifiedRun { length, classification }),
        }
    }
    VisibleText { text: visible, first_column: start.unwrap_or(shown.first), first_character, runs, has_placeholders }
}

#[cfg(test)]
#[path = "../tests/unit/editor_frame.rs"]
mod tests;
