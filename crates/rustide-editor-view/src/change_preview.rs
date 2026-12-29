//! The [`PreviewedFile`] type: a file as a change of several files would make it, with the places that change, for the dialog Preview Changes (QUICKACT-011).

use std::{
    borrow::Cow,
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use rustide_platform::PathDestination;
use rustide_text::{ByteOffset, ComparedSide, EncodingDetection, LineEnding, LineIndex, TextComparison, TextDifference, TextEncoding, TextSnapshot};
use rustide_user_interface::FileAccess;
use rustide_workspace::TextFile;

use crate::{
    ReadyText,
    quick_action_preview::{ChangedTexts, FileToPreview, change_texts, compare_files, name_of},
};

/// How many characters of a line its row in the tree has at most. More do not fit on a screen.
const MOST_CHARACTERS: usize = 1_000;

/// What the row of a place says that has no text.
const EMPTY_LINES: &str = "(empty lines)";

/// A file as a change would make it.
#[derive(Debug, Clone)]
pub(crate) struct PreviewedFile {
    /// Its path.
    path: PathBuf,
    /// Where the path leads, which decides whether an agent may see the text (QUICKACT-030).
    destination: PathDestination,
    /// The whole text after the change.
    text: ReadyText,
    /// Where the text changes, from the top. There is at least one.
    places: Vec<PreviewedPlace>,
    /// The path that the file gets, and where that leads, when it is renamed with the change (RENAME-021).
    renamed_to: Option<(PathBuf, PathDestination)>,
}

/// A file that a list of edits changes, with the lines on which these are (RENAME-038).
#[derive(Debug)]
pub(crate) struct EditedFile {
    /// Which of the files that were handed over it is.
    pub(crate) index: usize,
    /// The file, with one place for each line.
    pub(crate) previewed: PreviewedFile,
    /// How many of its edits are on the line of each place. The edits are in the order of the places.
    pub(crate) edit_counts: Vec<usize>,
}

/// Lines that follow each other and are changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreviewedPlace {
    /// What its row says: its first line with text, or that of the lines that go away when no text comes in their place.
    pub(crate) label: String,
    /// The lines in the new text; empty where lines only go away.
    pub(crate) lines: Range<LineIndex>,
    /// Where the caret goes.
    pub(crate) start: ByteOffset,
    /// What is marked in the new text, line by line without the indentation.
    pub(crate) marks: Vec<Range<ByteOffset>>,
}

impl PreviewedFile {
    /// Works out what `files` would be after their change, without those that stay as they are. A file that is not open is read as `detection` says. This reads
    /// the disk and compares whole texts, so it belongs on a background thread. Returns `None` when `is_stopped` is set before it is done.
    ///
    /// # Errors
    ///
    /// Returns why the changes cannot be shown, such as a file that has another text than the one they are for.
    pub(crate) fn try_new_all(files: Vec<FileToPreview>, detection: EncodingDetection, is_stopped: &AtomicBool) -> Result<Option<Vec<Self>>, String> {
        let mut previewed = Vec::new();
        let is_done = compare_files(files, detection, is_stopped, |compared| {
            let places = places_of(&compared.comparison);
            if !places.is_empty() {
                let text = ready_text(compared.comparison.text(ComparedSide::Right));
                previewed.push(Self { path: compared.path, destination: compared.destination, text, places, renamed_to: None });
            }
        })?;
        Ok(is_done.then_some(previewed))
    }

    /// Does what [`Self::try_new_all`] does with one place for each line of the old text on which an edit begins, so that each can be left out alone.
    ///
    /// # Errors
    ///
    /// Returns the same.
    pub(crate) fn try_new_by_line(files: Vec<FileToPreview>, detection: EncodingDetection, is_stopped: &AtomicBool) -> Result<Option<Vec<EditedFile>>, String> {
        let mut edited = Vec::new();
        let is_done = change_texts(files, detection, |changed| {
            let (places, edit_counts) = places_by_line(&changed);
            let ChangedTexts { index, path, destination, after, .. } = changed;
            edited.push(EditedFile { index, previewed: Self { path, destination, text: ready_text(&after), places, renamed_to: None }, edit_counts });
            !is_stopped.load(Ordering::Relaxed)
        })?;
        Ok(is_done.then_some(edited))
    }

    /// Returns the file as one that also gets the path `new_path`, which leads to `destination`.
    pub(crate) fn renamed_to(self, new_path: PathBuf, destination: PathDestination) -> Self {
        Self { renamed_to: Some((new_path, destination)), ..self }
    }

    /// Returns the path that the file gets, if it is renamed.
    pub(crate) fn new_path(&self) -> Option<&Path> {
        self.renamed_to.as_ref().map(|(path, _)| path.as_path())
    }

    /// Returns its path.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns its name.
    pub(crate) fn name(&self) -> String {
        name_of(&self.path)
    }

    /// Returns where its path leads.
    pub(crate) const fn destination(&self) -> &PathDestination {
        &self.destination
    }

    /// Returns its text after the change.
    pub(crate) const fn text(&self) -> &ReadyText {
        &self.text
    }

    /// Returns where the text changes, from the top.
    pub(crate) fn places(&self) -> &[PreviewedPlace] {
        &self.places
    }

    /// Returns whether whoever has `access` may see it.
    pub(crate) fn is_told(&self, access: &FileAccess) -> bool {
        let new = self.renamed_to.iter().map(|(path, destination)| (path, destination));
        [(&self.path, &self.destination)].into_iter().chain(new).all(|(path, destination)| access.check_told_file(path, Some(destination)).is_ok())
    }
}

/// Returns `text` as an editor takes it.
fn ready_text(text: &TextSnapshot) -> ReadyText {
    let text = text.to_text();
    let line_ending = LineEnding::detect(&text);
    TextFile { text, encoding: TextEncoding::Utf8, line_ending }.into()
}

/// Returns the places that change in `comparison`, one for each difference. It takes lines as equal that only end in another way, so when there is no other
/// difference, those lines are the changed ones.
fn places_of(comparison: &TextComparison) -> Vec<PreviewedPlace> {
    if comparison.difference_count() == 0 {
        return lines_with_other_ends(comparison).into_iter().map(|lines| place_at(comparison.text(ComparedSide::Right), lines, || None)).collect();
    }
    (0..comparison.difference_count()).map_while(|index| comparison.difference(index)).map(|difference| place_of(comparison, difference)).collect()
}

/// Returns the places of the edits of `changed`, one for each line of the old text on which one begins, and how many begin on each.
fn places_by_line(changed: &ChangedTexts) -> (Vec<PreviewedPlace>, Vec<usize>) {
    let after = &changed.after;
    let mut lines: Vec<(LineIndex, Range<ByteOffset>, usize)> = Vec::new();
    // What takes an edit back is about the place that the edit has in the new text.
    for (edit, inverse) in changed.edits.edits().iter().zip(changed.edits.inverse()) {
        let line = changed.before.line_of(edit.range.start);
        match lines.last_mut().filter(|(last, ..)| *last == line) {
            Some((_, range, count)) => {
                range.end = inverse.range.end;
                *count = count.saturating_add(1);
            }
            None => lines.push((line, inverse.range.clone(), 1)),
        }
    }
    let place = |range: &Range<ByteOffset>| {
        let end = LineIndex::new(after.line_of(range.end).get().saturating_add(1));
        place_at(after, after.line_of(range.start)..end, || None)
    };
    lines.iter().map(|(_, range, count)| (place(range), *count)).unzip()
}

/// Returns the lines that end in another way in the new text of `comparison`, which has the same lines as the old one. Those that follow each other are
/// together.
fn lines_with_other_ends(comparison: &TextComparison) -> Vec<Range<LineIndex>> {
    let (before, after) = (comparison.text(ComparedSide::Left), comparison.text(ComparedSide::Right));
    let mut found: Vec<Range<LineIndex>> = Vec::new();
    for line in (0..after.line_count()).map(LineIndex::new).filter(|line| line_end_of(before, *line) != line_end_of(after, *line)) {
        let next = LineIndex::new(line.get().saturating_add(1));
        match found.last_mut().filter(|last| last.end == line) {
            Some(last) => last.end = next,
            None => found.push(line..next),
        }
    }
    found
}

/// Returns the characters that end `line` of `text`, none for the last one.
fn line_end_of(text: &TextSnapshot, line: LineIndex) -> Option<Cow<'_, str>> {
    let next = text.line_start(LineIndex::new(line.get().saturating_add(1)))?;
    text.text_in(text.line_end(line)?..next).ok()
}

/// Returns `difference` of `comparison` as a place in the new text.
fn place_of(comparison: &TextComparison, difference: TextDifference) -> PreviewedPlace {
    let TextDifference { left_lines, right_lines, .. } = difference;
    place_at(comparison.text(ComparedSide::Right), right_lines, || first_text(comparison.text(ComparedSide::Left), &left_lines))
}

/// Returns the place of `lines` in `after`, the new text. When they have no text, its row says what `removed_text` returns.
fn place_at(after: &TextSnapshot, lines: Range<LineIndex>, removed_text: impl FnOnce() -> Option<String>) -> PreviewedPlace {
    let marks: Vec<Range<ByteOffset>> = numbers_of(&lines).filter_map(|line| text_range(after, line)).collect();
    let first_line = lines.start.min(after.last_line());
    let start = marks.first().map(|mark| mark.start).or_else(|| after.line_start(first_line)).unwrap_or_default();
    let label = first_text(after, &lines).or_else(removed_text);
    PreviewedPlace { label: label.unwrap_or_else(|| EMPTY_LINES.to_owned()), lines, start, marks }
}

/// Returns the lines of `lines`.
fn numbers_of(lines: &Range<LineIndex>) -> impl Iterator<Item = LineIndex> + use<> {
    (lines.start.get()..lines.end.get()).map(LineIndex::new)
}

/// Returns where `line` of `text` has its text, from the first character that is no space to its end, or `None` when there is none.
fn text_range(text: &TextSnapshot, line: LineIndex) -> Option<Range<ByteOffset>> {
    let content = text.line_text(line)?;
    let indentation = content.len().saturating_sub(content.trim_start().len());
    let (start, end) = (text.line_start(line)?, text.line_end(line)?);
    let start = ByteOffset::new(start.get().saturating_add(indentation));
    (start < end).then_some(start..end)
}

/// Returns the first line with text among `lines` of `text`, without its indentation and not longer than a row may be, or `None` when
/// all are empty.
fn first_text(text: &TextSnapshot, lines: &Range<LineIndex>) -> Option<String> {
    let first = numbers_of(lines).filter_map(|line| text.line_text(line)).find(|line| !line.trim().is_empty());
    first.map(|line| line.trim().chars().take(MOST_CHARACTERS).collect())
}

#[cfg(test)]
#[path = "../tests/unit/change_preview.rs"]
mod tests;
