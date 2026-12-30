//! The [`ReferenceHints`] type.

use std::{mem, sync::Arc};

use rustide_language::{CallingMethod, ReferenceCount};
use rustide_text::{Bias, ByteOffset, LineIndex, TextBuffer, TextSnapshot, TextVersion};

use crate::{DeclaredName, ReferenceHint};

/// The hints of a text, one for each line in which declarations begin (specs/editor/reference-hints.md).
///
/// An edit looks only at the hints inside what it changed; those behind it are moved along by adding a number to them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReferenceHints {
    /// The hints, in the order of the text.
    hints: Vec<ReferenceHint>,
    /// The version of the text they are for.
    version: TextVersion,
    /// The number of lines of that text.
    line_count: usize,
}

impl ReferenceHints {
    /// Creates the hints of the declarations `names` of `snapshot`, ordered by where they begin. Nothing is counted yet.
    pub fn new(names: Vec<DeclaredName>, snapshot: &TextSnapshot) -> Self {
        let with_line = |declaration: DeclaredName| {
            let line = snapshot.line_of(declaration.start);
            ReferenceHint { declaration, line, count: None, counted_at: None, callers: Arc::default(), callers_found_at: None }
        };
        let mut hints: Vec<ReferenceHint> = names.into_iter().map(with_line).collect();
        hints.dedup_by_key(|hint| hint.line);
        Self { hints, version: snapshot.version(), line_count: snapshot.line_count() }
    }

    /// Returns all hints, in the order of the text.
    pub fn all(&self) -> &[ReferenceHint] {
        &self.hints
    }

    /// Returns the hint above `line`, if it has one.
    pub fn at_line(&self, line: LineIndex) -> Option<&ReferenceHint> {
        let index = self.hints.binary_search_by_key(&line, |hint| hint.line).ok()?;
        self.hints.get(index)
    }

    /// Returns the version of the text they are for.
    pub(crate) const fn version(&self) -> TextVersion {
        self.version
    }

    /// Moves the hints from version `from` to the current version of `buffer`, with their counts. Hints whose declaration was deleted go.
    pub(crate) fn map_forward(&mut self, buffer: &TextBuffer, from: TextVersion) {
        let snapshot = buffer.snapshot();
        let (old_line_count, line_count) = (self.line_count, snapshot.line_count());
        self.version = snapshot.version();
        self.line_count = line_count;
        let Ok(change) = buffer.changed_since(from) else {
            self.hints.clear();
            return;
        };
        let Some(change) = change else { return };
        let first = self.hints.partition_point(|hint| hint.declaration.name.end < change.start);
        let behind = self.hints.partition_point(|hint| hint.declaration.start < change.old_end).max(first);
        let is_same_length = change.new_end == change.old_end && line_count == old_line_count;
        if !is_same_length {
            let moved = |offset: ByteOffset| ByteOffset::new(offset.get().saturating_add(change.new_end.get()).saturating_sub(change.old_end.get()));
            for hint in self.hints.iter_mut().skip(behind) {
                let DeclaredName { start, name } = &hint.declaration;
                hint.declaration = DeclaredName { start: moved(*start), name: moved(name.start)..moved(name.end) };
                hint.line = LineIndex::new(hint.line.get().saturating_add(line_count).saturating_sub(old_line_count));
            }
        }
        let map = |offset: ByteOffset, bias: Bias| buffer.map_offset(offset, from, bias).unwrap_or(offset);
        let mapped = |hint: &ReferenceHint| {
            let DeclaredName { start, name } = &hint.declaration;
            let start = map(*start, Bias::Right);
            let name = map(name.start, Bias::Right)..map(name.end, Bias::Left);
            let line = snapshot.line_of(start);
            (name.start < name.end).then_some(ReferenceHint { declaration: DeclaredName { start, name }, line, ..hint.clone() })
        };
        let changed: Vec<ReferenceHint> = self.hints.get(first..behind).unwrap_or_default().iter().filter_map(mapped).collect();
        self.hints.splice(first..behind, changed);
        self.hints.dedup_by_key(|hint| hint.line);
    }

    /// Takes over the counts and the callers of the same declarations of the same text in `earlier`.
    pub(crate) fn keep_counts_of(&mut self, earlier: &Self) {
        let mut known = earlier.hints.iter().peekable();
        for hint in &mut self.hints {
            let name = hint.declaration.name.start;
            while known.next_if(|other| other.declaration.name.start < name).is_some() {}
            if let Some(same) = known.next_if(|other| other.declaration.name.start == name) {
                let declaration = mem::replace(&mut hint.declaration, same.declaration.clone());
                *hint = ReferenceHint { declaration, line: hint.line, ..same.clone() };
            }
        }
    }

    /// Notes that the declaration with the name at `name` was counted in the state `counted_at` of the code: `count` is the new count, or `None` when there is
    /// none, so that the last one stays. What nothing uses has no callers.
    pub(crate) fn set_count(&mut self, name: ByteOffset, count: Option<ReferenceCount>, counted_at: u64) {
        if let Some(hint) = self.hint_of_name(name) {
            hint.count = count.or(hint.count);
            hint.counted_at = Some(counted_at);
            if hint.count.is_some_and(|known| known.count == 0) {
                hint.callers = Arc::default();
            }
        }
    }

    /// Notes that the callers of the declaration with the name at `name` were looked for in the state `found_at`: `callers` are the new ones, or `None` when
    /// that failed, so that the last ones stay.
    pub(crate) fn set_callers(&mut self, name: ByteOffset, callers: Option<Arc<[CallingMethod]>>, found_at: u64) {
        if let Some(hint) = self.hint_of_name(name) {
            if let Some(found) = callers {
                hint.callers = found;
            }
            hint.callers_found_at = Some(found_at);
        }
    }

    /// Takes over that the declaration with the name at `name` is used `count` times, when it was only known that there are more than were counted
    /// (REFHINT-055). It counts as counted when it was, so the next count still comes. Returns whether that changed the hint.
    pub(crate) fn complete_count(&mut self, name: ByteOffset, count: u32) -> bool {
        let hint = self.hint_of_name(name);
        let Some(known) = hint.and_then(|hint| hint.count.as_mut()).filter(|known| known.has_more) else { return false };
        *known = ReferenceCount { count, has_more: false };
        true
    }

    /// Returns the hint of the declaration with the name at `name`.
    fn hint_of_name(&mut self, name: ByteOffset) -> Option<&mut ReferenceHint> {
        let index = self.hints.binary_search_by_key(&name, |hint| hint.declaration.name.start).ok()?;
        self.hints.get_mut(index)
    }
}

#[cfg(test)]
#[path = "../tests/unit/reference_hints.rs"]
mod tests;
