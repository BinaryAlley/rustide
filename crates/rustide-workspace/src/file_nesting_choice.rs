//! The [`FileNestingChoice`] and [`FileNestingSet`] types.

use std::path::Path;

use crate::file_nesting::NestingRules;

/// Whether related files nest under each other in a solution's tree, and by which set of rules (SENEST-005). The set stays chosen while nesting is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileNestingChoice {
    /// Whether nesting is on.
    pub is_on: bool,
    /// The set.
    pub set: FileNestingSet,
}

impl FileNestingChoice {
    /// Returns the rules by which files nest in `project`, whose file is at `project_path`, or `None` when no file nests at all, not even as the project
    /// itself says (SENEST-003, SENEST-005, SENEST-009).
    pub(crate) fn rules_for(self, project_path: &Path, is_web_project: bool) -> Option<NestingRules> {
        let is_container_project = project_path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("dcproj"));
        self.is_on.then_some(match self.set {
            FileNestingSet::Web => NestingRules::WebFiles,
            FileNestingSet::Default if is_web_project => NestingRules::WebFiles,
            FileNestingSet::Default if is_container_project => NestingRules::YamlFiles,
            FileNestingSet::Default => NestingRules::Nothing,
        })
    }
}

impl Default for FileNestingChoice {
    /// Returns what a solution starts with: nesting is on with the set Default (SENEST-010).
    fn default() -> Self {
        Self { is_on: true, set: FileNestingSet::Default }
    }
}

/// A set of nesting rules (SENEST-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileNestingSet {
    /// Each kind of project nests by the rules for it.
    Default,
    /// Every project nests what a web project nests with [`Self::Default`].
    Web,
}

impl FileNestingSet {
    /// Every set, in the order menus list them.
    pub const ALL: [Self; 2] = [Self::Default, Self::Web];

    /// Returns what the set is called in the window.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Web => "Web",
        }
    }

    /// Returns what commands call the set.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Web => "web",
        }
    }

    /// Returns the set that commands call `name`, if there is one.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|set| set.name() == name)
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_nesting_choice.rs"]
mod tests;
