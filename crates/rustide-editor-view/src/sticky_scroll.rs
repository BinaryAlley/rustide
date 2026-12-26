//! Sticky scroll: the first lines of the blocks around the text in view stay at the top of the editor (specs/editor/sticky-scroll.md). Which ones is worked out
//! in `sticky_lines`; here is what they mean for the caret and the view, and what automation reads of them.

use std::{ops::Range, rc::Rc};

use gpui::App;
use rustide_commands::{Command, CommandError, CommandId, MenuCommandRow, MenuItem};
use rustide_editor::{DisplayRow, EditorModel, to_count, to_float};
use rustide_text::TextSnapshot;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    EditorView,
    editor_commands::{CaretAction, CaretTarget, EditorAction},
    followed_settings::EditorSwitch,
    scrolled_rows::{ScrolledView, TopRow},
    sticky_lines::{StickyBlocks, StickyLimit, StickyLine},
    sticky_settings::STICKY_SCROLL,
};

/// The command that turns sticky lines on or off.
const TOGGLE_STICKY_SCROLL: CommandId = CommandId::new("editor.toggle-sticky-scroll");

/// By how much of a row two places can differ that are the same: far down a long text, sums of places are not exact.
const SAME_PLACE: f32 = 0.02;

/// Where a view was in its last frame and whether its caret's line was seen there; nothing before the first one, and while there are no sticky lines.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DrawnCaret(Option<(TopRow, bool)>);

impl EditorView {
    /// Returns how many lines stay in a view of `whole_rows` whole rows (STICKY-004), and which. In a comparison there are none (COMPARE-038).
    fn sticky_limit(&self, whole_rows: usize) -> StickyLimit {
        let settings = self.followed_settings;
        let count = if settings.is_on(EditorSwitch::StickyScroll) && self.compared_side().is_none() {
            settings.sticky_lines.maximum.get().min(whole_rows / 2)
        } else {
            0
        };
        StickyLimit { count, preferred: settings.sticky_lines.preferred }
    }

    /// Returns the sticky lines of `view`, which shows `model`, from top to bottom.
    pub(crate) fn sticky_lines_of(&self, view: &ScrolledView<'_>, model: &EditorModel) -> Vec<StickyLine> {
        let limit = self.sticky_limit(view.whole_rows);
        StickyBlocks::around(model, view.hint_height, view.scroll_top..view.scroll_top, limit).lines_at(view.scroll_top)
    }

    /// Returns the sticky lines of the view that the editor's own fields are about.
    pub(crate) fn sticky_lines(&self) -> Vec<StickyLine> {
        self.model().map_or_else(Vec::new, |model| self.sticky_lines_of(&self.own_view(model), model))
    }

    /// Returns how much of the top of the view the sticky lines cover, in heights of a row.
    pub(crate) fn covered_height(&self) -> f32 {
        covered_by(&self.sticky_lines())
    }

    /// Returns the first row that the sticky lines do not cover, or only in part. Without any, that is the row at the top.
    pub(crate) fn first_uncovered_row(&self) -> DisplayRow {
        self.model().map_or_else(|| self.row_at_top(), |model| self.own_view(model).first_row_below(&self.sticky_lines()))
    }

    /// Returns the first row whose text is whole in view below the sticky lines.
    pub(crate) fn first_whole_uncovered_row(&self) -> DisplayRow {
        let covered = self.covered_height();
        if covered <= 0.0 {
            return self.first_whole_row();
        }
        let row = self.first_uncovered_row();
        if self.offset_of_row(row) + SAME_PLACE >= self.scroll_top + covered { row } else { DisplayRow::new(row.get().saturating_add(1)) }
    }

    /// Returns by how many rows `action` moves the caret when it is one that goes by what is in view, of a page of `page` rows (STICKY-022): by as many rows
    /// less as are covered where the view is then, so that the row from which the caret comes is still in view. Other actions get `page`.
    pub(crate) fn rows_beside_sticky_lines(&self, action: EditorAction, page: usize) -> usize {
        let EditorAction::Caret(CaretAction::Move(target) | CaretAction::Select(target) | CaretAction::Column(target)) = action else { return page };
        if !self.followed_settings.is_on(EditorSwitch::StickyScroll) {
            return page;
        }
        let covered = if target == CaretTarget::ViewBottom {
            self.first_whole_uncovered_row().get().saturating_sub(self.first_whole_row().get())
        } else if target == CaretTarget::PageDown || target == CaretTarget::PageUp {
            self.rows_covered_after_page(target == CaretTarget::PageDown, page)
        } else {
            0
        };
        page.saturating_sub(covered).max(1)
    }

    /// Returns how many rows are covered after the caret has gone a page of `page` rows down or up, by as many rows less.
    fn rows_covered_after_page(&self, is_down: bool, page: usize) -> usize {
        let caret = self.caret_row_place();
        let above = caret - to_float(page);
        let limit = self.sticky_limit(self.whole_rows()).count;
        let tops = if is_down { caret - to_float(limit)..caret.max(self.scroll_top) } else { above..above.max(0.0) };
        let Some(blocks) = self.sticky_blocks(tops) else { return 0 };
        if is_down {
            // The caret goes to the last row of the view, whose top is then so many rows above the row it comes from as it goes less than a page.
            let height_after = |covered: usize| blocks.height_at((caret - to_float(covered)).max(self.scroll_top));
            (0..limit).find(|covered| height_after(*covered) <= to_float(*covered)).unwrap_or(limit)
        } else {
            to_count(blocks.height_at(above.min(self.scroll_top)).ceil())
        }
    }

    /// Returns how far down to scroll so that the row whose text begins at `row` is not behind sticky lines, as near to `top` as that is possible
    /// (STICKY-020). Both are in heights of a row.
    pub(crate) fn top_showing_row(&self, row: f32, top: f32) -> f32 {
        let limit = to_float(self.sticky_limit(self.whole_rows()).count);
        let Some(blocks) = self.sticky_blocks(top.min(row) - limit - 1.0..top) else { return top };
        let has_hint = self.model().is_some_and(|model| {
            let display = model.outlining().display_map();
            display.has_hint(display.place_at(row, self.hint_height).row)
        });
        blocks.top_showing(row, if has_hint { self.hint_height } else { 0.0 }, top)
    }

    /// Scrolls so that the line of the caret is seen when sticky lines came over it since the last frame although nobody scrolled (STICKY-021), and keeps what
    /// the next frame shows of it.
    pub(crate) fn uncover_caret(&mut self) {
        if !self.followed_settings.is_on(EditorSwitch::StickyScroll) {
            self.drawn_caret = DrawnCaret::default();
            return;
        }
        let row = self.caret_row_place();
        let is_in_rows = row + SAME_PLACE >= self.scroll_top && row < self.scroll_top + to_float(self.whole_rows());
        let was_seen = self.drawn_caret.0.map_or(is_in_rows, |(top_row, was_seen)| was_seen && top_row == self.top_row);
        let is_covered = |view: &Self| row + SAME_PLACE < view.scroll_top + view.covered_height();
        if was_seen && is_in_rows && is_covered(self) {
            // What waits to be shown still waits.
            let waiting_place = self.waiting_place.take();
            self.scroll_to(self.top_showing_row(row, self.scroll_top), self.scroll_left);
            self.waiting_place = waiting_place;
        }
        self.drawn_caret = DrawnCaret(Some((self.top_row, is_in_rows && !is_covered(self))));
    }

    /// Returns the sticky lines as automation reads them (STICKY-040).
    pub(crate) fn sticky_lines_state(&self) -> Value {
        self.model().map_or(Value::Null, |model| lines_state(&self.sticky_lines(), &model.snapshot()))
    }

    /// Returns the blocks around the rows of the text that are at the top of the view while that is anywhere in `tops`, or `None` when no line stays.
    fn sticky_blocks(&self, tops: Range<f32>) -> Option<StickyBlocks> {
        let model = self.model()?;
        let limit = self.sticky_limit(self.whole_rows());
        (limit.count > 0).then(|| StickyBlocks::around(model, self.hint_height, tops, limit))
    }

    /// Returns how far down the text the line of the caret begins, in heights of a row.
    fn caret_row_place(&self) -> f32 {
        self.model().map_or(0.0, |model| self.offset_of_row(model.outlining().display_map().row_of_line(model.caret_line())))
    }
}

impl ScrolledView<'_> {
    /// Returns the first row of the view that `lines`, its sticky lines, do not cover, or only in part.
    pub(crate) fn first_row_below(&self, lines: &[StickyLine]) -> DisplayRow {
        if lines.is_empty() {
            return self.row_at_top();
        }
        self.display.place_at(self.scroll_top + covered_by(lines) + SAME_PLACE, self.hint_height).row
    }
}

/// Returns how much of the top of a view `lines`, its sticky lines, cover, in heights of a row.
pub(crate) fn covered_by(lines: &[StickyLine]) -> f32 {
    lines.last().map_or(0.0, |line| line.top + 1.0)
}

/// Returns `lines` of `snapshot` as automation reads them (STICKY-040).
pub(crate) fn lines_state(lines: &[StickyLine], snapshot: &TextSnapshot) -> Value {
    lines.iter().map(|sticky| json!({ "line": sticky.line.get().saturating_add(1), "text": snapshot.line_text(sticky.line).unwrap_or_default() })).collect()
}

/// Returns the rows of the menu that a click with the right button on a sticky line opens (STICKY-016).
pub(crate) fn sticky_lines_menu(app: &App) -> Vec<MenuItem> {
    vec![MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_STICKY_SCROLL).with_check_mark(SettingsRegistry::get(app, &STICKY_SCROLL)))]
}

/// Registers the command that turns sticky scroll on or off.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_sticky_scroll(app: &mut App) -> Result<(), CommandError> {
    CommandDispatcher::register(
        app,
        Command::new(TOGGLE_STICKY_SCROLL, "Sticky Scroll"),
        Some(Rc::new(|_, run_app| {
            let is_on = SettingsRegistry::get(run_app, &STICKY_SCROLL);
            SettingsRegistry::set(run_app, &STICKY_SCROLL, !is_on);
            Ok(())
        })),
    )
}
