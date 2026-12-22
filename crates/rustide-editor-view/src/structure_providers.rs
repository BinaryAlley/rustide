//! The [`StructureProviders`] type.

use std::{fmt, path::Path, sync::Arc};

use gpui::App;
use rustide_editor::StructureProvider;

use crate::language_support::registered_structure_providers;

/// The structure providers of the registered languages at one moment, for a feature that reads what the languages find in many files on a background thread,
/// as the Task List does with the comments (TASKLIST-010).
///
/// The feature takes them once on the user interface thread, which costs a step for each registered language, and asks for each file where it works. A
/// language that registers later is in the next ones taken.
#[derive(Clone, Default)]
pub struct StructureProviders(Vec<LanguageStructure>);

/// The structure provider of a registered language.
#[derive(Clone)]
pub(crate) struct LanguageStructure {
    /// Returns whether the language serves the file at a path.
    pub(crate) can_handle: fn(&Path) -> bool,
    /// What finds the language's structure in a text.
    pub(crate) provider: Arc<dyn StructureProvider>,
}

impl StructureProviders {
    /// Returns the providers of the languages that are registered now.
    pub fn now(app: &App) -> Self {
        Self(registered_structure_providers(app))
    }

    /// Returns the provider for the file at `path`: the last registered one that serves it, as the editor takes it.
    pub fn of(&self, path: &Path) -> Option<&Arc<dyn StructureProvider>> {
        self.0.iter().rev().find(|language| (language.can_handle)(path)).map(|language| &language.provider)
    }
}

impl fmt::Debug for StructureProviders {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StructureProviders").field("count", &self.0.len()).finish()
    }
}

#[cfg(test)]
#[path = "../tests/unit/structure_providers.rs"]
mod tests;
