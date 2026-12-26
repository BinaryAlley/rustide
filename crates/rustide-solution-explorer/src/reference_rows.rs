//! The [`ReferenceRows`] type.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_platform::is_same_path;
use rustide_user_interface::ListRows;

use crate::{
    reference_change::circle_text,
    reference_facts::{ProjectFact, ReferenceFacts},
};

/// A project of the solution other than the one whose references are changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OtherProject {
    /// Its name.
    pub(crate) name: String,
    /// The full path of its project file.
    pub(crate) path: PathBuf,
}

/// Why the check of a project cannot be turned over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BlockedReason {
    /// A reference to it would close a circle, on the way through these projects, from it to the one whose references are changed (REFS-009).
    Circle(Vec<PathBuf>),
    /// It is referenced, but not by the project file itself, as this sentence says (REFS-021).
    NamedElsewhere(String),
}

impl BlockedReason {
    /// Returns the sentence, in which a project on the way is named only when `may_be_named` says so (REFS-052).
    pub(crate) fn text(&self, may_be_named: impl Fn(&Path) -> bool) -> String {
        match self {
            Self::Circle(way) => circle_text(way, may_be_named),
            Self::NamedElsewhere(sentence) => sentence.clone(),
        }
    }
}

/// The rows of the dialog for references: the other projects of the solution by name, each with its check, and without those that a search left out (REFS-003
/// to REFS-005). The key of a row is the place of its project among all of them.
///
/// A clone shares everything, however many projects there are.
#[derive(Debug, Clone, Default)]
pub(crate) struct ReferenceRows {
    /// All other projects.
    projects: Arc<[OtherProject]>,
    /// What is known about each of them.
    facts: Arc<[ProjectFact]>,
    /// The checks that the user has chosen.
    choices: Arc<BTreeMap<usize, bool>>,
    /// The keys of the rows, in their order.
    shown: Arc<[usize]>,
}

impl ReferenceRows {
    /// Creates the rows of what `facts` says, with no search and no choice.
    pub(crate) fn new(facts: &ReferenceFacts) -> Self {
        let (projects, known) = (Arc::clone(&facts.projects), Arc::clone(&facts.known));
        let mut rows = Self { projects, facts: known, choices: Arc::default(), shown: Arc::default() };
        rows.search("");
        rows
    }

    /// Takes over what `facts` says now, and keeps what the user has chosen and only the rows with `search_text`.
    pub(crate) fn follow(&mut self, facts: &ReferenceFacts, search_text: &str) {
        if self.projects != facts.projects {
            let place_now =
                |old: usize| facts.projects.iter().position(|project| self.projects.get(old).is_some_and(|before| is_same_path(&project.path, &before.path)));
            self.choices = Arc::new(self.choices.iter().filter_map(|(key, choice)| Some((place_now(*key)?, *choice))).collect());
            self.projects = Arc::clone(&facts.projects);
        }
        self.facts = Arc::clone(&facts.known);
        self.search(search_text);
    }

    /// Leaves only the rows with `text` in the name of their project, in any letter case.
    pub(crate) fn search(&mut self, text: &str) {
        let searched = text.trim().to_lowercase();
        let is_shown = |project: &OtherProject, fact: &ProjectFact| fact.can_be_listed() && project.name.to_lowercase().contains(&searched);
        let all = self.projects.iter().zip(self.facts.iter()).enumerate();
        self.shown = all.filter(|(_, (project, fact))| is_shown(project, fact)).map(|(key, _)| key).collect();
    }

    /// Returns the key of the project file at `path`, also when a search left its row out.
    pub(crate) fn find(&self, path: &Path) -> Option<usize> {
        self.projects.iter().position(|project| is_same_path(&project.path, path)).filter(|key| self.facts.get(*key).is_some_and(ProjectFact::can_be_listed))
    }

    /// Returns the project of the row `key`.
    pub(crate) fn project(&self, key: usize) -> Option<&OtherProject> {
        self.projects.get(key)
    }

    /// Returns the projects of all rows, also of those that a search left out.
    pub(crate) fn listed(&self) -> impl Iterator<Item = &OtherProject> {
        self.projects.iter().zip(self.facts.iter()).filter(|(_, fact)| fact.can_be_listed()).map(|(project, _)| project)
    }

    /// Returns whether the project of the row `key` is checked.
    pub(crate) fn is_checked(&self, key: usize) -> bool {
        self.choices.get(&key).copied().unwrap_or_else(|| self.is_referenced(key))
    }

    /// Returns why the check of the row `key` cannot be turned over, if that is so.
    pub(crate) fn blocked(&self, key: usize) -> Option<&BlockedReason> {
        self.facts.get(key)?.blocked.as_ref()
    }

    /// Turns the check of the row `key` over.
    pub(crate) fn toggle(&mut self, key: usize) {
        let is_checked = !self.is_checked(key);
        Arc::make_mut(&mut self.choices).insert(key, is_checked);
    }

    /// Returns the project files whose check the user has set, or taken away, unlike it is in the project.
    pub(crate) fn changed(&self, is_checked: bool) -> Vec<PathBuf> {
        let changed = self.choices.iter().filter(|(key, choice)| **choice == is_checked && self.is_referenced(**key) != is_checked);
        changed.filter_map(|(key, _)| self.project(*key)).map(|project| project.path.clone()).collect()
    }

    /// Returns whether the project of the row `key` is referenced already.
    fn is_referenced(&self, key: usize) -> bool {
        self.facts.get(key).is_some_and(|fact| fact.is_referenced)
    }
}

impl ListRows for ReferenceRows {
    type Key = usize;

    fn row_count(&self) -> usize {
        self.shown.len()
    }

    fn key_at(&self, position: usize) -> Option<usize> {
        self.shown.get(position).copied()
    }

    fn position(&self, key: usize) -> Option<usize> {
        self.shown.binary_search(&key).ok()
    }
}

#[cfg(test)]
#[path = "../tests/unit/reference_rows.rs"]
mod tests;
