//! The [`ProjectContents`] type.

use std::{mem, ops::Deref, sync::Arc};

use rustide_host_protocol::{EvaluatedProject, ItemPattern, ProjectItem};

use crate::ProjectItems;

/// What a loaded project consists of: what was evaluated, with the items that were added since. It reads like the evaluation, but for the type of the items.
///
/// A clone shares everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectContents {
    /// The files and folders the project shows.
    pub items: ProjectItems,
    /// Everything else that was evaluated. Its own list of items is empty: they are in [`Self::items`].
    pub evaluation: Arc<EvaluatedProject>,
}

impl ProjectContents {
    /// Creates the contents of a project from its evaluation. No item is copied.
    pub(crate) fn new(mut evaluation: EvaluatedProject) -> Self {
        let items = ProjectItems::new(mem::take(&mut evaluation.items));
        Self { items, evaluation: Arc::new(evaluation) }
    }

    /// Returns the contents with `items` in place of those that it has.
    pub(crate) fn with_all_items(&self, items: Vec<ProjectItem>) -> Self {
        Self { items: ProjectItems::new(items), evaluation: Arc::clone(&self.evaluation) }
    }

    /// Returns the contents with `project_references` in place of the references that it has.
    pub(crate) fn with_project_references(&self, project_references: Vec<String>) -> Self {
        let evaluation = EvaluatedProject { project_references, ..EvaluatedProject::clone(&self.evaluation) };
        Self { items: self.items.clone(), evaluation: Arc::new(evaluation) }
    }

    /// Returns the contents with `item_patterns` in place of the patterns that it has.
    pub(crate) fn with_item_patterns(&self, item_patterns: Vec<ItemPattern>) -> Self {
        let evaluation = EvaluatedProject { item_patterns, ..EvaluatedProject::clone(&self.evaluation) };
        Self { items: self.items.clone(), evaluation: Arc::new(evaluation) }
    }

    /// Returns the contents with the items `added` as well.
    pub(crate) fn with_items(&self, added: Vec<ProjectItem>) -> Self {
        Self { items: self.items.with(added), evaluation: Arc::clone(&self.evaluation) }
    }
}

impl Deref for ProjectContents {
    type Target = EvaluatedProject;

    fn deref(&self) -> &EvaluatedProject {
        &self.evaluation
    }
}
