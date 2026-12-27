//! The overview margin of a comparison (COMPARE-092): the [`ComparisonOverview`] type, and how the margin is drawn and pressed.

use std::{cell::Cell, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _,
    PathBuilder, Pixels, Point, Styled as _, Task, Window, canvas, div, fill, point, px, size,
};
use rustide_editor::{to_count, to_float};
use rustide_text::{ComparedSide, LineIndex, TextComparison};
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{ActiveTheme, Setting, pointer_capture, to_color, to_pixels};

use crate::{
    ComparisonDocument, EditorView, comparison_document::ComparisonPlace, comparison_marks::gathered_marks, comparison_modes::ComparisonMode,
    comparison_moving::line_beside,
};

/// Whether the margin is shown (OPTEDITOR-002).
pub(crate) const SHOW_OVERVIEW_MARGIN: Setting<bool> = Setting {
    name: "comparison.show-overview-margin",
    default: true,
    description: "Whether a comparison has a margin at its right edge that shows where in both whole texts the differences and the lines in view are.",
};

/// The part of the view that is above a line that was clicked in the margin.
const SHARE_ABOVE_CLICKED_LINE: f32 = 0.25;

/// Both sides, the left one first.
const SIDES: [ComparedSide; 2] = [ComparedSide::Left, ComparedSide::Right];

/// The marks of both columns, those of the left text first, each from its top to its bottom, counted from the top of the column.
type ColumnMarks = [Vec<Range<f32>>; 2];

/// What a comparison knows about its overview margin.
#[derive(Debug, Default)]
pub(crate) struct ComparisonOverview {
    /// Where the margin was drawn last, while it is shown.
    place: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The marks that were worked out last.
    marks: Rc<ColumnMarks>,
    /// The height of the columns that the marks are for, or are being worked out for.
    marked_height: Option<f32>,
    /// What works out the marks.
    marking: Option<Task<()>>,
    /// The text in whose column the margin was pressed, while the button is held.
    dragged: Option<ComparedSide>,
}

impl ComparisonOverview {
    /// Returns how wide the margin was drawn, which is nothing while it is not shown.
    pub(crate) fn width(&self) -> f32 {
        self.place.get().map_or(0.0, |place| f32::from(place.size.width))
    }
}

/// Where the two columns of the margin are, the left one first. Both are equally high.
#[derive(Debug, Clone, Copy)]
struct OverviewColumns([Bounds<Pixels>; 2]);

impl OverviewColumns {
    /// Returns the columns in a margin at `margin` beside texts that end at `text_bottom`, as `metrics` say.
    fn new(margin: Bounds<Pixels>, text_bottom: Pixels, metrics: &ThemeMetrics) -> Self {
        let (width, gap) = (to_pixels(metrics.comparison_overview_column_width), to_pixels(metrics.comparison_overview_column_gap));
        let inset = to_pixels(metrics.comparison_overview_column_inset);
        let top = margin.top() + inset;
        let height = (text_bottom.min(margin.bottom()) - inset - top).max(px(0.0));
        let column = |left: Pixels| Bounds::new(point(left, top), size(width, height));
        Self([column(margin.left() + gap), column(margin.left() + gap + width + gap)])
    }

    /// Returns how high the columns are.
    fn height(self) -> f32 {
        let Self([left, _]) = self;
        f32::from(left.size.height)
    }

    /// Returns how far below the top of the columns `y` is.
    fn distance_down(self, y: Pixels) -> f32 {
        let Self([left, _]) = self;
        f32::from(y - left.top())
    }

    /// Returns the text in whose half of the margin `x` is.
    fn side_at(self, x: Pixels) -> ComparedSide {
        let Self([left, right]) = self;
        if x < left.right() + (right.left() - left.right()) / 2.0 { ComparedSide::Left } else { ComparedSide::Right }
    }
}

impl ComparisonDocument {
    /// Returns whether the overview margin is shown: in a tab, as long as both sides have a text to show.
    pub(crate) fn shows_overview(&self, app: &App) -> bool {
        self.options.shows_overview_margin
            && self.place == ComparisonPlace::Tab
            && SIDES.into_iter().all(|side| self.failure_of(side, app).is_none() && self.without_text(side, app).is_none())
    }

    /// Returns the lines of the text on `side` that the frame in the margin stands for: those in view, or beside what is in view when the text is not shown.
    /// `None` while the text is not open.
    pub fn overview_lines_in_view(&self, side: ComparedSide, app: &App) -> Option<Range<LineIndex>> {
        let shown = match self.mode {
            ComparisonMode::SideBySide => side,
            ComparisonMode::LeftOnly => ComparedSide::Left,
            // Inline, both texts are in the editor of the right one.
            ComparisonMode::Inline | ComparisonMode::RightOnly => ComparedSide::Right,
        };
        let view = self.editor(shown).read(app);
        let display = view.model()?.outlining().display_map();
        let last_line = self.editor(side).read(app).model()?.snapshot().last_line();
        let comparison = self.comparison(app);
        let is_alone = self.mode.only_side().is_some();
        let line_at = |offset: f32| {
            // A text that is alone has rows of its own, in which there are no lines of the other one.
            let row = if is_alone { None } else { display.compared_lines_at(offset, view.hint_height) };
            let in_row = row.and_then(|lines| match side {
                ComparedSide::Left => lines.left,
                ComparedSide::Right => lines.right,
            });
            let line = in_row.unwrap_or_else(|| {
                let above = display.line_of_row(display.place_at(offset, view.hint_height).row);
                if shown == side { above } else { comparison.as_ref().map_or(above, |known| line_beside(known, shown, above)) }
            });
            line.min(last_line)
        };
        let bottom = (view.scroll_top + rows_in_view(view)).next_down();
        let (first, last) = (line_at(view.scroll_top), line_at(bottom.max(view.scroll_top)));
        Some(first..LineIndex::new(last.max(first).get().saturating_add(1)))
    }

    /// Works out the marks of the margin in the background, for the differences as they are now and the columns as they were drawn last. Until that is done,
    /// the marks from before stay. Nothing happens while the margin is not drawn, because it asks for them when it is.
    pub(crate) fn mark_overview(&mut self, context: &mut Context<'_, Self>) {
        let theme = ActiveTheme::of(context);
        let Some(columns) = self.overview_columns(&theme.metrics, context) else { return };
        let (height, least) = (columns.height(), theme.metrics.comparison_overview_mark_height.get());
        self.overview.marked_height = Some(height);
        let Some(comparison) = self.comparison(context) else {
            self.overview.marks = Rc::default();
            self.overview.marking = None;
            return;
        };
        let found = context.background_spawn(async move { SIDES.map(|side| overview_marks(&comparison, side, height, least)) });
        self.overview.marking = Some(context.spawn(async move |view, task_context| {
            let marks = found.await;
            let shown = view.update(task_context, |this, update_context| {
                this.overview.marks = Rc::new(marks);
                update_context.notify();
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "a comparison closed before the marks of its overview were found");
            }
        }));
    }

    /// Returns the margin, or `None` while it is not shown.
    pub(crate) fn render_overview(&mut self, theme: &Theme, context: &Context<'_, Self>) -> Option<AnyElement> {
        if !self.shows_overview(context) {
            // When it is shown again, its marks are worked out for the differences that there are then.
            self.overview = ComparisonOverview::default();
            return None;
        }
        let place = Rc::clone(&self.overview.place);
        let (measured, painted) = (context.entity(), context.entity());
        let drawing = canvas(
            move |bounds, _, app| {
                place.set(Some(bounds));
                follow_height(&measured, app);
            },
            move |_, (), window, app| paint_overview(painted.read(app), window, app),
        );
        let margin = div()
            .debug_selector(|| "comparison-overview".to_owned())
            .flex_none()
            .w(to_pixels(theme.metrics.comparison_overview_width))
            .h_full()
            .bg(to_color(theme.colors.comparison_overview_background))
            .on_mouse_down(MouseButton::Left, context.listener(Self::press_overview))
            .child(drawing.size_full());
        Some(margin.into_any_element())
    }

    /// Returns the element that follows the pointer anywhere while the margin is dragged.
    pub(crate) fn render_overview_drag(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        let side = self.overview.dragged?;
        let (moved, released) = (context.entity(), context.entity());
        let end = |view: &Entity<Self>, app: &mut App| {
            view.update(app, |this, end_context| {
                this.overview.dragged = None;
                end_context.notify();
            });
        };
        Some(pointer_capture(
            move |event, _, app| {
                if event.pressed_button == Some(MouseButton::Left) {
                    moved.update(app, |this, move_context| this.scroll_in_overview(side, event.position.y, move_context));
                } else {
                    // The button was released where the window did not hear of it.
                    end(&moved, app);
                }
            },
            move |_, _, app| end(&released, app),
        ))
    }

    /// Takes a press on the margin, which goes to what is there and begins to drag.
    fn press_overview(&mut self, event: &MouseDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let theme = ActiveTheme::of(context);
        let Some(columns) = self.overview_columns(&theme.metrics, context) else { return };
        let side = columns.side_at(event.position.x);
        self.overview.dragged = Some(side);
        self.scroll_in_overview(side, event.position.y, context);
        context.notify();
    }

    /// Scrolls so that the line for which `y` stands in the column of the text on `side` is a quarter down the view. The caret stays, and the other text comes
    /// along as whenever this one is scrolled.
    fn scroll_in_overview(&self, side: ComparedSide, y: Pixels, context: &mut Context<'_, Self>) {
        let theme = ActiveTheme::of(context);
        let Some(columns) = self.overview_columns(&theme.metrics, context) else { return };
        let Some(line_count) = self.line_count(side, context) else { return };
        let line = line_at(columns.distance_down(y), line_count, columns.height());
        let shown = self.mode.only_side().unwrap_or(side);
        let line = if shown == side { line } else { self.comparison(context).map_or(line, |known| line_beside(&known, side, line)) };
        self.editor(shown).clone().update(context, |view, editor_context| {
            view.keep_line_at(line, rows_in_view(view) * SHARE_ABOVE_CLICKED_LINE);
            editor_context.notify();
        });
    }

    /// Returns how many lines the text on `side` has, once it is open.
    fn line_count(&self, side: ComparedSide, app: &App) -> Option<usize> {
        Some(self.editor(side).read(app).model()?.snapshot().line_count())
    }

    /// Returns where the columns are, once the margin and the text beside it were drawn. They end above the bars below the text.
    fn overview_columns(&self, metrics: &ThemeMetrics, app: &App) -> Option<OverviewColumns> {
        let margin = self.overview.place.get()?;
        let beside = self.mode.only_side().unwrap_or(ComparedSide::Right);
        let text = self.editor(beside).read(app).text_bounds.get()?;
        Some(OverviewColumns::new(margin, text.bottom(), metrics))
    }
}

/// Lets `comparison` work out the marks of its margin when the columns are not as high any more as they were for the ones that it has.
fn follow_height(comparison: &Entity<ComparisonDocument>, app: &mut App) {
    let theme = ActiveTheme::of(app);
    let view = comparison.read(app);
    let height = view.overview_columns(&theme.metrics, app).map(OverviewColumns::height);
    if height.map(f32::to_bits) != view.overview.marked_height.map(f32::to_bits) {
        comparison.update(app, ComparisonDocument::mark_overview);
    }
}

/// Paints the columns of `comparison` with their marks, and the frame around what is in view.
fn paint_overview(comparison: &ComparisonDocument, window: &mut Window, app: &App) {
    let theme = ActiveTheme::of(app);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let Some(columns) = comparison.overview_columns(metrics, app) else { return };
    let OverviewColumns(places) = columns;
    let mark_colors = [colors.comparison_overview_removed_mark, colors.comparison_overview_added_mark];
    for ((place, marks), color) in places.iter().zip(comparison.overview.marks.iter()).zip(mark_colors) {
        window.paint_quad(fill(*place, to_color(colors.comparison_overview_column)));
        for mark in marks {
            let shape = Bounds::new(point(place.left(), place.top() + px(mark.start)), size(place.size.width, px(mark.end - mark.start)));
            // While the window is made lower, the marks are for higher columns for a moment.
            window.paint_quad(fill(shape.intersect(place), to_color(color)));
        }
    }
    let framed = |side: ComparedSide| {
        let lines = comparison.overview_lines_in_view(side, app)?;
        Some(frame_part(&lines, comparison.line_count(side, app)?, columns.height(), metrics.comparison_overview_frame_height.get()))
    };
    if let Some(parts) = framed(ComparedSide::Left).zip(framed(ComparedSide::Right)) {
        paint_frame(columns, &parts, &theme, window);
    }
}

/// Paints the frame around `parts`, those of the left and of the right one of `columns`, with a step between them when they are not at the same height.
fn paint_frame(columns: OverviewColumns, parts: &(Range<f32>, Range<f32>), theme: &Theme, window: &mut Window) {
    let metrics = &theme.metrics;
    let thickness = metrics.comparison_overview_frame_thickness.get();
    let outline = frame_outline(columns, parts, metrics);
    let radius = px(metrics.comparison_overview_frame_radius.get());
    let mut builder = PathBuilder::stroke(px(thickness));
    let mut has_begun = false;
    for (corner, is_round) in outline {
        // A round corner is entered and left a radius away from it.
        let Some((enter, leave)) = is_round.map(|towards| towards.ends(corner, radius)) else {
            builder.line_to(corner);
            continue;
        };
        if has_begun {
            builder.line_to(enter);
        } else {
            builder.move_to(enter);
        }
        has_begun = true;
        builder.curve_to(leave, corner);
    }
    builder.close();
    match builder.build() {
        Ok(path) => window.paint_path(path, to_color(theme.colors.comparison_overview_frame)),
        Err(error) => tracing::debug!(%error, "the frame in the overview of a comparison could not be drawn"),
    }
}

/// Which corner of the frame a point is, when it goes around clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameCorner {
    /// The upper left one.
    TopLeft,
    /// The upper right one.
    TopRight,
    /// The lower right one.
    BottomRight,
    /// The lower left one.
    BottomLeft,
}

impl FrameCorner {
    /// Returns where the line around the frame enters and leaves the bend of this corner, which is at `corner`, with the radius `radius`.
    fn ends(self, corner: Point<Pixels>, radius: Pixels) -> (Point<Pixels>, Point<Pixels>) {
        let at = |x: Pixels, y: Pixels| point(corner.x + x, corner.y + y);
        let none = px(0.0);
        match self {
            Self::TopLeft => (at(none, radius), at(radius, none)),
            Self::TopRight => (at(-radius, none), at(none, radius)),
            Self::BottomRight => (at(none, -radius), at(-radius, none)),
            Self::BottomLeft => (at(radius, none), at(none, -radius)),
        }
    }
}

/// Returns the corners of the middle of the line around `parts` of `columns`, clockwise from the upper left one, each with which corner of the frame it is, or
/// `None` for the ends of the steps between the columns.
fn frame_outline(
    columns: OverviewColumns,
    (left_part, right_part): &(Range<f32>, Range<f32>),
    metrics: &ThemeMetrics,
) -> [(Point<Pixels>, Option<FrameCorner>); 8] {
    let OverviewColumns([left, right]) = columns;
    let half = metrics.comparison_overview_frame_thickness.get() / 2.0;
    let (beside, above) = (px(metrics.comparison_overview_frame_room.get() - half), px(metrics.comparison_overview_frame_room_above.get() - half));
    let (outer_left, outer_right) = (left.left() - beside, right.right() + beside);
    let (top, bottom) = (|part: &Range<f32>| left.top() + px(part.start) - above, |part: &Range<f32>| left.top() + px(part.end) + above);
    [
        (point(outer_left, top(left_part)), Some(FrameCorner::TopLeft)),
        (point(left.right(), top(left_part)), None),
        (point(right.left(), top(right_part)), None),
        (point(outer_right, top(right_part)), Some(FrameCorner::TopRight)),
        (point(outer_right, bottom(right_part)), Some(FrameCorner::BottomRight)),
        (point(right.left(), bottom(right_part)), None),
        (point(left.right(), bottom(left_part)), None),
        (point(outer_left, bottom(left_part)), Some(FrameCorner::BottomLeft)),
    ]
}

/// Returns how many rows high `view` is, with parts of one, or as many as it has by default before it is drawn.
fn rows_in_view(view: &EditorView) -> f32 {
    let drawn = view.geometry.zip(view.text_bounds.get());
    drawn.map_or_else(|| to_float(view.whole_rows()), |(geometry, bounds)| f32::from(bounds.size.height) / geometry.line_height)
}

/// Returns the line that is `distance` below the top of a column `height` high for a text of `line_count` lines: the first one above the column, and the last
/// one below it.
fn line_at(distance: f32, line_count: usize, height: f32) -> LineIndex {
    let line = to_count((distance / height.max(1.0) * to_float(line_count)).floor());
    LineIndex::new(line.min(line_count.saturating_sub(1)))
}

/// Returns the part of a column `height` high for a text of `line_count` lines that `lines` take, which is at least `least` high as long as the column is.
fn frame_part(lines: &Range<LineIndex>, line_count: usize, height: f32, least: f32) -> Range<f32> {
    let place_of = |line: LineIndex| to_float(line.get().min(line_count)) / to_float(line_count.max(1)) * height;
    let (top, bottom) = (place_of(lines.start), place_of(lines.end));
    if bottom - top >= least {
        return top..bottom;
    }
    let raised = (f32::midpoint(top, bottom) - least / 2.0).min(height - least).max(0.0);
    raised..(raised + least).min(height)
}

/// Returns the marks of the differences of `comparison` in a column `height` high that stands for the whole text on `side`, each at least `least` high. Those
/// that would overlap are one. The work grows with the height and not with the number of differences (COMPARE-111).
fn overview_marks(comparison: &TextComparison, side: ComparedSide, height: f32, least: f32) -> Vec<Range<f32>> {
    let line_count = to_float(comparison.text(side).line_count().max(1));
    let place_of = |line: LineIndex| (to_float(line.get()) / line_count * height).round();
    let top = |lines: &Range<LineIndex>| place_of(lines.start).min(height - least).max(0.0);
    let bottom = |lines: &Range<LineIndex>| place_of(lines.end).max(top(lines) + least).min(height);
    gathered_marks(comparison, side, top, bottom)
}

#[cfg(test)]
#[path = "../tests/unit/comparison_overview.rs"]
mod tests;
