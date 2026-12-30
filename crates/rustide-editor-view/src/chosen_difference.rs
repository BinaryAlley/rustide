//! The [`ChosenDifference`] type: which lines of which difference a command acts on (COMPARE-080 to COMPARE-086, COMPARE-103).

use std::{ops::Range, path::Path, slice};

use gpui::{App, Context};
use rustide_commands::{CommandArguments, CommandParameter, ParameterKind};
use rustide_editor::{EditorModel, StepId};
use rustide_platform::is_same_path;
use rustide_text::{
    ChosenLines, ComparedSide, LineEnding, LineIndex, TextComparison, TextDifference, TextEdit, TextEncoding, edit_with_lines_of,
    edits_with_parts_of,
};
use rustide_user_interface::{FileAccess, TextStep};

use crate::{
    ComparisonDocument, EditorView, comparison_document::file_name, comparison_state::lines_on, difference_actions::name_of_lines, earlier_text::EarlierSide,
    editor_view::WrittenAs,
};

/// How a left text was written: its encoding, and its line ending unless it has a single line.
pub(crate) type LeftWrittenAs = (TextEncoding, Option<LineEnding>);

/// The input of a command that acts on a difference of the active comparison (COMPARE-103). Without any, it acts on the difference with the caret, and on the
/// selected lines when some are selected there.
pub const DIFFERENCE_ARGUMENTS: &[CommandParameter] = &[
    optional("path", "The absolute path of the file, to make sure that the active comparison is of it.", ParameterKind::Path),
    optional(
        "index",
        "The number of the difference, counted from 0 at the top. Needed with any other argument; without all of them it is the one with the caret.",
        ParameterKind::Text,
    ),
    optional(
        "leftVersion",
        "The snapshotVersion of the left text that the numbers are for, needed with any other argument. Nothing is done when it is another one now, or while the texts are compared again.",
        ParameterKind::Text,
    ),
    optional(
        "rightVersion",
        "The snapshotVersion of the right text that the numbers are for, needed with any other argument. Nothing is done when it is another one now.",
        ParameterKind::Text,
    ),
    optional("firstLine", "The first line of the right text to act on, counted from 1; the whole difference when left out.", ParameterKind::Text),
    optional("lastLine", "The last such line, needed with firstLine.", ParameterKind::Text),
    optional("firstRemovedLine", "The first line of the left text to act on, counted from 1, in place of firstLine.", ParameterKind::Text),
    optional("lastRemovedLine", "The last such line, needed with firstRemovedLine.", ParameterKind::Text),
];

/// Lines of one difference of a comparison, whose texts are those that the comparison shows now.
#[derive(Debug, Clone)]
pub struct ChosenDifference {
    /// The comparison.
    pub comparison: TextComparison,
    /// The number of the difference.
    pub index: usize,
    /// The lines, which are all of the difference or some.
    pub part: TextDifference,
}

impl ChosenDifference {
    /// Returns what the lines are called when they are only some of the difference, as in the names of the actions: "Line 10" or "Lines 12-13" (COMPARE-083).
    pub fn name_of_lines(&self) -> Option<String> {
        (self.comparison.difference(self.index).as_ref() != Some(&self.part)).then(|| name_of_lines(&self.part))
    }
}

impl ComparisonDocument {
    /// Returns what a command with [`DIFFERENCE_ARGUMENTS`] acts on. `done` is what the message calls it when nothing was done, such as "staged".
    ///
    /// # Errors
    ///
    /// Returns in a sentence why there is nothing to act on: an agent names a path that is closed to it (COMPARE-105), the texts are not compared yet, or are
    /// compared again while the arguments name a difference by its number, the arguments name nothing, or a text has changed since they were worked out
    /// (COMPARE-086).
    pub fn chosen_difference(&self, arguments: &CommandArguments, done: &str, app: &App) -> Result<ChosenDifference, String> {
        if let Some(named) = arguments.get("path") {
            // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
            FileAccess::now(app).check(Path::new(named), None)?;
        }
        let comparison = self.comparison(app).ok_or_else(|| "The texts are not compared yet.".to_owned())?;
        if arguments.get("path").is_some_and(|path| !is_same_path(Path::new(path), self.document().read(app).file_path())) {
            return Err("The active comparison is of another file.".to_owned());
        }
        // Whoever names something names all that it was seen in, so that nothing is guessed.
        let is_named = DIFFERENCE_ARGUMENTS.iter().any(|parameter| arguments.get(parameter.name).is_some());
        if is_named && self.is_comparing() {
            // The differences are those from before the last change, and have other numbers when the new ones are there.
            return Err(format!("The texts are being compared again. Nothing was {done}. Read the differences once that is done."));
        }
        if let Some(missing) = ["index", "leftVersion", "rightVersion"].into_iter().find(|name| is_named && arguments.get(name).is_none()) {
            return Err(format!("The argument {missing} is missing."));
        }
        for (side, argument) in [(ComparedSide::Left, "leftVersion"), (ComparedSide::Right, "rightVersion")] {
            let compared = comparison.text(side).version();
            if number(arguments, argument)?.is_some_and(|version| u64::try_from(version) != Ok(compared.get())) {
                return Err(self.changed_since(done, app));
            }
        }
        self.check_unchanged(&comparison, done, app)?;
        let named = named_lines(arguments)?;
        let (index, lines) = if let Some(index) = number(arguments, "index")? {
            (index, named.unwrap_or_default())
        } else {
            let index = self.current_difference(&comparison, app).ok_or_else(|| "The caret is in no difference.".to_owned())?;
            (index, self.selected_lines(&comparison, index, app))
        };
        if comparison.difference(index).is_none() {
            return Err(format!("There is no difference with the number {index}; the first one is 0."));
        }
        let part = comparison.part_of_difference(index, &lines).ok_or_else(|| format!("The lines are not all in the difference with the number {index}."))?;
        Ok(ChosenDifference { comparison, index, part })
    }

    /// Checks that the texts are still those that were compared in `comparison`, for whoever has waited since [`Self::chosen_difference`]. `done` is what the
    /// message calls it when nothing was done.
    ///
    /// # Errors
    ///
    /// Returns in a sentence that the file has changed (COMPARE-086).
    pub fn check_unchanged(&self, comparison: &TextComparison, done: &str, app: &App) -> Result<(), String> {
        let is_shown = |side| self.editor(side).read(app).model().is_some_and(|model| model.version() == comparison.text(side).version());
        let is_unchanged = !self.is_left_text_new && [ComparedSide::Left, ComparedSide::Right].into_iter().all(is_shown);
        if is_unchanged { Ok(()) } else { Err(self.changed_since(done, app)) }
    }

    /// Returns the sentence that the file has changed, so that nothing was `done`.
    fn changed_since(&self, done: &str, app: &App) -> String {
        format!("{} has changed since then. Nothing was {done}.", file_name(self.document().read(app).file_path()))
    }

    /// Returns the lines of the difference number `index` that are selected in the text with the keyboard. It is all of the difference when nothing is selected
    /// there, and when removed and added lines are selected together in one editor.
    pub(crate) fn selected_lines(&self, comparison: &TextComparison, index: usize, app: &App) -> ChosenLines {
        let Some(difference) = comparison.difference(index) else { return ChosenLines::All };
        let [left, right] = [ComparedSide::Left, ComparedSide::Right].map(|side| {
            // While the texts are beside each other, each has a selection of its own, and only that with the keyboard counts.
            let is_seen = side == self.keyboard_side() || self.joined_selection.is_some();
            let model = self.editor(side).read(app).model().filter(|_| is_seen)?;
            let (selected, lines) = (selected_lines_of(model)?, lines_on(&difference, side));
            Some(selected.start.max(lines.start)..selected.end.min(lines.end)).filter(|chosen| chosen.start < chosen.end)
        });
        match (left, right) {
            (Some(removed), None) => ChosenLines::Removed(removed),
            (None, Some(added)) => ChosenLines::Added(added),
            (Some(_), Some(_)) | (None, None) => ChosenLines::All,
        }
    }

    /// Puts the left lines of `chosen` in the place of its right ones in the document, as one step of its history that is called `name` (COMPARE-082). When
    /// nothing differs any more, the text and how it is written are those of the left version (COMPARE-086).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the text at the right cannot be edited, it was edited meanwhile, or whoever wants this may not edit it.
    pub fn take_left_lines(&mut self, chosen: &ChosenDifference, name: &'static str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.has_document() {
            return Err("The text at the right cannot be edited.".to_owned());
        }
        let (left, right) = (chosen.comparison.text(ComparedSide::Left), chosen.comparison.text(ComparedSide::Right));
        let is_all = chosen.comparison.difference_count() == 1 && chosen.comparison.difference(0).as_ref() == Some(&chosen.part);
        let prepared = if is_all { self.take_prepared_left_text((left.version(), right.version()), context) } else { None };
        let editor = self.editor(ComparedSide::Right).clone();
        let made = if let Some(change) = prepared {
            editor.update(context, |view, editor_context| view.put_in_document(change, name.into(), editor_context))?
        } else {
            let edits = edits_with_left_lines(&chosen.comparison, slice::from_ref(&chosen.part));
            let step = TextStep { name: name.into(), version: right.version(), edits };
            editor.update(context, |view, editor_context| view.make_step(step, editor_context))?
        };
        let Some(made) = made else { return Ok(()) };
        let left_side = self.version(ComparedSide::Left);
        if let Some(encoding) = left_side.and_then(EarlierSide::encoding) {
            let left_written = (encoding, left_side.and_then(EarlierSide::line_ending));
            self.document().clone().update(context, |document, _| write_with_left_lines(document, made, &chosen.comparison, left_written));
        }
        Ok(())
    }
}

/// Returns the edits that put the left lines of `parts`, which are of different differences of `comparison` in their order, in the place of the right ones.
/// When nothing differs any more after them, the text is the left one to the byte (COMPARE-086).
pub(crate) fn edits_with_left_lines(comparison: &TextComparison, parts: &[TextDifference]) -> Vec<TextEdit> {
    let [left, right] = [ComparedSide::Left, ComparedSide::Right].map(|side| comparison.text(side));
    if parts.len() < comparison.difference_count() {
        // Others are left, so nothing has to be looked at but these lines.
        return parts.iter().map(|part| edit_with_lines_of(right, part.right_lines.clone(), left, part.left_lines.clone())).collect();
    }
    let pairs: Vec<_> = parts.iter().map(|part| (part.right_lines.clone(), part.left_lines.clone())).collect();
    edits_with_parts_of(right, left, &pairs)
}

/// Lets the file of `document` be written as it has to be since the step `made` put left lines of `comparison`, whose left text was written like
/// `left_written`, into its text, which was the right one: like the left version when it is that text now, and otherwise so that it can hold the lines
/// (COMPARE-082, COMPARE-086).
pub(crate) fn write_with_left_lines(
    document: &mut EditorView,
    made: StepId,
    comparison: &TextComparison,
    (left_encoding, left_line_ending): LeftWrittenAs,
) {
    let Some((encoding, line_ending)) = document.written_as() else { return };
    let is_left_text = document.model().is_some_and(|model| model.snapshot().is_same_text(comparison.text(ComparedSide::Left)));
    let after: WrittenAs = if is_left_text {
        (left_encoding, left_line_ending.unwrap_or(line_ending))
    } else {
        (encoding.with_lines_from(comparison.text(ComparedSide::Right), left_encoding), line_ending)
    };
    document.write_after_step(made, after);
}

/// Returns the lines of `model` that have some of its selection, or `None` when nothing is selected. A line that the selection only comes to the start of has
/// nothing of it.
pub(crate) fn selected_lines_of(model: &EditorModel) -> Option<Range<LineIndex>> {
    let (range, text) = (model.selection().range(), model.snapshot());
    if range.is_empty() || !model.selections().is_single() {
        return None;
    }
    let (first, last) = (text.line_of(range.start), text.line_of(range.end));
    let is_last_selected = first == last || text.line_start(last).is_some_and(|start| start < range.end);
    Some(first..LineIndex::new(last.get().saturating_add(usize::from(is_last_selected))))
}

/// Returns the lines that `arguments` name, if they name some.
fn named_lines(arguments: &CommandArguments) -> Result<Option<ChosenLines>, String> {
    let lines = |first: &str, last: &str| -> Result<Option<Range<LineIndex>>, String> {
        match (number(arguments, first)?, number(arguments, last)?) {
            (Some(start), Some(end)) => {
                let before = start.checked_sub(1).ok_or_else(|| "Lines are counted from 1.".to_owned())?;
                Ok(Some(LineIndex::new(before)..LineIndex::new(end)))
            }
            // Which lines are meant is not guessed from one end (COMPARE-103).
            (Some(_), None) => Err(format!("The argument {last} is missing.")),
            (None, Some(_)) => Err(format!("The argument {first} is missing.")),
            (None, None) => Ok(None),
        }
    };
    match (lines("firstLine", "lastLine")?, lines("firstRemovedLine", "lastRemovedLine")?) {
        (Some(_), Some(_)) => Err("Name lines of the right text or of the left one, not of both.".to_owned()),
        (Some(added), None) => Ok(Some(ChosenLines::Added(added))),
        (None, Some(removed)) => Ok(Some(ChosenLines::Removed(removed))),
        (None, None) => Ok(None),
    }
}

/// Returns the whole number that the argument `name` has, or `None` without that argument.
fn number(arguments: &CommandArguments, name: &str) -> Result<Option<usize>, String> {
    let parse = |text: &str| text.trim().parse().map_err(|_| format!("The argument {name} is a whole number from 0 on, not \"{text}\"."));
    arguments.get(name).map(parse).transpose()
}

/// Returns an argument that can be left out.
const fn optional(name: &'static str, description: &'static str, kind: ParameterKind) -> CommandParameter {
    CommandParameter { name, description, kind, is_required: false }
}
