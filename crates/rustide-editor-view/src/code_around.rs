//! The [`CodeAround`] type: the lines around a place in a file, for the box that shows them (FINDREF-011).

use std::{ops::Range, sync::Arc};

use gpui::{HighlightStyle, SharedString, StyledText, combine_highlights};
use rustide_language::DescriptionPart;
use rustide_syntax::{Classification, Classifier};
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};
use rustide_theme::Theme;
use rustide_user_interface::to_color;
use rustide_workspace::SourcePosition;

/// How many lines show before and after the one with the place.
const LINES_AROUND: usize = 3;

/// The most characters of a line that show. More do not fit on a screen.
const MOST_CHARACTERS: usize = 400;

/// A line of code with its colors.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CodeLine {
    /// The text, without the indentation that all lines have in common.
    text: String,
    /// The classified pieces of the text.
    classifications: Vec<(Range<usize>, Classification)>,
    /// The name that was found, in the line that has it.
    name: Option<Range<usize>>,
}

/// The line of a place in a file and up to three lines before and after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodeAround {
    /// The lines, from the first on.
    lines: Vec<CodeLine>,
}

impl CodeAround {
    /// Returns the lines around `name` in `snapshot`, colored by `classifier`, or `None` when the text has no such place. The line itself has the colors of
    /// `code_parts` when these are its text, because they know more of it. The whole text is looked at, so this is work for the background.
    pub(crate) fn new(
        snapshot: &TextSnapshot,
        classifier: Option<&Arc<dyn Classifier>>,
        name: &Range<SourcePosition>,
        code_parts: &[DescriptionPart],
    ) -> Option<Self> {
        let middle = usize::try_from(name.start.line).ok()?.checked_sub(1)?;
        if middle >= snapshot.line_count() {
            return None;
        }
        let last = middle.saturating_add(LINES_AROUND).min(snapshot.line_count().saturating_sub(1));
        let shown: Vec<(usize, String)> = (middle.saturating_sub(LINES_AROUND)..=last)
            .filter_map(|line| Some((line, snapshot.line_text(LineIndex::new(line))?.trim_end_matches(['\r', '\n']).to_owned())))
            .collect();
        let indentation = common_indentation(shown.iter().map(|(_, text)| text.as_str()));
        let spans = classifier.map_or_else(Vec::new, |known| known.start_document().classify(snapshot, None).spans);
        let lines = shown.into_iter().filter_map(|(line, text)| {
            let start = snapshot.line_start(LineIndex::new(line))?.get().saturating_add(indentation);
            let cut = text.get(indentation..).unwrap_or_default();
            let end = cut.char_indices().nth(MOST_CHARACTERS).map_or(cut.len(), |(offset, _)| offset);
            let visible = cut.get(..end).unwrap_or_default().to_owned();
            let in_line = |offset: ByteOffset| offset.get().saturating_sub(start).min(visible.len());
            let classifications = if line == middle && !code_parts.is_empty() && visible.trim() == joined(code_parts).trim() {
                parts_at(code_parts, visible.len().saturating_sub(visible.trim_start().len()))
            } else {
                let pieces = spans.iter().map(|span| (in_line(span.range.start)..in_line(span.range.end), span.classification));
                pieces.filter(|(range, _)| !range.is_empty()).collect()
            };
            let marked = (line == middle).then(|| {
                let start_in_line = byte_of_column(&text, name.start.column).saturating_sub(indentation).min(visible.len());
                let end_column = if name.end.line == name.start.line { name.end.column } else { None };
                let end_in_line = end_column.map_or(visible.len(), |column| byte_of_column(&text, Some(column)).saturating_sub(indentation).min(visible.len()));
                start_in_line..end_in_line.max(start_in_line)
            });
            Some(CodeLine { text: visible, classifications, name: marked })
        });
        Some(Self { lines: lines.collect() })
    }

    /// Returns the texts of the lines.
    pub(crate) fn texts(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(|line| line.text.as_str())
    }

    /// Returns the lines to draw with the colors of `theme`, the name marked.
    pub(crate) fn styled_lines(&self, theme: &Theme) -> Vec<StyledText> {
        let fill = HighlightStyle { background_color: Some(to_color(theme.colors.found_name_fill)), ..HighlightStyle::default() };
        let styled = |line: &CodeLine| {
            let colors = line.classifications.iter().filter_map(|(range, classification)| {
                let style = theme.classification_styles.style_for(classification.name())?;
                Some((range.clone(), HighlightStyle { color: Some(to_color(style.color)), ..HighlightStyle::default() }))
            });
            let marks = line.name.iter().filter(|name| !name.is_empty()).map(|name| (name.clone(), fill));
            StyledText::new(SharedString::from(line.text.clone())).with_highlights(combine_highlights(colors, marks))
        };
        self.lines.iter().map(styled).collect()
    }
}

/// Returns the texts of `parts`, joined.
fn joined(parts: &[DescriptionPart]) -> String {
    parts.iter().map(|part| part.text.as_str()).collect()
}

/// Returns where the classified ones of `parts` are in a line in which they begin at `start`.
fn parts_at(parts: &[DescriptionPart], start: usize) -> Vec<(Range<usize>, Classification)> {
    let mut end = start;
    let mut classified = Vec::new();
    for part in parts {
        let begin = end;
        end = begin.saturating_add(part.text.len());
        if let Some(classification) = part.classification {
            classified.push((begin..end, classification));
        }
    }
    classified
}

/// Returns how many bytes of white space all of `lines` begin with, whereby lines with nothing else do not count.
pub(crate) fn common_indentation<'line>(lines: impl Iterator<Item = &'line str>) -> usize {
    let mut common: Option<&str> = None;
    for line in lines.filter(|line| !line.trim().is_empty()) {
        let own = line.get(..line.len().saturating_sub(line.trim_start().len())).unwrap_or_default();
        common = Some(common.map_or(own, |known| {
            let shared = known.char_indices().zip(own.chars()).take_while(|((_, first), second)| first == second);
            let length = shared.last().map_or(0, |((offset, character), _)| offset.saturating_add(character.len_utf8()));
            known.get(..length).unwrap_or_default()
        }));
    }
    common.map_or(0, str::len)
}

/// Returns the offset of the column `column` of `text`, which is counted from 1 in UTF-16 code units, or its beginning without a column.
fn byte_of_column(text: &str, column: Option<u32>) -> usize {
    let wanted = column.and_then(|counted| usize::try_from(counted).ok()).unwrap_or(1).saturating_sub(1);
    let mut units = 0_usize;
    for (offset, character) in text.char_indices() {
        if units >= wanted {
            return offset;
        }
        units = units.saturating_add(character.len_utf16());
    }
    text.len()
}

#[cfg(test)]
#[path = "../tests/unit/code_around.rs"]
mod tests;
