//! The [`TableChoices`] type: what the user has chosen for the table of classes, and what that consists of.

use std::collections::HashMap;

use rustide_user_interface::{ColumnSorting, SortDirection};

use crate::{class_names::NamespaceDisplay, coverage_columns::NAME, coverage_results::CoverageNumbers};

/// What grouping by namespace is called, before the number of its level.
const NAMESPACE_PREFIX: &str = "namespace-";

/// How the classes are grouped (COVERAGE-054).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum CoverageGrouping {
    /// One group with all of them.
    All,
    /// A group for each assembly.
    #[default]
    Assembly,
    /// In the group of each assembly one for each namespace, cut to so many parts.
    Namespace(usize),
}

impl CoverageGrouping {
    /// Returns the steps for classes whose longest namespace has `deepest` parts, in the order of the list.
    pub(crate) fn steps(deepest: usize) -> impl Iterator<Item = Self> {
        [Self::All, Self::Assembly].into_iter().chain((1..=deepest).map(Self::Namespace))
    }

    /// Returns what commands and states call it.
    pub(crate) fn name(self) -> String {
        match self {
            Self::All => "none".to_owned(),
            Self::Assembly => "assembly".to_owned(),
            Self::Namespace(level) => format!("{NAMESPACE_PREFIX}{level}"),
        }
    }

    /// Returns the grouping that [`Self::name`] calls `name`, if there is one.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "none" => Some(Self::All),
            "assembly" => Some(Self::Assembly),
            _ => name.strip_prefix(NAMESPACE_PREFIX)?.parse().ok().filter(|level| *level > 0).map(Self::Namespace),
        }
    }

    /// Returns what the list shows for it.
    pub(crate) fn label(self) -> String {
        match self {
            Self::All => "No grouping".to_owned(),
            Self::Assembly => "By assembly".to_owned(),
            Self::Namespace(level) => format!("By namespace, level {level}"),
        }
    }
}

/// What names a group: its assembly, which is empty for the group with everything, and its namespace if it stands for one.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct GroupName {
    /// The assembly.
    pub(crate) assembly: String,
    /// The namespace, cut as the grouping says. It is empty for the classes outside of every namespace.
    pub(crate) namespace: Option<String>,
}

/// Which groups are folded. They are known by their names, so this outlives a run (COVERAGE-054).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Folding {
    /// Whether all are, after the user has folded or unfolded them all.
    all: Option<bool>,
    /// Those that the user has folded or unfolded one by one since.
    chosen: HashMap<GroupName, bool>,
}

impl Folding {
    /// Returns whether the group `name` is folded. `at_first` says it for one that nobody has touched.
    pub(crate) fn is_folded(&self, name: &GroupName, at_first: bool) -> bool {
        self.chosen.get(name).copied().or(self.all).unwrap_or(at_first)
    }

    /// Folds the group `name`, or unfolds it.
    pub(crate) fn set(&mut self, name: GroupName, is_folded: bool) {
        self.chosen.insert(name, is_folded);
    }

    /// Folds or unfolds all groups, also those that come later.
    pub(crate) fn set_all(&mut self, is_folded: bool) {
        *self = Self { all: Some(is_folded), chosen: HashMap::new() };
    }
}

/// Which classes the table leaves out (COVERAGE-058).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct HiddenKinds {
    /// Those without a line that can run.
    pub(crate) not_coverable: bool,
    /// Those of which nothing ran.
    pub(crate) uncovered: bool,
    /// Those of which everything ran.
    pub(crate) fully_covered: bool,
}

impl HiddenKinds {
    /// Returns whether a class with `numbers` is left out.
    pub(crate) const fn hide(self, numbers: CoverageNumbers) -> bool {
        if numbers.coverable_lines == 0 {
            return self.not_coverable;
        }
        let is_full = numbers.covered_lines >= numbers.coverable_lines && numbers.covered_branches >= numbers.branches;
        (self.uncovered && numbers.covered_lines == 0) || (self.fully_covered && is_full)
    }
}

/// Everything that decides which rows the table of classes has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TableChoices {
    /// How the classes are grouped.
    pub(crate) grouping: CoverageGrouping,
    /// The text that the names of the classes have in them, whatever the capitals. It is as it was typed.
    pub(crate) filter: String,
    /// The column that the rows are sorted by, and how.
    pub(crate) sorting: ColumnSorting,
    /// Which classes are left out.
    pub(crate) hidden: HiddenKinds,
    /// How much of the namespace stands before the name of a class.
    pub(crate) names: NamespaceDisplay,
    /// Which groups are folded.
    pub(crate) folding: Folding,
}

impl Default for TableChoices {
    fn default() -> Self {
        Self {
            grouping: CoverageGrouping::default(),
            filter: String::new(),
            sorting: ColumnSorting { column: NAME, direction: SortDirection::Up },
            hidden: HiddenKinds::default(),
            names: NamespaceDisplay::Always,
            folding: Folding::default(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/table_choices.rs"]
mod tests;
