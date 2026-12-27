//! The long state `comparison.active` (COMPARE-101): what automation reads of the comparison in the active tab.

use std::{ops::Range, rc::Rc};

use gpui::{App, Task};
use rustide_commands::{CommandError, CommandId};
use rustide_text::{ComparedSide, LineEnding, LineIndex, TextComparison, TextDifference, TextEncoding};
use rustide_user_interface::{StatePart, StateRegistry, menu_rows_state};
use serde_json::{Value, json};

use crate::{
    ComparisonDocument,
    comparison_document::{active_comparison, file_name, side_name},
    comparison_summary::ShownLines,
    difference_actions::difference_menu_rows,
};

/// The state.
const ACTIVE_COMPARISON: &str = "comparison.active";

/// What the state shows.
const DESCRIPTION: &str = "The comparison in the active tab, or the one between the lines of the active document while that has the keyboard (peekDifference of the document), or null. Its list is `differences`: each with its index, its kind (added, removed or changed) and, for the left and the right text, the first line, counted from 1 (without lines there, the line before which they would be), the number of lines, and their texts with the changed words as ranges in bytes of the line. Of a very long difference only the first lines are given, and isCutOff says so. Both texts have their name, path, version, the version of the snapshot, whether they can be edited, the line ending, the encoding (null when it is not known), withoutText (null, or the reason, size in bytes and date in seconds since 1970 of a version whose text cannot be shown), and the caret and selection. differenceCount is null until the texts were compared; while isComputing is true, the differences are those from before the last change, snapshotVersion is null, and no command takes the number of one: read the state again. The commands in actions act on a difference: they take its index, or lines of it, with both snapshot versions. Those in fileActions act on the whole file and take its path; canRunFileActions says whether their buttons work now, which they do only while the repository of the file is shown. contextMenuStart has the rows for the difference with the caret. An agent is told a comparison only when the files of both versions are in its folders. Otherwise the state holds withheld and nothing else.";

/// The most lines of a text that are given for one difference, so that the work for it has a limit (LONGSTATE-030).
const MAXIMUM_LINE_COUNT: usize = 1_000;

/// The most bytes of a text that are given for one difference, apart from what its last line has more.
const MAXIMUM_TEXT_SIZE: usize = 1024 * 1024;

impl ComparisonDocument {
    /// Returns the state of the comparison with the differences of `part`, or only that it is withheld from the agent that reads it (COMPARE-105).
    fn active_state(&self, part: StatePart, app: &App) -> Value {
        if !self.is_told(app) {
            return json!({ "withheld": true });
        }
        let comparison = self.comparison(app);
        let differences = comparison.as_ref().map_or_default(|compared| {
            let numbers = part.start()..compared.difference_count();
            part.read_items(numbers.filter_map(|index| Some(difference_state(compared, index, &compared.difference(index)?))))
        });
        let line_count = |side: ComparedSide| comparison.as_ref().map(|compared| compared.changed_line_count(side));
        json!({
            "differences": differences,
            "differenceCount": comparison.as_ref().map(TextComparison::difference_count),
            "firstDifference": part.start(),
            "currentDifference": comparison.as_ref().and_then(|compared| self.current_difference(compared, app)),
            "removedLineCount": line_count(ComparedSide::Left),
            "addedLineCount": line_count(ComparedSide::Right),
            "hiddenLineCount": comparison.as_ref().map(TextComparison::hidden_line_count),
            "isComputing": self.is_comparing(),
            "message": self.failure(app).or_else(|| self.whole_text(app)).or_else(|| self.message(app)).map(|message| message.to_string()),
            "mode": self.mode.name(),
            "ignoresTrimWhitespace": self.options.ignores_white_space(),
            "synchronizesViews": self.options.synchronizes_views,
            "contextMenuStart": menu_rows_state(&difference_menu_rows(app), app),
            "showsStagingControls": self.options.shows_staging_controls,
            "showsOverviewMargin": self.shows_overview(app),
            "actions": self.offered_actions().iter().map(|action| action.command.as_str()).collect::<Vec<_>>(),
            "fileActions": self.shown_file_actions().iter().map(|action| action.command.as_str()).collect::<Vec<_>>(),
            "canRunFileActions": self.file_actions.can_run && !self.shown_file_actions().is_empty(),
            "isSummary": self.shown_lines == ShownLines::Differing,
            "keyboardSide": side_name(self.keyboard_side()),
            "left": self.side_state(ComparedSide::Left, app),
            "right": self.side_state(ComparedSide::Right, app),
        })
    }

    /// Returns the number of the difference that has the caret, if it is in one.
    pub(crate) fn current_difference(&self, comparison: &TextComparison, app: &App) -> Option<usize> {
        let side = self.keyboard_side();
        let line = self.editor(side).read(app).model()?.caret_line();
        let index = comparison.first_difference_after(comparison.row_of(side, line)?);
        lines_on(&comparison.difference(index)?, side).contains(&line).then_some(index)
    }

    /// Returns what the text on `side` is, and where its caret and selection are.
    fn side_state(&self, side: ComparedSide, app: &App) -> Value {
        let [left_path, right_path] = self.paths(app);
        let [left_version, right_version] = &self.versions;
        let (path, version) = match side {
            ComparedSide::Left => (left_path, left_version),
            ComparedSide::Right => (right_path, right_version),
        };
        let has_document = side == ComparedSide::Right && self.has_document();
        let written_as = has_document.then(|| self.document().read(app).written_as()).flatten();
        let (encoding, line_ending) = match self.version(side) {
            Some(kept) => (kept.encoding(), kept.line_ending()),
            None => (written_as.map(|(encoding, _)| encoding), written_as.map(|(_, line_ending)| line_ending)),
        };
        let model = self.editor(side).read(app).model();
        json!({
            "name": file_name(&path),
            "path": path.display().to_string(),
            "version": (!self.is_of_two_files()).then(|| version.in_state().as_ref()),
            // The differences told are not those of the new text yet, so no command can name one of them (COMPARE-086).
            "snapshotVersion": model.filter(|_| !self.is_comparing()).map(|text| text.version().get()),
            "canEdit": has_document && model.is_some(),
            "lineEnding": line_ending.map(LineEnding::name),
            "encoding": encoding.map(TextEncoding::name),
            "withoutText": self.without_text(side, app).map(|told| told.state()),
            "caret": model.map(|text| {
                json!({ "line": text.caret_line().get().saturating_add(1), "character": text.caret_character_column().saturating_add(1) })
            }),
            "selection": model.map(|text| json!({ "anchor": text.selection().anchor.get(), "head": text.selection().head.get() })),
        })
    }
}

/// Returns `difference`, which has the number `index` in `comparison`, for the state.
fn difference_state(comparison: &TextComparison, index: usize, difference: &TextDifference) -> Value {
    let kind = match (difference.left_lines.is_empty(), difference.right_lines.is_empty()) {
        (true, _) => "added",
        (false, true) => "removed",
        (false, false) => "changed",
    };
    let mut is_cut_off = false;
    let mut side_state = |side: ComparedSide| {
        let lines = lines_on(difference, side);
        let line_count = lines.end.get().saturating_sub(lines.start.get());
        let told = told_lines(comparison, side, &lines);
        is_cut_off |= told.len() < line_count;
        json!({ "firstLine": lines.start.get().saturating_add(1), "lineCount": line_count, "lines": told })
    };
    let (left, right) = (side_state(ComparedSide::Left), side_state(ComparedSide::Right));
    let mut state = json!({ "index": index, "kind": kind, "left": left, "right": right });
    if let Some(fields) = state.as_object_mut().filter(|_| is_cut_off) {
        fields.insert("isCutOff".to_owned(), true.into());
    }
    state
}

/// Returns the first of `lines` of the text on `side` with their changed words, as many as one difference may have in the state.
fn told_lines(comparison: &TextComparison, side: ComparedSide, lines: &Range<LineIndex>) -> Vec<Value> {
    let text = comparison.text(side);
    let mut byte_count = 0_usize;
    let numbers = (lines.start.get()..lines.end.get()).take(MAXIMUM_LINE_COUNT).map(LineIndex::new);
    let told = numbers.map_while(|line| {
        if byte_count >= MAXIMUM_TEXT_SIZE {
            return None;
        }
        let content = text.line_text(line)?;
        byte_count = byte_count.saturating_add(content.len());
        let words: Vec<Value> =
            comparison.changed_words(side, line).into_iter().map(|word| json!({ "start": word.start.get(), "end": word.end.get() })).collect();
        Some(json!({ "text": content, "changedWords": words }))
    });
    told.collect()
}

/// Returns the lines of `difference` in the text on `side`.
pub(crate) fn lines_on(difference: &TextDifference, side: ComparedSide) -> Range<LineIndex> {
    match side {
        ComparedSide::Left => difference.left_lines.clone(),
        ComparedSide::Right => difference.right_lines.clone(),
    }
}

/// Registers the state. Before each reading of an agent it is looked up where the files lie now.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the state is registered already.
pub(crate) fn register_comparison_state(app: &mut App) -> Result<(), CommandError> {
    let read = |reader_app: &App, part: StatePart| {
        active_comparison(reader_app).map_or(Value::Null, |comparison| comparison.read(reader_app).active_state(part, reader_app))
    };
    StateRegistry::register_long(app, ACTIVE_COMPARISON, DESCRIPTION, Rc::new(read)).map_err(|id| CommandError::DuplicateId { id: CommandId::new(id) })?;
    let prepare = |prepare_app: &mut App| {
        active_comparison(prepare_app)
            .map_or_else(|_| Task::ready(()), |comparison| comparison.update(prepare_app, |view, context| view.look_for_reading(context)))
    };
    StateRegistry::set_preparation(app, ACTIVE_COMPARISON, Rc::new(prepare));
    Ok(())
}
