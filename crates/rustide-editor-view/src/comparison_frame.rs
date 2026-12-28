//! What a comparison adds to the frame of an editor: the fills of the lines that differ, the boxes of their changed words, and the room for lines that only
//! the other text has (COMPARE-030 to COMPARE-035).

use std::ops::Range;

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, fill, point, px, quad, size};
use rustide_editor::{ComparedRows, DisplayMap, EditorModel, RowArrangement, shown_characters_from};
use rustide_text::{ByteOffset, ComparedSide, LineIndex};
use rustide_theme::{ThemeColor, ThemeColors, ThemeMetrics};
use rustide_user_interface::to_color;

use crate::{
    comparison_modes::DifferenceDisplay,
    editor_frame::{EditorFrame, FrameRectangle, FrameRow, Viewport},
    editor_geometry::{EditorGeometry, to_float},
};

/// The two ends of a line, each from the left and from the top.
pub(crate) type LineEnds = ((f32, f32), (f32, f32));

/// The difference's fills, boxes and room of one of two compared texts that are in view, worked out without drawing, in pixels from the editor's top left
/// corner. Only what is in view is worked out (COMPARE-111).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ComparisonFrame {
    /// Which of the texts it is: the lines at the left are removed ones, those at the right added ones.
    pub(crate) side: ComparedSide,
    /// The lines that differ, from the top to the bottom.
    pub(crate) lines: Vec<DifferingLine>,
    /// The boxes of the changed words (COMPARE-032).
    pub(crate) words: Vec<FrameRectangle>,
    /// The room for lines that only the other text has, over the width of the view (COMPARE-033).
    pub(crate) fillers: Vec<FrameRectangle>,
}

/// A line that differs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DifferingLine {
    /// The top of its fill, which begins where the line above it in the same difference ends.
    pub(crate) top: f32,
    /// The height of its fill.
    pub(crate) height: f32,
    /// The top of its row, in which its sign stands.
    pub(crate) row_top: f32,
    /// Whether some of its words are marked, and the line has the weaker fill therefore.
    pub(crate) has_words: bool,
    /// Where its visible text ends.
    pub(crate) text_right: f32,
    /// Whether the line above it is in the same difference, in view or not.
    pub(crate) joins_above: bool,
    /// Whether the line below it is.
    pub(crate) joins_below: bool,
}

/// The sizes of a comparison at the zoom, from the theme.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ComparisonMetrics {
    /// The width of the strip with the signs.
    pub(crate) sign_strip_width: f32,
    /// How far the strip is from the text.
    sign_strip_gap: f32,
    /// The thickness of the border of a changed word, whose middle is the edge of the word.
    pub(crate) word_border: f32,
    /// The thickness of the slanted lines in the room for lines that only the other text has.
    pub(crate) filler_line_width: f32,
    /// How far those lines are from each other.
    pub(crate) filler_line_distance: f32,
    /// How lines and words are marked.
    pub(crate) display: DifferenceDisplay,
}

impl ComparisonMetrics {
    /// Returns the sizes that `metrics` sets, `scale` times as large, for differences that are marked as `display` says.
    pub(crate) fn of(metrics: &ThemeMetrics, scale: f32, display: DifferenceDisplay) -> Self {
        Self {
            sign_strip_width: metrics.comparison_sign_strip_width.get() * scale,
            sign_strip_gap: metrics.comparison_sign_strip_gap.get() * scale,
            word_border: metrics.comparison_word_border_width.get() * scale,
            filler_line_width: metrics.comparison_filler_line_width.get(),
            filler_line_distance: metrics.comparison_filler_line_distance.get(),
            display,
        }
    }

    /// Returns where the strip with the signs is, beside a text that begins at `text_left` (COMPARE-031).
    pub(crate) fn sign_strip(&self, text_left: f32) -> Range<f32> {
        let end = text_left - self.sign_strip_gap;
        end - self.sign_strip_width..end
    }
}

impl ComparisonFrame {
    /// Works out what the comparison adds to `frame`, the frame of `model` in `viewport`, or returns `None` when the text is not compared with another one.
    pub(crate) fn build(model: &EditorModel, frame: &EditorFrame, geometry: &EditorGeometry, viewport: Viewport) -> Option<Self> {
        let display = model.outlining().display_map();
        let compared = display.compared_rows()?;
        let (comparison, side) = (compared.comparison(), compared.side());
        let mut found = Self { side, lines: Vec::new(), words: Vec::new(), fillers: Vec::new() };
        let mut line_above: Option<(usize, f32)> = None;
        for row in &frame.rows {
            let line = LineIndex::new(row.number.saturating_sub(1));
            let Some(place) = comparison.row_of(side, line).filter(|place| comparison.row(*place).is_some_and(|compared_row| !compared_row.is_equal)) else {
                line_above = None;
                continue;
            };
            let bottom = row.top + geometry.line_height;
            // Room for a hint within a difference belongs to it (COMPARE-031).
            let own_above = line_above.filter(|(above, _)| above.saturating_add(1) == place).map(|(_, bottom_above)| bottom_above);
            let top = own_above.unwrap_or_else(|| row.top - room_below_removed_lines(display, compared, line, geometry));
            let words = comparison.changed_words(side, line);
            found.add_words(model, row, (geometry, viewport), &words);
            let is_changed = |number: Option<usize>| number.is_some_and(|number| comparison.is_changed(side, LineIndex::new(number)));
            found.lines.push(DifferingLine {
                top,
                height: bottom - top,
                row_top: row.top,
                has_words: !words.is_empty(),
                text_right: row.text_left + to_float(row.text.chars().count()) * geometry.character_width,
                joins_above: is_changed(line.get().checked_sub(1)),
                joins_below: is_changed(line.get().checked_add(1)),
            });
            line_above = Some((place, bottom));
        }
        if compared.arrangement() == RowArrangement::Joined {
            // The removed lines are drawn in the room for them (COMPARE-053).
            return Some(found);
        }
        let shown = viewport.scroll_top..viewport.scroll_top + viewport.height / geometry.line_height;
        found.fillers = display
            .filler_rows(shown, geometry.hint_height_in_rows())
            .into_iter()
            .map(|rows| FrameRectangle {
                left: geometry.text_left,
                top: (rows.start - viewport.scroll_top) * geometry.line_height,
                width: (viewport.width - geometry.text_left).max(0.0),
                height: (rows.end - rows.start) * geometry.line_height,
            })
            .collect();
        Some(found)
    }

    /// Returns the fill and the border of the marks of this text's differences in the scroll bar (COMPARE-039).
    pub(crate) const fn scroll_bar_colors(&self, colors: &ThemeColors) -> (ThemeColor, ThemeColor) {
        match self.side {
            ComparedSide::Left => (colors.comparison_removed_scroll_mark, colors.comparison_removed_scroll_mark_border),
            ComparedSide::Right => (colors.comparison_added_scroll_mark, colors.comparison_added_scroll_mark_border),
        }
    }

    /// Adds the boxes of those of `words` that are in view, in one pass over the visible characters of their line, which `row` shows. The words are in order
    /// and counted from the start of the line. A box that begins or ends out of view does so here too.
    fn add_words(&mut self, model: &EditorModel, row: &FrameRow, (geometry, viewport): (&EditorGeometry, Viewport), words: &[Range<ByteOffset>]) {
        let Some((first_offset, first_column)) = row.first_character.filter(|_| !words.is_empty()) else { return };
        let snapshot = model.snapshot();
        let text = snapshot.line_text(LineIndex::new(row.number.saturating_sub(1))).unwrap_or_default();
        let characters = text.get(first_offset..).unwrap_or_default().char_indices().map(|(offset, character)| (first_offset + offset, character));
        let columns = row.first_column..row.first_column.saturating_add(geometry.columns_in(viewport.width)).saturating_add(1);
        let mut in_view = words.get(words.partition_point(|word| word.end.get() <= first_offset)..).unwrap_or_default().iter().peekable();
        let left_of = |column: usize| geometry.x_of_column(to_float(column), viewport.scroll_left);
        let mut open: Option<f32> = None;
        let mut end_column = row.first_column;
        let shown = shown_characters_from(characters, first_column, columns, model.line_layout(LineIndex::new(row.number.saturating_sub(1))));
        for character in shown.take_while(|character| left_of(character.column) <= viewport.width) {
            if let Some(left) = open
                && in_view.next_if(|word| word.end.get() <= character.offset).is_some()
            {
                self.add_word(left, left_of(character.column), row.top, geometry);
                open = None;
            }
            if open.is_none() && in_view.peek().is_some_and(|word| word.start.get() <= character.offset) {
                // What begins before the visible characters has its left border out of view.
                let is_cut = character.offset == first_offset && in_view.peek().is_some_and(|word| word.start.get() < first_offset);
                open = Some(left_of(character.column) - if is_cut { 2.0 * geometry.character_width } else { 0.0 });
            }
            end_column = character.column.saturating_add(character.count);
        }
        if let (Some(left), Some(word)) = (open, in_view.peek()) {
            let is_cut = left_of(end_column) >= viewport.width && word.end.get() < text.len();
            self.add_word(left, left_of(end_column) + if is_cut { 2.0 * geometry.character_width } else { 0.0 }, row.top, geometry);
        }
    }

    /// Adds the box of a word from `left` to `right` in the row at `top`.
    fn add_word(&mut self, left: f32, right: f32, top: f32, geometry: &EditorGeometry) {
        self.words.push(FrameRectangle { left, top, width: right - left, height: geometry.line_height });
    }

    /// Returns the fill of each line that differs, with whether it is the weaker one, in the text that reaches from the first number of `area` to the second
    /// (COMPARE-091).
    pub(crate) fn line_fills(&self, display: DifferenceDisplay, (left, right): (f32, f32)) -> Vec<(FrameRectangle, bool)> {
        let end_of = |line: &DifferingLine| match display {
            DifferenceDisplay::WholeLine => Some(right),
            DifferenceDisplay::CodeContour => Some(line.text_right.clamp(left, right)),
            DifferenceDisplay::BlockOutline | DifferenceDisplay::MixedOutline => None,
        };
        let filled = self.lines.iter().filter_map(|line| Some((line, end_of(line)?)));
        filled.map(|(line, end)| (FrameRectangle { left, top: line.top, width: end - left, height: line.height }, line.has_words)).collect()
    }

    /// Returns the outline of each run of lines that differ, from the first number of `area` to the second, when lines have outlines. One whose run goes on out
    /// of view does so too (COMPARE-091).
    pub(crate) fn line_outlines(&self, display: DifferenceDisplay, (left, right): (f32, f32)) -> Vec<FrameRectangle> {
        match display {
            DifferenceDisplay::WholeLine | DifferenceDisplay::CodeContour => return Vec::new(),
            DifferenceDisplay::BlockOutline | DifferenceDisplay::MixedOutline => {}
        }
        let mut outlines: Vec<FrameRectangle> = Vec::new();
        for line in &self.lines {
            let bottom = line.top + line.height + if line.joins_below { line.height } else { 0.0 };
            if let Some(run) = outlines.last_mut().filter(|_| line.joins_above) {
                run.height = bottom - run.top;
            } else {
                let top = if line.joins_above { line.top - line.height } else { line.top };
                outlines.push(FrameRectangle { left, top, width: right - left, height: bottom - top });
            }
        }
        outlines
    }

    /// Paints the fills, boxes and room, below everything else of the text, whose area is `width` wide and scrolled `scrolled` pixels down.
    pub(crate) fn paint(
        &self,
        (geometry, metrics, colors): (&EditorGeometry, ComparisonMetrics, &ThemeColors),
        (width, scrolled): (f32, f32),
        at: &impl Fn(f32, f32) -> Point<Pixels>,
        window: &mut Window,
    ) {
        let colors = SideColors::of(colors, self.side);
        let Range { start: strip_left, end: strip_right } = metrics.sign_strip(geometry.text_left);
        let fill_at =
            |place: FrameRectangle, color: ThemeColor| fill(Bounds::new(at(place.left, place.top), size(px(place.width), px(place.height))), to_color(color));
        for (place, has_words) in self.line_fills(metrics.display, (strip_right, width)) {
            window.paint_quad(fill_at(place, if has_words { colors.line_with_words } else { colors.line }));
            let strip = FrameRectangle { left: strip_left, width: metrics.sign_strip_width, ..place };
            window.paint_quad(fill_at(strip, colors.line));
        }
        for run in self.line_outlines(metrics.display, (strip_left, width)) {
            let bounds = Bounds::new(at(run.left, run.top), size(px(run.width), px(run.height)));
            let border = to_color(colors.word_border);
            window.paint_quad(quad(bounds, px(0.0), gpui::transparent_black(), px(metrics.word_border.round().max(1.0)), border, gpui::BorderStyle::Solid));
        }
        for line in &self.lines {
            self.paint_sign((strip_left, line.row_top, metrics.sign_strip_width), geometry, colors.sign, at, window);
        }
        self.paint_words((geometry, metrics, colors), width, at, window);
        for filler in &self.fillers {
            let mut lines = PathBuilder::stroke(px(metrics.filler_line_width));
            for ((from_left, from_top), (to_left, to_top)) in slanted_lines(*filler, metrics.filler_line_distance, scrolled) {
                lines.move_to(at(from_left, from_top));
                lines.line_to(at(to_left, to_top));
            }
            if let Ok(path) = lines.build() {
                window.paint_path(path, to_color(colors.filler_line));
            }
        }
    }

    /// Paints the boxes of the changed words in a text that ends at `width`: first what fills them, then their borders, so that those of boxes in rows above
    /// each other lie on one another (COMPARE-032).
    fn paint_words(
        &self,
        (geometry, metrics, colors): (&EditorGeometry, ComparisonMetrics, SideColors),
        width: f32,
        at: &impl Fn(f32, f32) -> Point<Pixels>,
        window: &mut Window,
    ) {
        let scale = window.scale_factor();
        let on_screen = |word: &FrameRectangle| {
            let origin = at(word.left, word.top);
            let (left, top) = (f32::from(origin.x) * scale, f32::from(origin.y) * scale);
            FrameRectangle { left, top, width: word.width * scale, height: word.height * scale }
        };
        let quad_of = |place: FrameRectangle, color: Hsla| {
            fill(Bounds::new(point(px(place.left / scale), px(place.top / scale)), size(px(place.width / scale), px(place.height / scale))), color)
        };
        let boxes: Vec<FrameRectangle> = self.words.iter().map(on_screen).collect();
        let border = to_color(colors.word_border);
        let text_bounds = Bounds::from_corners(at(geometry.text_left - metrics.word_border / 2.0, 0.0), at(width, 1.0e6));
        window.with_content_mask(Some(gpui::ContentMask { bounds: text_bounds }), |masked| {
            if metrics.display != DifferenceDisplay::BlockOutline {
                for word in &boxes {
                    let (left, top) = (word.left.round(), word.top.round());
                    let (right, bottom) = ((word.left + word.width).round(), (word.top + word.height).round());
                    masked.paint_quad(quad_of(FrameRectangle { left, top, width: right - left, height: bottom - top }, to_color(colors.word)));
                }
            }
            for (piece, strength) in boxes.iter().flat_map(|word| border_pieces(*word, metrics.word_border * scale)) {
                masked.paint_quad(quad_of(piece, border.opacity(strength)));
            }
        });
    }

    /// Paints the sign of a line in the strip that is `strip_width` wide from `left` on, in the row at `top`: a minus for a removed line, a plus for an added
    /// one. It is drawn, not written, so that it is sharp and in the middle in every font.
    fn paint_sign(
        &self,
        (left, top, strip_width): (f32, f32, f32),
        geometry: &EditorGeometry,
        color: ThemeColor,
        at: &impl Fn(f32, f32) -> Point<Pixels>,
        window: &mut Window,
    ) {
        let thickness = geometry.scale.round().max(1.0);
        let length = strip_width - 2.0 * thickness;
        let (middle_left, middle_top) = (left + strip_width / 2.0, top + geometry.line_height / 2.0);
        let bar = |bar_width: f32, bar_height: f32| Bounds {
            origin: { point(at(middle_left - bar_width / 2.0, 0.0).x, at(0.0, middle_top - bar_height / 2.0).y) },
            size: size(px(bar_width), px(bar_height)),
        };
        window.paint_quad(fill(bar(length, thickness), to_color(color)));
        match self.side {
            ComparedSide::Left => {}
            ComparedSide::Right => window.paint_quad(fill(bar(thickness, length), to_color(color))),
        }
    }
}

/// The colors of one side of a comparison.
#[derive(Debug, Clone, Copy)]
struct SideColors {
    /// The fill of a line without marked words, and of the strip with the sign.
    line: ThemeColor,
    /// The fill of a line with marked words.
    line_with_words: ThemeColor,
    /// The fill of a marked word.
    word: ThemeColor,
    /// The border of a marked word.
    word_border: ThemeColor,
    /// The slanted lines.
    filler_line: ThemeColor,
    /// The signs.
    sign: ThemeColor,
}

impl SideColors {
    /// Returns those of `colors` that `side` has.
    const fn of(colors: &ThemeColors, side: ComparedSide) -> Self {
        let (filler_line, sign) = (colors.comparison_filler_line, colors.comparison_sign);
        match side {
            ComparedSide::Left => Self {
                line: colors.comparison_removed_line,
                line_with_words: colors.comparison_removed_line_with_words,
                word: colors.comparison_removed_word,
                word_border: colors.comparison_removed_word_border,
                filler_line,
                sign,
            },
            ComparedSide::Right => Self {
                line: colors.comparison_added_line,
                line_with_words: colors.comparison_added_line_with_words,
                word: colors.comparison_added_word,
                word_border: colors.comparison_added_word_border,
                filler_line,
                sign,
            },
        }
    }
}

/// Returns what to paint for a border of `thickness` whose middle is the edge of `area`, all in pixels of the screen: whole pixels, and how much of each of
/// them the border covers, from 0 to 1. So it is as thick as it should be also where it begins or ends within a pixel (COMPARE-032).
pub(crate) fn border_pieces(area: FrameRectangle, thickness: f32) -> Vec<(FrameRectangle, f32)> {
    let half = thickness / 2.0;
    let (right, bottom) = (area.left + area.width, area.top + area.height);
    let around = |edge: f32| covered_pixels(edge - half, edge + half);
    let whole_width = covered_pixels(area.left - half, right + half);
    let between = covered_pixels(area.top + half, bottom - half);
    let strips = [(around(area.top), whole_width.clone()), (around(bottom), whole_width), (between.clone(), around(area.left)), (between, around(right))];
    let mut pieces = Vec::new();
    for (rows, columns) in strips {
        for (top, height, row_strength) in &rows {
            let row_pieces = columns.iter().map(|(left, width, strength)| {
                let piece = FrameRectangle { left: *left, top: *top, width: *width, height: *height };
                (piece, strength * row_strength)
            });
            pieces.extend(row_pieces);
        }
    }
    pieces
}

/// Returns the pixels in a row that the stretch from `start` to `end` covers: where they begin, how many there are, and how much of each is covered.
fn covered_pixels(start: f32, end: f32) -> Vec<(f32, f32, f32)> {
    /// What is covered less than this cannot be seen.
    const LEAST: f32 = 0.01;
    let (first, last) = (start.floor(), end.ceil());
    let pixels = if last - first <= 1.0 {
        vec![(first, 1.0, end - start)]
    } else if first + 1.0 - start > 1.0 - LEAST && end - (last - 1.0) > 1.0 - LEAST {
        vec![(first, last - first, 1.0)]
    } else {
        vec![(first, 1.0, first + 1.0 - start), (first + 1.0, last - first - 2.0, 1.0), (last - 1.0, 1.0, end - (last - 1.0))]
    };
    pixels.into_iter().filter(|(_, count, strength)| *count > 0.0 && *strength > LEAST).collect()
}

/// Returns how high the hint above `line` is, an added line, when removed lines are right above it in the same editor, so that the hint stands within the
/// difference (COMPARE-053).
fn room_below_removed_lines(display: &DisplayMap, compared: &ComparedRows, line: LineIndex, geometry: &EditorGeometry) -> f32 {
    if compared.arrangement() != RowArrangement::Joined || compared.side() == ComparedSide::Left || !display.has_hint(display.row_of_line(line)) {
        return 0.0;
    }
    let comparison = compared.comparison();
    let above = comparison.joined_row_of(ComparedSide::Right, line).and_then(|row| comparison.joined_row(row.checked_sub(1)?));
    if above.is_some_and(|found| found.right.is_none()) { geometry.hint_height_in_rows() * geometry.line_height } else { 0.0 }
}

/// Returns of `frame`, that of the left text of `model`, only what belongs to its removed lines, for the editor of both texts, which has the rest itself
/// (COMPARE-053).
pub(crate) fn removed_lines_of(frame: EditorFrame, model: &EditorModel) -> EditorFrame {
    let display = model.outlining().display_map();
    let Some(compared) = display.compared_rows() else { return EditorFrame::default() };
    let is_removed = |row: &FrameRow| compared.comparison().is_changed(ComparedSide::Left, LineIndex::new(row.number.saturating_sub(1)));
    let rows: Vec<FrameRow> = frame.rows.into_iter().filter(is_removed).collect();
    let tops: Vec<f32> = rows.iter().map(|row| row.top).collect();
    // The rows and all that is in them were placed by the same sums, so that their tops are the same numbers.
    let is_in_rows = |top: f32| tops.iter().any(|known| known.to_bits() == top.to_bits());
    EditorFrame {
        selection: frame.selection.into_iter().filter(|part| is_in_rows(part.top)).collect(),
        carets: frame.carets.into_iter().filter(|(_, top)| is_in_rows(*top)).collect(),
        wide_carets: frame.wide_carets.into_iter().filter(|part| is_in_rows(part.top)).collect(),
        caret_line_top: frame.caret_line_top.filter(|top| is_in_rows(*top)),
        rows,
        ..EditorFrame::default()
    }
}

/// Returns lines that rise to the right at half a right angle through `area`, `distance` apart along its edges and cut off at them. They stay with the text,
/// which is scrolled `scrolled` pixels down.
pub(crate) fn slanted_lines(area: FrameRectangle, distance: f32, scrolled: f32) -> Vec<LineEnds> {
    let (right, bottom) = (area.left + area.width, area.top + area.height);
    // On each line the distances from the left and from the top of the text have one sum, a multiple of the distance.
    let mut sum = ((area.left + area.top + scrolled) / distance).floor() * distance - scrolled + distance;
    let mut lines = Vec::new();
    while sum < right + bottom {
        let (from_left, to_left) = ((sum - bottom).max(area.left), (sum - area.top).min(right));
        if from_left < to_left {
            lines.push(((from_left, sum - from_left), (to_left, sum - to_left)));
        }
        sum += distance;
    }
    lines
}

#[cfg(test)]
#[path = "../tests/unit/comparison_frame.rs"]
mod tests;
