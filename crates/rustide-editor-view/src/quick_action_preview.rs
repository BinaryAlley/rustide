//! The [`QuickActionPreview`] type: what a quick action would change, line by line (QUICKACT-010).

use std::{
    collections::HashSet,
    iter,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

use rustide_editor::{ColumnLayout, shown_characters_from};
use rustide_host_protocol::FileEdits;
use rustide_platform::PathDestination;
use rustide_syntax::{Classification, ClassifiedSpan, Classifier};
use rustide_text::{
    ByteOffset, ComparedSide, EncodingDetection, LineIndex, ReversibleEdits, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds, apply_edits,
};
use rustide_user_interface::{FileAccess, read_closed_file};
use rustide_workspace::FileToChange;
use serde_json::{Value, json};

use crate::code_around::common_indentation;

/// How many lines of code a preview has at most (QUICKACT-010).
const MOST_LINES: usize = 2_000;

/// How many columns of a line it has at most. More do not fit on a screen.
const MOST_COLUMNS: usize = 1_000;

/// A piece of a line, in bytes, with what it is.
type ClassifiedBytes = (Range<usize>, Classification);

/// A file that an action changes, with what is needed to show how.
pub(crate) struct FileToPreview {
    /// Its changes.
    pub(crate) edits: FileEdits,
    /// Its text when it is open. The text of another one is read.
    pub(crate) open_text: Option<TextSnapshot>,
    /// What gives its code the colors.
    pub(crate) classifier: Option<Arc<dyn Classifier>>,
}

/// The text of a file before and after its change.
pub(crate) struct ChangedTexts {
    /// Which of the files that were handed over it is.
    pub(crate) index: usize,
    /// Its path.
    pub(crate) path: PathBuf,
    /// Where the path leads.
    pub(crate) destination: PathDestination,
    /// Its text before the change.
    pub(crate) before: TextSnapshot,
    /// Its text after the change.
    pub(crate) after: TextSnapshot,
    /// The edits between them, one for each that was handed over.
    pub(crate) edits: ReversibleEdits,
    /// What gives its code the colors.
    classifier: Option<Arc<dyn Classifier>>,
}

/// A file that a change was compared with.
pub(crate) struct ComparedFile {
    /// Its path.
    pub(crate) path: PathBuf,
    /// Where the path leads.
    pub(crate) destination: PathDestination,
    /// Its text before the change at the left, and after it at the right.
    pub(crate) comparison: TextComparison,
    /// What gives its code the colors.
    classifier: Option<Arc<dyn Classifier>>,
}

/// What a quick action would change: the changed lines of each file with one line around them, without the indentation that they have in common.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuickActionPreview {
    /// The files, in the order in which they show.
    files: Vec<PreviewFile>,
    /// How many lines are left out because there are too many.
    omitted_count: usize,
}

/// A file with changed lines.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PreviewFile {
    /// Its path.
    path: PathBuf,
    /// Where the path leads, which decides whether an agent may see the lines (QUICKACT-030).
    destination: PathDestination,
    /// What shows of it.
    rows: Vec<PreviewRow>,
}

/// A row of a preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PreviewRow {
    /// The name of the file whose lines follow.
    FileName(String),
    /// Three dots for code that is left out.
    Gap,
    /// A line of code.
    Code(PreviewLine),
    /// How many lines are left out at the end.
    Omitted(usize),
}

/// A line of code in a preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreviewLine {
    /// The text that a changed line is from: the left one for a removed line and the right one for an added line. `None` for a line that stays.
    pub(crate) changed_side: Option<ComparedSide>,
    /// What is drawn, one character for each column.
    pub(crate) text: String,
    /// Its classified pieces, in bytes of the text.
    pub(crate) classifications: Vec<ClassifiedBytes>,
    /// The changed words, in columns.
    pub(crate) words: Vec<Range<usize>>,
}

impl QuickActionPreview {
    /// Works out the preview of a change of `files`, with tabs as `layout` has them. A file that is not open is read as `detection` says. This reads the disk
    /// and compares whole texts, so it belongs on a background thread. Returns `None` when `is_stopped` is set before it is done, or when nothing changes.
    ///
    /// # Errors
    ///
    /// Returns why the changes cannot be shown, such as a file that has another text than the one they are for.
    pub(crate) fn try_new(
        files: Vec<FileToPreview>,
        layout: ColumnLayout,
        detection: EncodingDetection,
        is_stopped: &AtomicBool,
    ) -> Result<Option<Self>, String> {
        let mut preview = Self { files: Vec::new(), omitted_count: 0 };
        let mut room = MOST_LINES;
        let is_done = compare_files(files, detection, is_stopped, |compared| {
            let (rows, omitted) = rows_of(&compared.comparison, compared.classifier.as_ref(), layout, room);
            room = room.saturating_sub(rows.iter().filter(|row| matches!(row, PreviewRow::Code(_))).count());
            preview.omitted_count = preview.omitted_count.saturating_add(omitted);
            if !rows.is_empty() || omitted > 0 {
                preview.files.push(PreviewFile { path: compared.path, destination: compared.destination, rows });
            }
        })?;
        Ok((is_done && !preview.files.is_empty()).then_some(preview))
    }

    /// Returns the rows to draw: those of all files, below the names of these when there are several.
    pub(crate) fn rows(&self) -> Vec<PreviewRow> {
        let has_names = self.files.len() > 1;
        let shown = self.files.iter().filter(|file| !file.rows.is_empty());
        let rows = shown.flat_map(|file| has_names.then(|| PreviewRow::FileName(name_of(&file.path))).into_iter().chain(file.rows.iter().cloned()));
        rows.chain((self.omitted_count > 0).then_some(PreviewRow::Omitted(self.omitted_count))).collect()
    }

    /// Returns the lines by file for automation, or `None` when `access` does not allow one of the files (QUICKACT-030).
    pub(crate) fn state(&self, access: &FileAccess) -> Option<Value> {
        if self.files.iter().any(|file| access.check_told_file(&file.path, Some(&file.destination)).is_err()) {
            return None;
        }
        let row_state = |row: &PreviewRow| match row {
            PreviewRow::Code(line) => {
                let change = match line.changed_side {
                    None => "same",
                    Some(ComparedSide::Left) => "removed",
                    Some(ComparedSide::Right) => "added",
                };
                json!({ "change": change, "text": line.text })
            }
            PreviewRow::Gap | PreviewRow::FileName(_) | PreviewRow::Omitted(_) => json!({ "change": "gap" }),
        };
        let files: Vec<Value> = self
            .files
            .iter()
            .map(|file| json!({ "path": file.path.to_string_lossy(), "lines": file.rows.iter().map(row_state).collect::<Vec<_>>() }))
            .collect();
        Some(json!({ "files": files, "omittedLineCount": self.omitted_count }))
    }
}

impl PreviewLine {
    /// Returns `text`, a line from `changed_side`, without its first `indentation` bytes. The classified `spans` count from the beginning of the line and the
    /// changed `words` too.
    fn new(
        changed_side: Option<ComparedSide>,
        text: &str,
        indentation: usize,
        layout: ColumnLayout,
        (spans, words): (&[ClassifiedBytes], &[Range<ByteOffset>]),
    ) -> Self {
        let mut shown = String::new();
        // Where each character begins: in the line, in what is drawn, and its column.
        let mut places: Vec<(usize, usize, usize)> = Vec::new();
        let mut end_column = 0;
        let cut = text.get(indentation..).unwrap_or_default();
        for character in shown_characters_from(cut.char_indices(), 0, 0..MOST_COLUMNS, layout) {
            places.push((character.offset, shown.len(), character.column));
            shown.extend(iter::repeat_n(character.glyph, character.count));
            end_column = character.column.saturating_add(character.count);
        }
        let end = (shown.len(), end_column);
        let place_of = |offset: usize| {
            let within = offset.saturating_sub(indentation);
            places.get(places.partition_point(|(start, ..)| *start < within)).map_or(end, |(_, byte, column)| (*byte, *column))
        };
        let classifications = spans.iter().map(|(range, classification)| (place_of(range.start).0..place_of(range.end).0, *classification));
        let classifications = classifications.filter(|(range, _)| !range.is_empty()).collect();
        let words = words.iter().map(|word| place_of(word.start.get()).1..place_of(word.end.get()).1).filter(|word| !word.is_empty()).collect();
        Self { changed_side, text: shown, classifications, words }
    }

    /// Returns how many columns it has.
    pub(crate) fn column_count(&self) -> usize {
        self.text.chars().count()
    }
}

/// Compares each of `files` with what its change makes of it and hands it to `take`, except for one that stays as it is. A file that is not open is read as
/// `detection` says. Returns whether that was done for all of them, and `false` when `is_stopped` was set before.
///
/// # Errors
///
/// Returns why the changes cannot be shown, such as a file that has another text than the one they are for.
pub(crate) fn compare_files(
    files: Vec<FileToPreview>,
    detection: EncodingDetection,
    is_stopped: &AtomicBool,
    mut take: impl FnMut(ComparedFile),
) -> Result<bool, String> {
    change_texts(files, detection, |changed| {
        let ChangedTexts { path, destination, before, after, classifier, .. } = changed;
        let Some(comparison) = TextComparison::try_new(&before, &after, WhiteSpaceAtEnds::Counted, is_stopped) else { return false };
        take(ComparedFile { path, destination, comparison, classifier });
        true
    })
}

/// Makes the change of each of `files` in a copy of its text and hands both texts to `take`, except for one that stays as it is, for as long as that returns
/// `true`. A file that is not open is read as `detection` says. Returns whether that was done for all of them.
///
/// # Errors
///
/// Returns why the changes cannot be shown, such as a file that has another text than the one they are for.
pub(crate) fn change_texts(files: Vec<FileToPreview>, detection: EncodingDetection, mut take: impl FnMut(ChangedTexts) -> bool) -> Result<bool, String> {
    let (edits, sources): (Vec<_>, Vec<_>) = files.into_iter().map(|file| (file.edits, (file.open_text, file.classifier))).unzip();
    let checked = FileToChange::check_all(edits).map_err(|error| error.to_string())?;
    let mut known: HashSet<Option<PathBuf>> = HashSet::new();
    for (index, (file, (open_text, classifier))) in checked.iter().zip(sources).enumerate() {
        let destination = PathDestination::of(file.path());
        // The same file can be in a change by two paths that lead to it.
        if file.is_empty() || !known.insert(destination.path().map(Path::to_path_buf)) {
            continue;
        }
        let (before, after, changed) = texts_of(file, open_text, detection)?;
        if !take(ChangedTexts { index, path: file.path().to_path_buf(), destination, before, after, edits: changed, classifier }) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Returns the name of the file at `path`.
pub(crate) fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Returns the text of `file` before its change, which is `open_text` or is read, and after it, with the edits between them.
///
/// # Errors
///
/// Returns that the file cannot be read or is too large, or that the change is for another text.
fn texts_of(
    file: &FileToChange,
    open_text: Option<TextSnapshot>,
    detection: EncodingDetection,
) -> Result<(TextSnapshot, TextSnapshot, ReversibleEdits), String> {
    let before = match open_text {
        Some(text) => text,
        None => read_closed_file(file.path(), detection)
            .map(|read| TextSnapshot::new(&read.text, TextVersion::default()))
            .map_err(|reason| format!("{} {reason}", name_of(file.path())))?,
    };
    if !file.expected().is(&before) {
        return Err(format!("{} has another text now", name_of(file.path())));
    }
    let edits = file.edits_in(&before).map_err(|error| error.to_string())?;
    let after = apply_edits(&before.to_text(), edits.edits()).map_err(|error| error.to_string())?;
    Ok((before, TextSnapshot::new(&after, TextVersion::default()), edits))
}

/// Returns the changed lines of `comparison` with one line around them, at most `room` lines, and how many more there would be.
fn rows_of(comparison: &TextComparison, classifier: Option<&Arc<dyn Classifier>>, layout: ColumnLayout, room: usize) -> (Vec<PreviewRow>, usize) {
    let kept = kept_rows(comparison);
    let omitted = kept.len().saturating_sub(room);
    let shown = kept.get(..kept.len().min(room)).unwrap_or_default();
    let lines: Vec<(usize, Option<ComparedSide>, LineIndex, String)> = shown.iter().filter_map(|row| line_of(comparison, *row)).collect();
    let indentation = common_indentation(lines.iter().map(|(.., text)| text.as_str()));
    let spans_of = |side| classifier.map_or_else(Vec::new, |known| known.start_document().classify(comparison.text(side), None).spans);
    let has_removed = lines.iter().any(|(_, side, ..)| *side == Some(ComparedSide::Left));
    let removed_spans = if has_removed { spans_of(ComparedSide::Left) } else { Vec::new() };
    let other_spans = spans_of(ComparedSide::Right);
    let mut rows = Vec::with_capacity(lines.len());
    let mut next_row = 0;
    for (row, changed_side, line, text) in &lines {
        if *row != next_row {
            rows.push(PreviewRow::Gap);
        }
        next_row = row.saturating_add(1);
        let side = changed_side.unwrap_or(ComparedSide::Right);
        let spans = if side == ComparedSide::Left { &removed_spans } else { &other_spans };
        let in_line = spans_in_line(spans, comparison.text(side), *line);
        let words = if changed_side.is_some() { comparison.changed_words(side, *line) } else { Vec::new() };
        rows.push(PreviewRow::Code(PreviewLine::new(*changed_side, text, indentation, layout, (&in_line, &words))));
    }
    if next_row < comparison.joined_row_count() && !rows.is_empty() {
        rows.push(PreviewRow::Gap);
    }
    (rows, omitted)
}

/// Returns the numbers of the rows of the joined texts that are changed or beside a changed one, in order.
fn kept_rows(comparison: &TextComparison) -> Vec<usize> {
    let row_count = comparison.joined_row_count();
    let mut kept: Vec<usize> = Vec::new();
    for index in 0..comparison.difference_count() {
        let Some(difference) = comparison.difference(index) else { break };
        let first_changed = [(ComparedSide::Left, &difference.left_lines), (ComparedSide::Right, &difference.right_lines)]
            .into_iter()
            .filter(|(_, lines)| lines.start < lines.end)
            .find_map(|(side, lines)| comparison.joined_row_of(side, lines.start));
        let Some(first) = first_changed else { continue };
        let line_count = |lines: &Range<LineIndex>| lines.end.get().saturating_sub(lines.start.get());
        let changed_count = line_count(&difference.left_lines).saturating_add(line_count(&difference.right_lines));
        let end = first.saturating_add(changed_count).saturating_add(1).min(row_count);
        let start = first.saturating_sub(1).max(kept.last().map_or(0, |last| last.saturating_add(1)));
        kept.extend(start..end);
    }
    kept
}

/// Returns the row `row` of the joined texts with the side of a changed line, its number in the text that it is taken from, and its text without a line break.
fn line_of(comparison: &TextComparison, row: usize) -> Option<(usize, Option<ComparedSide>, LineIndex, String)> {
    let found = comparison.joined_row(row)?;
    let (side, line) = found.right.map(|line| (ComparedSide::Right, line)).or_else(|| found.left.map(|line| (ComparedSide::Left, line)))?;
    let text = comparison.text(side).line_text(line)?.trim_end_matches(['\r', '\n']).to_owned();
    Some((row, (!found.is_equal).then_some(side), line, text))
}

/// Returns those of `spans`, which are in order, that are in `line` of `text`, counted from the beginning of the line.
fn spans_in_line(spans: &[ClassifiedSpan], text: &TextSnapshot, line: LineIndex) -> Vec<ClassifiedBytes> {
    let Some((start, end)) = text.line_start(line).zip(text.line_end(line)) else { return Vec::new() };
    let first = spans.partition_point(|span| span.range.end <= start);
    let in_line = spans.get(first..).unwrap_or_default().iter().take_while(|span| span.range.start < end);
    let from_start = |offset: ByteOffset| offset.clamp(start, end).get().saturating_sub(start.get());
    in_line.map(|span| (from_start(span.range.start)..from_start(span.range.end), span.classification)).collect()
}

#[cfg(test)]
#[path = "../tests/unit/quick_action_preview.rs"]
mod tests;
