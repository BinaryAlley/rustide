//! The [`FakeStructureProvider`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{ArgumentPlace, BraceStructureProvider, DeclaredName, NamedValue, NamedValueRoot, StructureProvider, StructureRegion};

/// The words that begin a declaration for [`FakeStructureProvider`].
const DECLARING_WORDS: [&str; 2] = ["class ", "void "];

/// What begins a comment for [`FakeStructureProvider`].
const COMMENT_MARK: &str = "//";

/// A [`StructureProvider`] that finds the regions by the braces, takes every line that begins with `class` or `void` for the beginning of a declaration of
/// the word behind it, every line that ends with `;`, `{` or `}` for a place at which a program can pause, and everything from the first `//` of a line to its
/// end for a comment, wherever that stands. Every word is a value, with the words and dots before it: that of a member of the object when it begins with `_`,
/// and else that of a variable. Every comma between the brackets of a call ends an argument, unless it is in further round brackets, and arguments have no
/// names.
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
            let length = text
                .chars()
                .skip(text.get(..name).map_or(0, |before| before.chars().count()))
                .take_while(|character| character.is_alphanumeric() || *character == '_');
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

    fn named_value(&self, snapshot: &TextSnapshot, position: ByteOffset, _statement: ByteOffset) -> Option<NamedValue> {
        let line = snapshot.line_of(position);
        let start = snapshot.line_start(line)?.get();
        let text = snapshot.line_text(line)?;
        let (before, behind) = text.split_at_checked(position.get().saturating_sub(start))?;
        let is_in_word = |character: char| character.is_alphanumeric() || character == '_';
        let first = before.trim_end_matches(|character| is_in_word(character) || character == '.').len();
        let end = text.len().saturating_sub(behind.trim_start_matches(is_in_word).len());
        let names: Vec<String> = text.get(first..end)?.split('.').map(str::to_owned).collect();
        let root = if names.first()?.starts_with('_') { NamedValueRoot::Member } else { NamedValueRoot::Variable };
        let at = |offset: usize| ByteOffset::new(start.saturating_add(offset));
        names.iter().all(|name| !name.is_empty()).then(|| NamedValue { range: at(first)..at(end), names, root })
    }

    fn expression_at(&self, snapshot: &TextSnapshot, position: ByteOffset) -> Option<Range<ByteOffset>> {
        self.named_value(snapshot, position, position).map(|value| value.range)
    }

    fn argument_place(&self, snapshot: &TextSnapshot, open: ByteOffset, caret: ByteOffset) -> Option<ArgumentPlace> {
        if caret <= open {
            return None;
        }
        let mut characters = snapshot.chars_after(open);
        let closing = match characters.next()? {
            '(' => ')',
            '[' => ']',
            '<' => '>',
            _ => return None,
        };
        let mut offset = open.get().saturating_add(1);
        let (mut nested, mut commas, mut index, mut has_text) = (0_usize, 0_usize, None, false);
        for character in characters {
            if index.is_none() && offset >= caret.get() {
                index = Some(commas);
            }
            match character {
                '(' => nested = nested.saturating_add(1),
                ')' if nested > 0 => nested = nested.saturating_sub(1),
                ',' if nested == 0 => commas = commas.saturating_add(1),
                _ if character == closing || matches!(character, ';' | '}') => break,
                _ => {}
            }
            has_text |= !character.is_whitespace();
            offset = offset.saturating_add(character.len_utf8());
        }
        let index = index.or_else(|| (offset >= caret.get() && caret > open).then_some(commas))?;
        let count = if has_text { commas.saturating_add(1) } else { 0 };
        Some(ArgumentPlace { index, names: vec![None; count] })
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
