//! The [`MarkedBlock`] type: a stretch of lines that a feature marks in a text of its tab, with room for lines that the text does not have and a check box
//! beside it (MERGEEDITOR-023 to MERGEEDITOR-030).

use std::{fmt, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, BorderStyle, Bounds, InteractiveElement as _, IntoElement as _, MouseButton, PathBuilder, Pixels, Point, SharedString, Styled as _,
    Window, div, fill, px, quad, size,
};
use rustide_editor::{DisplayMap, DisplayRow, EditorModel, ZoomLevel};
use rustide_text::{ByteOffset, LineIndex};
use rustide_theme::{LogicalPixels, Theme, ThemeColor, ThemeMetrics};
use rustide_user_interface::{outlined_check_box, to_color};

use crate::{
    comparison_frame::{LineEnds, slanted_lines, word_boxes},
    editor_frame::{EditorFrame, FrameRectangle, Viewport},
    editor_geometry::{EditorGeometry, to_float},
};

/// How the thin lines in the room of a [`MarkedBlock`] run (MERGEEDITOR-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HatchSlant {
    /// They fall to the right.
    Falling,
    /// They rise to the right.
    Rising,
    /// They do both.
    Crossed,
}

/// The check box beside a [`MarkedBlock`], in the middle of its height, and on a bracket over that height when it has more than one row (MERGEEDITOR-030).
#[derive(Clone)]
pub struct BlockBox {
    /// What tests find the box as. Its mark has `-check` behind it.
    pub name: SharedString,
    /// Whether it is ticked.
    pub is_checked: bool,
    /// The color of the bracket.
    pub bracket: ThemeColor,
    /// What a press on the box does. The box changes only when the feature says so in the next frame.
    pub on_press: Rc<dyn Fn(&mut App)>,
}

impl fmt::Debug for BlockBox {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("BlockBox").field("name", &self.name).field("is_checked", &self.is_checked).finish_non_exhaustive()
    }
}

/// A stretch of whole lines that a feature marks in a text of its tab ([`crate::TextInTab`]). Its rows are those of its lines and the room around them that
/// belongs to it, out of what the feature has put there with [`crate::EditorView::set_row_rooms`].
#[derive(Debug, Clone)]
pub struct MarkedBlock {
    /// Its lines, of which there can be none.
    pub lines: Range<LineIndex>,
    /// How many rows of the room above its first line, or above the line behind it when it has none, belong to what is above it.
    pub rows_before: usize,
    /// How many rows of room it has above its lines.
    pub rows_above: usize,
    /// How many rows of room it has below its lines.
    pub rows_below: usize,
    /// What fills its lines over the whole width.
    pub fill: Option<ThemeColor>,
    /// The color of its text in place of that of its language.
    pub text: Option<ThemeColor>,
    /// The words that are marked in those of its lines that are in view.
    pub words: Vec<(LineIndex, Vec<Range<ByteOffset>>)>,
    /// What fills these words.
    pub word_fill: ThemeColor,
    /// The thin lines in its room.
    pub hatch: Option<(ThemeColor, HatchSlant)>,
    /// The color of the dashed line around it.
    pub outline: Option<ThemeColor>,
    /// Its check box.
    pub check_box: Option<BlockBox>,
}

/// Returns the blocks of a text that are in the lines given to it, in order. It is asked in each frame and works out only these.
pub type BlockSource = Rc<dyn Fn(Range<LineIndex>, &App) -> Vec<MarkedBlock>>;

/// Where the check boxes of a text are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxStrip {
    /// Between the line numbers and the text.
    BesideNumbers,
    /// At the right edge, where the vertical scroll bar is otherwise.
    AtRightEdge,
    /// Nowhere.
    None,
}

/// What a feature adds to a text of its tab ([`crate::TextInTab`]) and takes away from it (MERGEEDITOR-011, MERGEEDITOR-014).
#[derive(Clone)]
pub struct TextInTabLook {
    /// The marked blocks.
    pub blocks: BlockSource,
    /// Where their check boxes are.
    pub box_strip: BoxStrip,
    /// Whether the text has a vertical scroll bar of its own. One at its right edge gives way to the check boxes there.
    pub has_scroll_bar: bool,
    /// Whether the zoom box is below the text.
    pub has_zoom_box: bool,
}

impl fmt::Debug for TextInTabLook {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let shown = (&self.box_strip, &self.has_scroll_bar, &self.has_zoom_box);
        formatter.debug_struct("TextInTabLook").field("shown", &shown).finish_non_exhaustive()
    }
}

impl TextInTabLook {
    /// Returns whether the vertical scroll bar is drawn.
    pub(crate) fn draws_scroll_bar(&self) -> bool {
        self.has_scroll_bar && self.box_strip != BoxStrip::AtRightEdge
    }

    /// Returns how wide the strip right of the text is at `zoom`: that of the scroll bar, that of the check boxes, or none.
    pub(crate) fn right_edge_width(&self, metrics: &ThemeMetrics, zoom: ZoomLevel) -> LogicalPixels {
        match self.box_strip {
            BoxStrip::AtRightEdge => LogicalPixels::new(metrics.merge_box_strip_width.get() * zoom.factor()),
            BoxStrip::BesideNumbers | BoxStrip::None if self.has_scroll_bar => metrics.editor_scroll_bar_width,
            BoxStrip::BesideNumbers | BoxStrip::None => LogicalPixels::new(0.0),
        }
    }
}

/// A [`MarkedBlock`] in a frame, in pixels from the editor's top left corner.
#[derive(Debug, Clone)]
pub(crate) struct FrameBlock {
    /// All of it, over the width of the text.
    pub(crate) area: FrameRectangle,
    /// Its lines.
    pub(crate) lines: FrameRectangle,
    /// Its room above and below them, where it has some.
    pub(crate) rooms: Vec<FrameRectangle>,
    /// The boxes of the marked words in view.
    pub(crate) words: Vec<FrameRectangle>,
    /// The block.
    pub(crate) block: MarkedBlock,
}

impl FrameBlock {
    /// Works out where `block` of `model` is in `frame`, which shows `viewport`. The text has no reference hints.
    fn new(model: &EditorModel, frame: &EditorFrame, (geometry, viewport): (&EditorGeometry, Viewport), block: MarkedBlock) -> Self {
        let line_count = block.lines.end.get().saturating_sub(block.lines.start.get());
        let top = to_float(first_row_of(model.outlining().display_map(), model.snapshot().line_count(), &block)) - viewport.scroll_top;
        let rows = |first: usize, count: usize| FrameRectangle {
            left: geometry.text_left,
            top: (top + to_float(first)) * geometry.line_height,
            width: (viewport.width - geometry.text_left).max(0.0),
            height: to_float(count) * geometry.line_height,
        };
        let below = block.rows_above.saturating_add(line_count);
        let rooms = [(0, block.rows_above), (below, block.rows_below)].into_iter().filter(|(_, count)| *count > 0).map(|(first, count)| rows(first, count));
        let number_of = |line: &LineIndex| line.get().saturating_add(1);
        let words = block.words.iter().filter_map(|(line, words)| Some((frame.rows.iter().find(|row| row.number == number_of(line))?, words)));
        let words = words.flat_map(|(row, words)| word_boxes(model, row, (geometry, viewport), words)).collect();
        Self { area: rows(0, below.saturating_add(block.rows_below)), lines: rows(block.rows_above, line_count), rooms: rooms.collect(), words, block }
    }

    /// Paints it below everything else of the text, whose area is `height` high and scrolled `scrolled` pixels down.
    pub(crate) fn paint(&self, metrics: HatchMetrics, (height, scrolled): (f32, f32), at: &impl Fn(f32, f32) -> Point<Pixels>, window: &mut Window) {
        let bounds_of = |place: &FrameRectangle| Bounds::new(at(place.left, place.top), size(px(place.width), px(place.height)));
        if let Some(color) = self.block.fill {
            window.paint_quad(fill(bounds_of(&self.lines), to_color(color)));
        }
        for word in &self.words {
            window.paint_quad(fill(bounds_of(word), to_color(self.block.word_fill)));
        }
        if let Some((color, slant)) = self.block.hatch {
            for room in self.rooms.iter().filter_map(|room| part_in_view(*room, height)) {
                let mut lines = PathBuilder::stroke(px(metrics.line_width));
                for ((from_left, from_top), (to_left, to_top)) in hatch_lines(room, slant, metrics.distance, scrolled) {
                    lines.move_to(at(from_left, from_top));
                    lines.line_to(at(to_left, to_top));
                }
                if let Ok(path) = lines.build() {
                    window.paint_path(path, to_color(color));
                }
            }
        }
        if let Some(color) = self.block.outline {
            window.paint_quad(quad(bounds_of(&self.area), px(0.0), gpui::transparent_black(), px(1.0), to_color(color), BorderStyle::Dashed));
        }
    }

    /// Returns its check box, if it has one, in the strip that begins `left` from the editor's left edge. The ends of the bracket point to the text, which is
    /// at the left of the strip or at its right.
    pub(crate) fn render_box(&self, left: f32, strip: BoxStrip, (geometry, theme): (&EditorGeometry, &Theme)) -> Vec<AnyElement> {
        let Some(BlockBox { name, is_checked, bracket, on_press }) = self.block.check_box.clone() else { return Vec::new() };
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let (width, side) = (metrics.merge_box_strip_width.get() * geometry.scale, metrics.merge_block_box.get() * geometry.scale);
        let mut elements = Vec::new();
        if self.area.height > geometry.line_height * 1.5 {
            let line =
                div().absolute().top(px(self.area.top)).h(px(self.area.height)).w(px(width / 2.0)).border_t_1().border_b_1().border_color(to_color(bracket));
            let selector = format!("{name}-bracket");
            let placed = match strip {
                BoxStrip::BesideNumbers | BoxStrip::None => line.left(px(left + width / 2.0)).border_l_1(),
                BoxStrip::AtRightEdge => line.left(px(left)).border_r_1(),
            };
            elements.push(placed.debug_selector(move || selector).into_any_element());
        }
        let box_length = LogicalPixels::new(side);
        let selector = name.to_string();
        let drawn = outlined_check_box(is_checked, name, (box_length, box_length), colors.merge_box_border, colors.merge_box_border)
            .debug_selector(move || selector)
            .absolute()
            .left(px(left + (width - side) / 2.0))
            .top(px(self.area.top + (self.area.height - side) / 2.0))
            .bg(to_color(colors.merge_box_fill))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_, _, app| {
                // The text below does not get the press, which would move its caret.
                app.stop_propagation();
                on_press(app);
            });
        elements.push(drawn.into_any_element());
        elements
    }
}

/// The thin lines in the room of a block, from the theme.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HatchMetrics {
    /// Their thickness.
    line_width: f32,
    /// How far they are from each other along an edge.
    distance: f32,
}

impl HatchMetrics {
    /// Returns those that `metrics` sets: those of a comparison (COMPARE-033).
    pub(crate) const fn of(metrics: &ThemeMetrics) -> Self {
        Self { line_width: metrics.comparison_filler_line_width.get(), distance: metrics.comparison_filler_line_distance.get() }
    }
}

/// Returns where those of the blocks of `source` are that are in `frame` of `model`, which shows `viewport`.
pub(crate) fn blocks_in_frame(
    source: &BlockSource,
    model: &EditorModel,
    frame: &EditorFrame,
    (geometry, viewport): (&EditorGeometry, Viewport),
    app: &App,
) -> Vec<FrameBlock> {
    let Some((first, last)) = frame.rows.first().zip(frame.rows.last()) else { return Vec::new() };
    // The line behind the last one, too, because the room above it can be in view.
    let shown = LineIndex::new(first.number.saturating_sub(1))..LineIndex::new(last.number.saturating_add(1));
    source(shown, app).into_iter().map(|block| FrameBlock::new(model, frame, (geometry, viewport), block)).collect()
}

/// Returns the columns of the lines in `frame` whose text has the color of one of `blocks`, each with the number of its line.
pub(crate) fn text_colors_of(blocks: &[FrameBlock], frame: &EditorFrame) -> Vec<(usize, Range<usize>, ThemeColor)> {
    let color_of = |line: LineIndex| blocks.iter().find(|found| found.block.lines.contains(&line)).and_then(|found| found.block.text);
    let numbers = frame.rows.iter().map(|row| row.number);
    numbers.filter_map(|number| Some((number, 0..usize::MAX, color_of(LineIndex::new(number.saturating_sub(1)))?))).collect()
}

/// Returns how many heights of a row `block` begins below the start of a text of `line_count` lines that is shown as `display` says.
fn first_row_of(display: &DisplayMap, line_count: usize, block: &MarkedBlock) -> usize {
    let is_past_end = block.lines.start.get() >= line_count;
    let first = if is_past_end { display.row_count() } else { display.row_of_line(block.lines.start).get() };
    let end_above = first.checked_sub(1).map_or(0, |above| first.saturating_add(display.gap_rows_above(DisplayRow::new(above))));
    end_above.saturating_add(block.rows_before)
}

/// Returns the part of `room` that is between the top of the view and `height` below it.
fn part_in_view(room: FrameRectangle, height: f32) -> Option<FrameRectangle> {
    let (top, bottom) = (room.top.max(0.0), (room.top + room.height).min(height));
    (top < bottom).then_some(FrameRectangle { top, height: bottom - top, ..room })
}

/// Returns the lines of `slant` through `area`, `distance` apart along its edges, which stay with the text that is scrolled `scrolled` pixels down.
fn hatch_lines(area: FrameRectangle, slant: HatchSlant, distance: f32, scrolled: f32) -> Vec<LineEnds> {
    let rising = || slanted_lines(area, distance, scrolled);
    let falling = || {
        // They rise to the left, as seen in a mirror.
        let mirrored = slanted_lines(FrameRectangle { left: -(area.left + area.width), ..area }, distance, scrolled);
        mirrored.into_iter().map(|((from_left, from_top), (to_left, to_top))| ((-from_left, from_top), (-to_left, to_top)))
    };
    match slant {
        HatchSlant::Rising => rising(),
        HatchSlant::Falling => falling().collect(),
        HatchSlant::Crossed => rising().into_iter().chain(falling()).collect(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/marked_blocks.rs"]
mod tests;
