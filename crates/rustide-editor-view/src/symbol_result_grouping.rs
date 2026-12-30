//! The [`SymbolResultGrouping`] type and the settings that remember it (FINDREF-017, FINDREF-021).

use rustide_user_interface::Setting;

/// What the headings of a level of groups name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum GroupLevel {
    /// The project that the place is in.
    Project,
    /// The definition that the place uses.
    Definition,
    /// The file that the place is in (REFHINT-054).
    File,
}

/// The groups that the places of a results window stand in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SymbolResultGrouping {
    /// The definitions of each project below it.
    #[default]
    ProjectThenDefinition,
    /// The definitions.
    DefinitionOnly,
    /// The projects that use each definition below it.
    DefinitionThenProject,
    /// None: all places stand below each other.
    NoGrouping,
    /// The projects.
    ProjectOnly,
    /// The files, for the list of references of a declaration alone (REFHINT-054): no setting and no choice has it.
    #[serde(skip)]
    ByFile,
}

/// How the results of Find All References are grouped (FINDREF-021).
pub(crate) const REFERENCES_GROUPING: Setting<SymbolResultGrouping> = Setting {
    name: "references.grouping",
    default: SymbolResultGrouping::ProjectThenDefinition,
    description: "The groups that the results of Find All References stand in: project-then-definition, definition-only, definition-then-project, no-grouping or project-only.",
};

/// How the results of Go To Implementation are grouped (FINDREF-021).
pub(crate) const IMPLEMENTATIONS_GROUPING: Setting<SymbolResultGrouping> = Setting {
    name: "implementations.grouping",
    default: SymbolResultGrouping::ProjectOnly,
    description: "The groups that the results of Go To Implementation stand in: no-grouping or project-only.",
};

/// The rows of the box Group by in their order. Those without a grouping are not implemented yet.
pub(crate) const GROUPING_CHOICES: [(&str, Option<SymbolResultGrouping>); 11] = [
    ("Project then Definition", Some(SymbolResultGrouping::ProjectThenDefinition)),
    ("Definition only", Some(SymbolResultGrouping::DefinitionOnly)),
    ("Definition then Project", Some(SymbolResultGrouping::DefinitionThenProject)),
    ("Path then Definition", None),
    ("Definition", None),
    ("Project then Path", None),
    ("Project then Containing Type", None),
    ("Project", None),
    ("Containing Type then Containing Member", None),
    ("No Grouping", Some(SymbolResultGrouping::NoGrouping)),
    ("Project only", Some(SymbolResultGrouping::ProjectOnly)),
];

impl SymbolResultGrouping {
    /// Every grouping that can be chosen.
    pub(crate) const ALL: [Self; 5] = [Self::ProjectThenDefinition, Self::DefinitionOnly, Self::DefinitionThenProject, Self::NoGrouping, Self::ProjectOnly];

    /// Returns the grouping that commands and the state call `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|grouping| grouping.name() == name)
    }

    /// Returns what commands and the state call the grouping.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::ProjectThenDefinition => "project-then-definition",
            Self::DefinitionOnly => "definition-only",
            Self::DefinitionThenProject => "definition-then-project",
            Self::NoGrouping => "no-grouping",
            Self::ProjectOnly => "project-only",
            Self::ByFile => "by-file",
        }
    }

    /// Returns what the box Group by calls the grouping.
    pub(crate) fn label(self) -> &'static str {
        GROUPING_CHOICES.into_iter().find(|(_, grouping)| *grouping == Some(self)).map_or("", |(label, _)| label)
    }

    /// Returns the levels of the groups, from the outermost on.
    pub(crate) const fn levels(self) -> &'static [GroupLevel] {
        match self {
            Self::ProjectThenDefinition => &[GroupLevel::Project, GroupLevel::Definition],
            Self::DefinitionOnly => &[GroupLevel::Definition],
            Self::DefinitionThenProject => &[GroupLevel::Definition, GroupLevel::Project],
            Self::NoGrouping => &[],
            Self::ProjectOnly => &[GroupLevel::Project],
            Self::ByFile => &[GroupLevel::File],
        }
    }

    /// Returns whether the places can be grouped so that do not say which definition they use, as those of Go To Implementation.
    pub(crate) fn is_without_definitions(self) -> bool {
        !self.levels().contains(&GroupLevel::Definition)
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbol_result_grouping.rs"]
mod tests;
