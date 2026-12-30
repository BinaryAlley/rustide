//! What can be done with a difference of a comparison: the [`DifferenceAction`] type, the buttons over the text (COMPARE-080 to COMPARE-084) and the rows at
//! the start of the context menu (COMPARE-085).

use std::ops::Range;

use gpui::{AnyElement, App, Bounds, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, div};
use rustide_commands::{CommandArguments, CommandId, MenuCommandRow, MenuItem};
use rustide_editor::{EditorModel, ZoomLevel};
use rustide_text::{ChosenLines, ComparedSide, LineIndex, TextComparison, TextDifference, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{ToolbarButton, to_color, to_pixels};

use crate::{
    ComparisonDocument,
    comparison_document::{ComparisonPlace, active_comparison},
    comparison_modes::ComparisonMode,
    comparison_state::lines_on,
    editor_geometry::to_float,
};

/// Something that a feature does with a difference of a comparison, or with lines of it, such as staging it.
///
/// # The contract
///
/// The feature registers the command, whose input is [`DIFFERENCE_ARGUMENTS`](crate::DIFFERENCE_ARGUMENTS), and finds out with
/// [`ComparisonDocument::chosen_difference`] what it acts on. It hands the action to the comparisons that it is for with
/// [`ComparisonDocument::offer_actions`]. In return the comparison shows a button for it at the difference with the pointer and a row in the context menu of
/// its texts. Both run the command with the difference, the lines and the versions of the texts that they were drawn for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DifferenceAction {
    /// The command.
    pub command: CommandId,
    /// What it does, in a word that stands before "Change" or the lines, such as "Stage".
    pub verb: &'static str,
    /// The icon.
    pub icon: &'static str,
    /// What the button says when it is pointed at.
    pub tooltip: &'static str,
}

/// The difference with the pointer: its number and the versions of the texts that it has it for.
type PointedDifference = (usize, [TextVersion; 2]);

/// The actions of a comparison, and at which difference their buttons are.
#[derive(Debug, Default)]
pub(crate) struct DifferenceActions {
    /// The actions, in the order in which they are shown.
    offered: Vec<DifferenceAction>,
    /// The difference with the pointer, if it is in one.
    pointed: Option<PointedDifference>,
}

impl ComparisonDocument {
    /// Shows `actions` at the differences from now on. Without any, nothing is said about staging (COMPARE-020).
    pub fn offer_actions(&mut self, actions: Vec<DifferenceAction>, context: &mut Context<'_, Self>) {
        self.actions.offered = actions;
        context.notify();
    }

    /// Returns what can be done with the differences.
    pub(crate) fn offered_actions(&self) -> &[DifferenceAction] {
        &self.actions.offered
    }

    /// Returns each action for the difference number `index` of `comparison`, or for the lines selected in it: what it is called (COMPARE-083), and the
    /// input for its command.
    fn actions_for(&self, comparison: &TextComparison, index: usize, app: &App) -> Vec<(DifferenceAction, String, CommandArguments)> {
        let lines = self.selected_lines(comparison, index, app);
        let Some(part) = comparison.part_of_difference(index, &lines) else { return Vec::new() };
        let named = match &lines {
            ChosenLines::All => "Change".to_owned(),
            ChosenLines::Added(_) | ChosenLines::Removed(_) => name_of_lines(&part),
        };
        self.actions_called(&named, comparison, (index, lines), app)
    }

    /// Returns what the upper line offers between the lines of a document: each action for the difference with the caret, or the next one, or the last one, or
    /// for the lines selected in it, called by the numbers of the lines (COMPARE-087). In a tab there is none of this.
    pub(crate) fn line_actions(&self, app: &App) -> Vec<(DifferenceAction, String, CommandArguments)> {
        if self.place == ComparisonPlace::Tab || self.is_comparing() {
            return Vec::new();
        }
        let Some((comparison, index)) = self.comparison(app).and_then(|known| self.difference_near_caret(&known, app).map(|index| (known, index))) else {
            return Vec::new();
        };
        let lines = self.selected_lines(&comparison, index, app);
        let Some(part) = comparison.part_of_difference(index, &lines) else { return Vec::new() };
        self.actions_called(&name_of_lines(&part), &comparison, (index, lines), app)
    }

    /// Returns the number of the difference with the caret, or of the next one, or of the last one.
    fn difference_near_caret(&self, comparison: &TextComparison, app: &App) -> Option<usize> {
        let last = comparison.difference_count().checked_sub(1)?;
        let side = self.keyboard_side();
        let caret = self.editor(side).read(app).model().and_then(|model| comparison.row_of(side, model.caret_line()));
        Some(caret.map_or(0, |row| comparison.first_difference_after(row)).min(last))
    }

    /// Returns the buttons of [`Self::line_actions`] for the upper line, if there are any.
    pub(crate) fn render_line_actions(&self, app: &App) -> Option<Div> {
        let actions = self.line_actions(app);
        let buttons = actions.into_iter().map(|(action, label, arguments)| {
            ToolbarButton::new(action.command, action.icon, action.tooltip).with_text(label).with_arguments(arguments).keeping_focus()
        });
        let buttons: Vec<ToolbarButton> = buttons.collect();
        (!buttons.is_empty()).then(|| div().debug_selector(|| "comparison-line-actions".to_owned()).flex_none().flex().items_center().children(buttons))
    }

    /// Returns each action for `lines` of the difference number `index` of `comparison`, which is called `named`.
    fn actions_called(
        &self,
        named: &str,
        comparison: &TextComparison,
        (index, lines): (usize, ChosenLines),
        app: &App,
    ) -> Vec<(DifferenceAction, String, CommandArguments)> {
        let version = |side: ComparedSide| comparison.text(side).version().get().to_string();
        let path = self.document().read(app).file_path().to_string_lossy();
        let mut arguments = CommandArguments::default().with("path", path).with("index", index.to_string());
        if !self.is_comparing() {
            // While the texts are compared again the number can be that of another difference afterwards, and without the versions nothing is done
            // (COMPARE-086).
            arguments = arguments.with("leftVersion", version(ComparedSide::Left)).with("rightVersion", version(ComparedSide::Right));
        }
        let chosen = match lines {
            ChosenLines::All => None,
            ChosenLines::Added(added) => Some((["firstLine", "lastLine"], added)),
            ChosenLines::Removed(removed) => Some((["firstRemovedLine", "lastRemovedLine"], removed)),
        };
        if let Some(([first, last], range)) = chosen {
            arguments = arguments.with(first, range.start.get().saturating_add(1).to_string()).with(last, range.end.get().to_string());
        }
        self.actions.offered.iter().map(|action| (*action, format!("{} {named}", action.verb), arguments.clone())).collect()
    }

    /// Takes note of the pointer at `position`, or that it has left the texts, for the buttons of the difference there.
    pub(crate) fn point_at(&mut self, position: Option<Point<Pixels>>, context: &mut Context<'_, Self>) {
        let pointed = if self.actions.offered.is_empty() { None } else { position.and_then(|place| self.difference_at(place, context)) };
        if pointed != self.actions.pointed {
            self.actions.pointed = pointed;
            context.notify();
        }
    }

    /// Returns the difference whose rows are at `position` in the window.
    fn difference_at(&self, position: Point<Pixels>, app: &App) -> Option<PointedDifference> {
        let side = [ComparedSide::Left, ComparedSide::Right].into_iter().find(|side| {
            let is_drawn = self.drawn_mode(app) == ComparisonMode::SideBySide || self.side_with_buttons(app) == *side;
            is_drawn && self.text_area(*side, app).is_some_and(|bounds| bounds.contains(&position))
        })?;
        let comparison = self.comparison(app)?;
        let row = comparison.row_of(side, self.editor(side).read(app).line_at(position)?)?;
        // A row that only the other text has lies between two lines, so a neighbor can be the one.
        let near = comparison.first_difference_after(row);
        let index = (near.saturating_sub(1)..=near.saturating_add(1)).find(|index| {
            let rows = comparison.difference(*index).and_then(|difference| self.rows_of(&difference, side, app));
            rows.is_some_and(|place| place.contains(&position.y))
        })?;
        Some((index, versions_of(&comparison)))
    }

    /// Returns the side over whose text the buttons are.
    fn side_with_buttons(&self, app: &App) -> ComparedSide {
        self.drawn_mode(app).only_side().unwrap_or(ComparedSide::Right)
    }

    /// Returns where the text on `side` was drawn last.
    fn text_area(&self, side: ComparedSide, app: &App) -> Option<Bounds<Pixels>> {
        self.editor(side).read(app).text_bounds.get()
    }

    /// Returns from where to where in the window the rows of `difference` are on `side`, with those that only the other text has, also when they are not in
    /// view. Returns `None` when it has no rows there.
    fn rows_of(&self, difference: &TextDifference, side: ComparedSide, app: &App) -> Option<Range<Pixels>> {
        let editor = self.editor(side).read(app);
        let snapshot = editor.model()?.snapshot();
        let place = |line: usize| editor.place_of_word(snapshot.line_start(LineIndex::new(line))?);
        let count = |of: ComparedSide| {
            let lines = lines_on(difference, of);
            lines.end.get().saturating_sub(lines.start.get())
        };
        let (own, other, first) = (count(side), count(side.other()), lines_on(difference, side).start.get());
        // How many rows stand above the lines of this side, and how many there are.
        let (above, rows) = match self.drawn_mode(app) {
            ComparisonMode::SideBySide => (if own == 0 { other } else { 0 }, own.max(other)),
            ComparisonMode::Inline => (other, own.saturating_add(other)),
            ComparisonMode::LeftOnly | ComparisonMode::RightOnly => (0, own),
        };
        let line_height = place(0).map(|line| line.line_bottom - line.line_top)?;
        let height = |lines: usize| line_height * to_float(lines);
        let line_before = first.checked_sub(1).filter(|_| above > 0).and_then(place);
        let top = match line_before {
            Some(line) => line.line_bottom,
            None => place(first)?.line_top - height(above),
        };
        (rows > 0).then(|| top..top + height(rows))
    }

    /// Returns the buttons at the right end of the first line of the difference with the pointer (COMPARE-080). While that line is above the view, they stay at
    /// the top of the text.
    pub(crate) fn render_actions(&self, area: Bounds<Pixels>, theme: &Theme, app: &App) -> Option<AnyElement> {
        let (index, versions) = self.actions.pointed.filter(|_| self.options.shows_staging_controls)?;
        let comparison = self.comparison(app).filter(|known| versions_of(known) == versions)?;
        let side = self.side_with_buttons(app);
        let (text, rows) = (self.text_area(side, app)?, self.rows_of(&comparison.difference(index)?, side, app)?);
        let top = rows.start.max(text.top());
        if top >= rows.end || top >= text.bottom() {
            return None;
        }
        let zoom = self.editor(side).read(app).model().map_or_else(ZoomLevel::default, EditorModel::zoom);
        let buttons = self.actions_for(&comparison, index, app).into_iter().map(|(action, label, arguments)| {
            ToolbarButton::new(action.command, action.icon, action.tooltip).with_text(label).with_arguments(arguments).at_zoom(zoom).keeping_focus()
        });
        let place = div().debug_selector(|| "comparison-difference-actions".to_owned()).absolute().top(top - area.top()).right(area.right() - text.right());
        let shape = place.max_w(text.size.width).overflow_hidden().flex().items_center().bg(to_color(theme.colors.tool_window_background));
        Some(shape.border(to_pixels(theme.metrics.pane_border_width)).border_color(to_color(theme.colors.menu_border)).children(buttons).into_any_element())
    }
}

/// Returns the rows that the context menu of a compared text begins with: what can be done with the difference that has the caret (COMPARE-085). An agent that
/// may not read the comparison is told none (COMPARE-105).
pub(crate) fn difference_menu_rows(app: &App) -> Vec<MenuItem> {
    let Ok(view) = active_comparison(app) else { return Vec::new() };
    let shown = view.read(app);
    let Some(comparison) = shown.comparison(app).filter(|_| shown.check_open_to_asker(app).is_ok()) else { return Vec::new() };
    let Some(index) = shown.current_difference(&comparison, app) else { return Vec::new() };
    let actions = shown.actions_for(&comparison, index, app).into_iter();
    let mut rows: Vec<MenuItem> = actions
        .map(|(action, label, arguments)| MenuItem::CommandRow(MenuCommandRow { arguments, ..MenuCommandRow::new(action.command).with_own_label(label) }))
        .collect();
    if !rows.is_empty() {
        rows.push(MenuItem::Separator);
    }
    rows
}

/// Returns the versions of the texts of `comparison`, the left one first.
fn versions_of(comparison: &TextComparison) -> [TextVersion; 2] {
    [ComparedSide::Left, ComparedSide::Right].map(|side| comparison.text(side).version())
}

/// Returns what the lines of `part` are called: "Line 10" or "Lines 12-13", as the right text counts them, or the left one when it has none there.
pub(crate) fn name_of_lines(part: &TextDifference) -> String {
    name_of_line_range(if part.right_lines.is_empty() { &part.left_lines } else { &part.right_lines })
}

/// Returns what `lines` are called: "Line 10" or "Lines 12-13".
pub fn name_of_line_range(lines: &Range<LineIndex>) -> String {
    let (first, last) = (lines.start.get().saturating_add(1), lines.end.get());
    if last <= first { format!("Line {first}") } else { format!("Lines {first}-{last}") }
}
