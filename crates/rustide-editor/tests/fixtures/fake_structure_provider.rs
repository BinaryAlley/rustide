//! The [`FakeStructureProvider`] type.

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{BraceStructureProvider, DeclaredName, StructureProvider, StructureRegion};

/// The words that begin a declaration for [`FakeStructureProvider`].
const DECLARING_WORDS: [&str; 2] = ["class ", "void "];

/// A [`StructureProvider`] that finds the regions by the braces, and takes every line that begins with `class` or `void` for the beginning of a declaration of
/// the word behind it.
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
}
