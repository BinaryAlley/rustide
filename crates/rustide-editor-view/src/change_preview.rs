//! The [`PreviewedFile`] type: a file as a change of several files would make it, with the places that change, for the dialog Preview Changes (QUICKACT-011).

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use rustide_platform::PathDestination;
use rustide_text::{ByteOffset, ComparedSide, EncodingDetection, LineEnding, LineIndex, TextComparison, TextDifference, TextEncoding, TextSnapshot};
use rustide_user_interface::FileAccess;
use rustide_workspace::TextFile;

use crate::{
    ReadyText,
    quick_action_preview::{FileToPreview, compare_files, name_of},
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
                previewed.push(Self { path: compared.path, destination: compared.destination, text, places });
            }
        })?;
        Ok(is_done.then_some(previewed))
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
        access.check_told_file(&self.path, Some(&self.destination)).is_ok()
    }
}

/// Returns `text` as an editor takes it.
fn ready_text(text: &TextSnapshot) -> ReadyText {
    let text = text.to_text();
    let line_ending = LineEnding::detect(&text);
    TextFile { text, encoding: TextEncoding::Utf8, line_ending }.into()
}

/// Returns the places that change in `comparison`, one for each difference.
fn places_of(comparison: &TextComparison) -> Vec<PreviewedPlace> {
    (0..comparison.difference_count()).map_while(|index| comparison.difference(index)).map(|difference| place_of(comparison, difference)).collect()
}

/// Returns `difference` of `comparison` as a place in the new text.
fn place_of(comparison: &TextComparison, difference: TextDifference) -> PreviewedPlace {
    let after = comparison.text(ComparedSide::Right);
    let TextDifference { left_lines, right_lines, .. } = difference;
    let marks: Vec<Range<ByteOffset>> = numbers_of(&right_lines).filter_map(|line| text_range(after, line)).collect();
    let first_line = right_lines.start.min(after.last_line());
    let start = marks.first().map(|mark| mark.start).or_else(|| after.line_start(first_line)).unwrap_or_default();
    let label = first_text(after, &right_lines).or_else(|| first_text(comparison.text(ComparedSide::Left), &left_lines));
    PreviewedPlace { label: label.unwrap_or_else(|| EMPTY_LINES.to_owned()), lines: right_lines, start, marks }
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
