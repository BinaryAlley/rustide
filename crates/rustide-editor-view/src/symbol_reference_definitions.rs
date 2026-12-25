//! The [`SymbolReferenceDefinitions`] type: the definitions whose uses a results window lists.

use std::{collections::BTreeMap, path::Path, sync::Arc};

use rustide_language::ReferenceDefinition;
use rustide_platform::is_same_path;
use rustide_workspace::{EditLog, SourcePosition};

/// A definition and the edits that its declaration follows.
#[derive(Debug, Clone)]
struct FollowedDefinition {
    /// The definition, with its declaration where it was before the edit [`Self::first_edit`].
    definition: ReferenceDefinition,
    /// The number of the first edit after that.
    first_edit: u64,
}

/// The definitions of a search by their numbers (FINDREF-007). A clone shares them.
#[derive(Debug, Clone, Default)]
pub(crate) struct SymbolReferenceDefinitions {
    /// The definitions.
    by_number: Arc<BTreeMap<u32, FollowedDefinition>>,
}

impl SymbolReferenceDefinitions {
    /// Adds `definitions`, which were told before the edit with the number `first_edit`.
    pub(crate) fn add(&mut self, definitions: Vec<ReferenceDefinition>, first_edit: u64) {
        if !definitions.is_empty() {
            let known = Arc::make_mut(&mut self.by_number);
            for definition in definitions {
                known.entry(definition.number).or_insert(FollowedDefinition { definition, first_edit });
            }
        }
    }

    /// Returns the definition with the number `number`.
    pub(crate) fn get(&self, number: u32) -> Option<&ReferenceDefinition> {
        self.by_number.get(&number).map(|followed| &followed.definition)
    }

    /// Returns the definitions in the order of their numbers.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &ReferenceDefinition> {
        self.by_number.values().map(|followed| &followed.definition)
    }

    /// Returns the file and the place of the declaration of the definition `number` after `edits`, or `None` for one of a library.
    pub(crate) fn declaration(&self, number: u32, edits: &EditLog) -> Option<(Arc<Path>, SourcePosition)> {
        let followed = self.by_number.get(&number)?;
        let declaration = followed.definition.declaration.as_ref()?;
        let place = SourcePosition { line: declaration.line, column: Some(declaration.column) };
        Some((Arc::clone(&declaration.path), edits.map(&declaration.path, place, followed.first_edit)))
    }

    /// Moves the declarations in the file at `path` to where they are before the edit with the number `end` in `edits`, so that the edits before it are not
    /// needed for them any more.
    pub(crate) fn move_to(&mut self, end: u64, path: &Path, edits: &EditLog) {
        for followed in Arc::make_mut(&mut self.by_number).values_mut().filter(|followed| followed.first_edit < end) {
            let first_edit = followed.first_edit;
            let Some(declaration) = followed.definition.declaration.as_mut().filter(|declaration| is_same_path(&declaration.path, path)) else { continue };
            let place = SourcePosition { line: declaration.line, column: Some(declaration.column) };
            let moved = edits.steps(path, first_edit..end).fold(place, |current, edit| edit.map(current));
            declaration.line = moved.line;
            declaration.column = moved.column.unwrap_or(declaration.column);
            followed.first_edit = end;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbol_reference_definitions.rs"]
mod tests;
