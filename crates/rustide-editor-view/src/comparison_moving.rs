//! Going from difference to difference and from side to side in a comparison (COMPARE-040, COMPARE-041, COMPARE-045).

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_editor::EditorModel;
use rustide_text::{ComparedSide, LineIndex, TextComparison, TextDifference, TextPosition};
use rustide_user_interface::CommandDispatcher;

use crate::{
    AGENT_OPERATION_NOTE, ComparisonDocument, StepDirection, StepUnderWay,
    comparison_access::{after_look, after_look_until_done},
    comparison_document::{COMPARISON_KEY_CONTEXT, active_comparison, enable_in_comparison, shown_comparison},
    comparison_modes::ComparisonMode,
    comparison_state::lines_on,
    editor_navigation::NavigationReport,
    editor_view::PlaceToShow,
};

/// Goes to the next difference.
pub(crate) const NEXT_DIFFERENCE: CommandId = CommandId::new("comparison.next-difference");

/// The icon of [`NEXT_DIFFERENCE`], an arrow down (COMPARE-020).
pub(crate) const NEXT_DIFFERENCE_ICON: &str = "next-difference";

/// Goes to the previous difference.
pub(crate) const PREVIOUS_DIFFERENCE: CommandId = CommandId::new("comparison.previous-difference");

/// The icon of [`PREVIOUS_DIFFERENCE`], an arrow up (COMPARE-020).
pub(crate) const PREVIOUS_DIFFERENCE_ICON: &str = "previous-difference";

/// Goes to the difference with a number.
const GO_TO_DIFFERENCE: CommandId = CommandId::new("comparison.go-to-difference");

/// Moves the keyboard to the other side.
const SWITCH_SIDE: CommandId = CommandId::new("comparison.switch-side");

/// Reads the text at the right again after that failed.
pub(crate) const READ_AGAIN: CommandId = CommandId::new("comparison.read-again");

/// The input of [`GO_TO_DIFFERENCE`].
const DIFFERENCE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "index",
    description: "The number of the difference, counted from 0 at the top.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Where the caret was when something was begun that takes a difference away, such as staging it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LeftPlace {
    /// The side with the keyboard, and the caret there.
    caret: (ComparedSide, TextPosition),
    /// The line of the right text at which the difference begins.
    line: LineIndex,
}

impl ComparisonDocument {
    /// Notes that the difference that begins at `line` of the right text is about to go away, because another left text comes that has it already. The caret
    /// then goes to the next difference that is left, unless it was moved by then (COMPARE-051).
    pub fn leave_difference(&mut self, line: LineIndex, app: &App) {
        self.leaves = self.place_of_caret(app).map(|caret| LeftPlace { caret, line });
    }

    /// Goes on from the difference that [`Self::leave_difference`] has named to the next one of `comparison`, or to the last one when none comes after. The
    /// view moves only when that is not in view.
    pub(crate) fn go_on(&mut self, comparison: &TextComparison, context: &mut Context<'_, Self>) {
        let Some(place) = self.leaves.take().filter(|left| self.place_of_caret(context) == Some(left.caret)) else { return };
        let row = comparison.row_of(ComparedSide::Right, place.line).unwrap_or_else(|| comparison.row_count());
        let Some(last) = comparison.difference_count().checked_sub(1) else { return };
        if let Some(difference) = comparison.difference(comparison.first_difference_after(row).min(last)) {
            self.show_difference_at(comparison, difference, PlaceToShow::CaretInMiddle, context);
        }
    }

    /// Returns the side with the keyboard and the caret there, or `None` without a text. With both texts in one editor it is the place in the right one, which
    /// stays when the left text is another one.
    fn place_of_caret(&self, app: &App) -> Option<(ComparedSide, TextPosition)> {
        let side = if self.mode == ComparisonMode::Inline { ComparedSide::Right } else { self.keyboard_side() };
        let model = self.editor(side).read(app).model()?;
        Some((side, model.snapshot().position_of(model.selection().head)))
    }

    /// Goes to the neighboring difference in `direction` from the caret's row, or on to the next file (COMPARE-041), or says that there is none. Returns what
    /// is still under way, if something is.
    ///
    /// # Errors
    ///
    /// Returns that the differences are not known yet, or why the next file cannot be opened.
    fn step(&mut self, direction: StepDirection, context: &mut Context<'_, Self>) -> Result<Option<StepUnderWay>, String> {
        let Some(comparison) = self.comparison(context) else {
            // Versions without a text have no differences to go to.
            return if self.is_comparing() || self.in_list.is_none() { Err(not_compared()) } else { self.step_to_file(direction, context) };
        };
        let found = match self.mode.only_side() {
            Some(side) => neighbor_alone(&comparison, side, self.caret_line(context), direction),
            None => neighbor(&comparison, self.caret_row(&comparison, context), direction),
        };
        match found {
            Some(difference) => {
                self.forget_first_press(context);
                self.show_difference(&comparison, difference, context);
                Ok(None)
            }
            None => self.step_to_file(direction, context),
        }
    }

    /// Goes to the difference number `index` from the top.
    ///
    /// # Errors
    ///
    /// Returns that there is none, or that the differences are not known yet.
    fn go_to_difference(&mut self, index: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (comparison, difference) = self.numbered_difference(index, context)?;
        self.show_difference(&comparison, difference, context);
        Ok(())
    }

    /// Returns the difference number `index` from the top, after the comparison that it is in.
    ///
    /// # Errors
    ///
    /// Returns that there is none, or that the differences are not known yet.
    fn numbered_difference(&self, index: usize, app: &App) -> Result<(TextComparison, TextDifference), String> {
        let comparison = self.comparison(app).ok_or_else(not_compared)?;
        let difference = comparison.difference(index).ok_or_else(|| format!("There is no difference with the number {index}; the first one is 0."))?;
        Ok((comparison, difference))
    }

    /// Puts the caret at the start of `difference`, in the side with the keyboard when it has lines there and otherwise in the other one, or where
    /// it is in the text that is shown alone. The other side comes along, also while each scrolls by itself (COMPARE-043).
    fn show_difference(&mut self, comparison: &TextComparison, difference: TextDifference, context: &mut Context<'_, Self>) {
        let place = PlaceToShow::CaretAboveRows(difference.rows.len());
        self.show_difference_at(comparison, difference, place, context);
    }

    /// Puts the caret into `difference` as [`Self::show_difference`] does, and scrolls to `place`.
    fn show_difference_at(&mut self, comparison: &TextComparison, difference: TextDifference, place: PlaceToShow, context: &mut Context<'_, Self>) {
        if let Some(side) = self.mode.only_side() {
            self.put_caret(side, TextPosition { line: stop_line(comparison, &difference, side), ..TextPosition::default() }, place, context);
            return;
        }
        let is_empty_here = match self.keyboard_side() {
            ComparedSide::Left => difference.left_lines.is_empty(),
            ComparedSide::Right => difference.right_lines.is_empty(),
        };
        let side = if is_empty_here { self.keyboard_side().other() } else { self.keyboard_side() };
        let lines = match side {
            ComparedSide::Left => difference.left_lines,
            ComparedSide::Right => difference.right_lines,
        };
        self.put_caret(side, TextPosition { line: lines.start, ..TextPosition::default() }, place, context);
        self.bring_together(side, context);
    }

    /// Goes to the difference at `line` of the right text, or to the nearest one, now or as soon as the differences are found (COMPARE-087). Without any it
    /// goes to the line.
    pub(crate) fn show_change_at(&mut self, line: LineIndex, context: &mut Context<'_, Self>) {
        let Some(comparison) = self.comparison(context).filter(|_| !self.is_comparing()) else {
            self.wanted_line = Some(line);
            return;
        };
        if let Some(difference) = difference_at(&comparison, line) {
            self.show_difference(&comparison, difference, context);
        } else {
            self.put_caret(ComparedSide::Right, TextPosition { line, ..TextPosition::default() }, PlaceToShow::CaretInMiddle, context);
        }
    }

    /// Puts the caret into `line` of the right text, or into its last line, in the middle of the view, now or as soon as the differences are found
    /// (COMPARE-089). While the left text is shown alone it is the line beside that one.
    pub fn go_to_line(&mut self, line: LineIndex, context: &mut Context<'_, Self>) {
        let Some(comparison) = self.comparison(context).filter(|_| !self.is_comparing()) else {
            self.line_to_go_to = Some(line);
            return;
        };
        let there = line.min(comparison.text(ComparedSide::Right).last_line());
        let (side, shown) = match self.mode.only_side() {
            Some(ComparedSide::Left) => (ComparedSide::Left, line_beside(&comparison, ComparedSide::Right, there)),
            Some(ComparedSide::Right) | None => (ComparedSide::Right, there),
        };
        self.put_caret(side, TextPosition { line: shown, ..TextPosition::default() }, PlaceToShow::CaretInMiddle, context);
        self.bring_together(side, context);
    }

    /// Moves the keyboard to the other side, to the row of the caret or the nearest one with text there.
    ///
    /// # Errors
    ///
    /// Returns that the text is not open yet.
    fn switch_side(&self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (side, other) = (self.keyboard_side(), self.keyboard_side().other());
        let position = self.editor(side).read(context).model().map(|model| model.snapshot().position_of(model.selection().head)).ok_or_else(not_compared)?;
        let line = self.comparison(context).map_or(position.line, |comparison| line_beside(&comparison, side, position.line));
        self.put_caret(other, TextPosition { line, ..position }, PlaceToShow::Caret, context);
        Ok(())
    }

    /// Puts the caret of `side`, which gets the keyboard, at `position` and scrolls to `place`.
    pub(crate) fn put_caret(&self, side: ComparedSide, position: TextPosition, place: PlaceToShow, context: &mut Context<'_, Self>) {
        self.give_keyboard(side);
        self.editor(side.other()).update(context, |_, editor_context| editor_context.notify());
        self.editor(side).update(context, |view, editor_context| {
            view.go_to_place(position..position, place, NavigationReport::Nothing, editor_context);
        });
        context.notify();
    }

    /// Returns the differences of the texts as they are now, once they were found.
    pub(crate) fn comparison(&self, app: &App) -> Option<TextComparison> {
        if self.whole_text(app).is_some() {
            return None;
        }
        let model = self.editor(ComparedSide::Right).read(app).model()?;
        Some(model.outlining().display_map().compared_rows()?.comparison().clone())
    }

    /// Returns whether it shows any difference.
    pub fn has_differences(&self, app: &App) -> bool {
        self.comparison(app).is_some_and(|comparison| comparison.difference_count() > 0)
    }

    /// Returns the line of the caret in the side with the keyboard.
    fn caret_line(&self, app: &App) -> LineIndex {
        self.editor(self.keyboard_side()).read(app).model().map_or_default(EditorModel::caret_line)
    }

    /// Returns the row of the caret in the side with the keyboard.
    fn caret_row(&self, comparison: &TextComparison, app: &App) -> usize {
        comparison.row_of(self.keyboard_side(), self.caret_line(app)).unwrap_or_else(|| comparison.row_count())
    }
}

/// Returns the difference in `direction` from `row`, if there is one.
fn neighbor(comparison: &TextComparison, row: usize, direction: StepDirection) -> Option<TextDifference> {
    let nearest = comparison.first_difference_after(row);
    let at_nearest = comparison.difference(nearest);
    match direction {
        StepDirection::Next => at_nearest.filter(|found| found.rows.start > row).or_else(|| comparison.difference(nearest.saturating_add(1))),
        StepDirection::Previous => {
            at_nearest.filter(|found| found.rows.start < row).or_else(|| nearest.checked_sub(1).and_then(|before| comparison.difference(before)))
        }
    }
}

/// Returns the difference that `line` of the right text is in, or the removed lines right below or above it, or the next difference, or the last one.
fn difference_at(comparison: &TextComparison, line: LineIndex) -> Option<TextDifference> {
    let row = comparison.row_of(ComparedSide::Right, line).unwrap_or_else(|| comparison.row_count());
    let next = comparison.first_difference_after(row);
    let before = next.checked_sub(1).and_then(|index| comparison.difference(index));
    let is_beside = |found: &TextDifference| found.right_lines.contains(&line) || found.right_lines.start.get() == line.get().saturating_add(1);
    let is_removed_above = |found: &TextDifference| found.right_lines.is_empty() && found.right_lines.start == line;
    let below = comparison.difference(next);
    let beside = below.clone().filter(is_beside).or_else(|| before.clone().filter(is_removed_above));
    beside.or(below).or(before)
}

/// Returns the difference in `direction` from `line` of the text on `side`, which is shown alone, if there is one. Each is at the line that [`stop_line`] says.
fn neighbor_alone(comparison: &TextComparison, side: ComparedSide, line: LineIndex, direction: StepDirection) -> Option<TextDifference> {
    // The difference that ends at the line or below it, or one of its neighbors, is the nearest one.
    let row = comparison.row_of(side, line).unwrap_or_else(|| comparison.row_count());
    let nearest = comparison.first_difference_after(row);
    let mut around = (nearest.saturating_sub(2)..nearest.saturating_add(2)).filter_map(|index| comparison.difference(index));
    match direction {
        StepDirection::Next => around.find(|found| stop_line(comparison, found, side) > line),
        StepDirection::Previous => around.rfind(|found| stop_line(comparison, found, side) < line),
    }
}

/// Returns the line of the text on `side`, shown alone, at which `difference` is stopped at: its first line there, or the line that follows it when it has
/// none, or the last line when nothing follows (COMPARE-054).
fn stop_line(comparison: &TextComparison, difference: &TextDifference, side: ComparedSide) -> LineIndex {
    lines_on(difference, side).start.min(comparison.text(side).last_line())
}

/// Returns the line of the other text that is beside `line` of the text on `side`. Where the other text has none, that is the line above the room for it, or
/// the first line when there is none above.
pub(crate) fn line_beside(comparison: &TextComparison, side: ComparedSide, line: LineIndex) -> LineIndex {
    let in_other = |left: LineIndex, right: LineIndex| match side {
        ComparedSide::Left => right,
        ComparedSide::Right => left,
    };
    let Some(row) = comparison.row_of(side, line) else { return comparison.text(side.other()).last_line() };
    let beside = comparison.row(row).and_then(|compared| match side {
        ComparedSide::Left => compared.right,
        ComparedSide::Right => compared.left,
    });
    beside.unwrap_or_else(|| {
        let end = comparison.difference(comparison.first_difference_after(row)).map(|found| in_other(found.left_lines.end, found.right_lines.end));
        LineIndex::new(end.map_or(0, LineIndex::get).saturating_sub(1))
    })
}

/// Returns why nothing can be done in a comparison yet.
fn not_compared() -> String {
    "The texts are not compared yet.".to_owned()
}

/// Registers the commands that move in the active comparison.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_moving(app: &mut App) -> Result<(), CommandError> {
    let steps = [
        (NEXT_DIFFERENCE, "Next Difference", "F8", NEXT_DIFFERENCE_ICON, StepDirection::Next),
        (PREVIOUS_DIFFERENCE, "Previous Difference", "Shift+F8", PREVIOUS_DIFFERENCE_ICON, StepDirection::Previous),
    ];
    for (id, label, shortcut, icon, direction) in steps {
        // Lists have these keys too, so a comparison with the focus comes first.
        let command = in_comparison(Command::new(id, label).with_shortcut(shortcut).with_icon(icon)).with_preferred_context(COMPARISON_KEY_CONTEXT);
        let step = after_look_until_done(
            shown_comparison,
            |_, _| Ok(()),
            move |_, run_app| active_comparison(run_app)?.update(run_app, |view, context| view.step(direction, context)),
        );
        CommandDispatcher::register_maybe_starting(app, command, step)?;
        enable_in_comparison(app, id, move |view, enabled_app| {
            let shown = view.read(enabled_app);
            has_differences(view, enabled_app) || (!shown.is_comparing() && shown.has_file(direction, enabled_app))
        });
    }
    let go_to = in_comparison(Command::new(GO_TO_DIFFERENCE, "Go To Difference").with_parameters(DIFFERENCE_PARAMETERS));
    let check = |arguments: &CommandArguments, check_app: &App| {
        let index = wanted_index(arguments)?;
        active_comparison(check_app)?.read(check_app).numbered_difference(index, check_app).map(drop)
    };
    register_checked(app, go_to, check, |view, arguments, context| view.go_to_difference(wanted_index(arguments)?, context))?;
    enable_in_comparison(app, GO_TO_DIFFERENCE, has_differences);
    let switch = in_comparison(Command::new(SWITCH_SIDE, "Switch Between the Compared Texts").with_shortcut("Ctrl+\\, Ctrl+Tab"));
    register(app, switch, |view, _, context| view.switch_side(context))?;
    enable_in_comparison(app, SWITCH_SIDE, |view, enabled_app| view.read(enabled_app).mode.only_side().is_none());
    register(app, in_comparison(Command::new(READ_AGAIN, "Read the Compared Text Again")), |view, _, context| view.read_again(context))?;
    enable_in_comparison(app, READ_AGAIN, |view, enabled_app| view.read(enabled_app).failure(enabled_app).is_some());
    Ok(())
}

/// Returns `command` with keys that hold only in a comparison, harmless for agents (COMPARE-104), which are told where they read how it ended.
pub(crate) const fn in_comparison(command: Command) -> Command {
    command.with_shortcut_context(COMPARISON_KEY_CONTEXT).with_agent_access(AgentAccess::Harmless).with_result_note(AGENT_OPERATION_NOTE)
}

/// Registers `command`, which does `run` with the active comparison. [`enable_in_comparison`] says who may.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register(
    app: &mut App,
    command: Command,
    run: impl Fn(&mut ComparisonDocument, &CommandArguments, &mut Context<'_, ComparisonDocument>) -> Result<(), String> + 'static,
) -> Result<(), CommandError> {
    register_checked(app, command, |_, _| Ok(()), run)
}

/// Does what [`register`] does for a command with arguments, of which `check` says to an agent at once what is wrong with them ([`after_look`]).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
fn register_checked(
    app: &mut App,
    command: Command,
    check: impl Fn(&CommandArguments, &App) -> Result<(), String> + 'static,
    run: impl Fn(&mut ComparisonDocument, &CommandArguments, &mut Context<'_, ComparisonDocument>) -> Result<(), String> + 'static,
) -> Result<(), CommandError> {
    let handler = after_look(shown_comparison, check, move |arguments, run_app| {
        let comparison = active_comparison(run_app)?;
        comparison.update(run_app, |view, context| run(view, arguments, context))
    });
    CommandDispatcher::register_maybe_starting(app, command, handler)
}

/// Returns the number of the difference that `arguments` name.
///
/// # Errors
///
/// Returns that they name none.
fn wanted_index(arguments: &CommandArguments) -> Result<usize, String> {
    let text = arguments.get("index").unwrap_or_default();
    text.trim().parse().map_err(|_| format!("The number of a difference is a whole number from 0 on, not \"{text}\"."))
}

/// Returns whether `view` shows any difference.
fn has_differences(view: &Entity<ComparisonDocument>, app: &App) -> bool {
    view.read(app).has_differences(app)
}
