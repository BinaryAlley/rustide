//! The [`FakeStructureProvider`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{BraceStructureProvider, DeclaredName, StructureProvider, StructureRegion};

/// The words that begin a declaration for [`FakeStructureProvider`].
const DECLARING_WORDS: [&str; 2] = ["class ", "void "];

/// What begins a comment for [`FakeStructureProvider`].
const COMMENT_MARK: &str = "//";

/// A [`StructureProvider`] that finds the regions by the braces, takes every line that begins with `class` or `void` for the beginning of a declaration of
/// the word behind it, every line that ends with `;`, `{` or `}` for a place at which a program can pause, and everything from the first `//` of a line to its
/// end for a comment, wherever that stands.
#[derive(Debug, Clone, Copy, Default)]
pub struct FakeStructureProvider;

impl StructureProvider for FakeStructureProvider {
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        BraceStructureProvider.regions(snapshot)
    }

    fn declared_names(&self, snapshot: &TextSnapshot) -> Vec<DeclaredName> {
        let mut names = Vec::new();
        for line in (0..snapshot.line_count()).map(LineIndex::new) {
            let text = snapshot.line_text(line).unwrap_or_default();
            let start = text.len().saturating_sub(text.trim_start().len());
            let Some(word) = DECLARING_WORDS.into_iter().find(|word| text.trim_start().starts_with(word)) else { continue };
            let name = start.saturating_add(word.len());
            let length = text.chars().skip(text.get(..name).map_or(0, |before| before.chars().count())).take_while(|character| character.is_alphanumeric());
            let end = name.saturating_add(length.map(char::len_utf8).sum());
            let at = |offset: usize| ByteOffset::new(snapshot.line_start(line).unwrap_or_default().get().saturating_add(offset));
            names.push(DeclaredName { start: at(start), name: at(name)..at(end) });
        }
        names
    }

    fn knows_pause_places(&self) -> bool {
        true
    }

    fn pause_places(&self, snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
        let mut places = Vec::new();
        for line in (0..snapshot.line_count()).map(LineIndex::new) {
            let text = snapshot.line_text(line).unwrap_or_default();
            let said = text.trim();
            if said.ends_with([';', '{', '}']) {
                let indentation = text.len().saturating_sub(text.trim_start().len());
                let start = snapshot.line_start(line).unwrap_or_default().get().saturating_add(indentation);
                places.push(ByteOffset::new(start)..ByteOffset::new(start.saturating_add(said.len())));
            }
        }
        Some(places)
    }

    fn comment_lines(&self, snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
        let mut lines = Vec::new();
        for line in (0..snapshot.line_count()).map(LineIndex::new) {
            let text = snapshot.line_text(line).unwrap_or_default();
            let Some((before, comment)) = text.split_once(COMMENT_MARK) else { continue };
            let said = comment.trim();
            if said.is_empty() {
                continue;
            }
            let in_line = before.len().saturating_add(COMMENT_MARK.len()).saturating_add(comment.len().saturating_sub(comment.trim_start().len()));
            let start = snapshot.line_start(line).unwrap_or_default().get().saturating_add(in_line);
            lines.push(ByteOffset::new(start)..ByteOffset::new(start.saturating_add(said.len())));
        }
        Some(lines)
    }
}
