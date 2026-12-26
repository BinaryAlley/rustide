//! The [`KindFilters`] and [`KindFilter`] types.

use serde::{Deserialize, Serialize};

use crate::{kind_row::KindRow, usual_kind::language_text};

/// What the three filters are set to, each to a value or to none, which leaves out nothing. They are remembered (NEWPROJ-019).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct KindFilters {
    /// The language.
    language: Option<String>,
    /// The platform.
    platform: Option<String>,
    /// The type of project.
    project_type: Option<String>,
}

impl KindFilters {
    /// Creates filters that leave out nothing.
    pub(crate) const fn none() -> Self {
        Self { language: None, platform: None, project_type: None }
    }

    /// Returns what `filter` is set to.
    pub(crate) fn value(&self, filter: KindFilter) -> Option<&str> {
        match filter {
            KindFilter::Language => self.language.as_deref(),
            KindFilter::Platform => self.platform.as_deref(),
            KindFilter::ProjectType => self.project_type.as_deref(),
        }
    }

    /// Sets `filter` to `value`.
    pub(crate) fn set(&mut self, filter: KindFilter, value: Option<String>) {
        let place = match filter {
            KindFilter::Language => &mut self.language,
            KindFilter::Platform => &mut self.platform,
            KindFilter::ProjectType => &mut self.project_type,
        };
        *place = value;
    }

    /// Returns whether no filter leaves `row` out.
    pub(crate) fn lets_through(&self, row: &KindRow) -> bool {
        KindFilter::ALL.into_iter().all(|filter| self.value(filter).is_none_or(|value| filter.values_of(row).contains(&value)))
    }
}

/// One of the three filters over the list of the kinds (NEWPROJ-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KindFilter {
    /// By the language.
    Language,
    /// By where the projects run.
    Platform,
    /// By the types of project that the author of the kind names.
    ProjectType,
}

impl KindFilter {
    /// All of them, from left to right.
    pub(crate) const ALL: [Self; 3] = [Self::Language, Self::Platform, Self::ProjectType];

    /// Returns what commands and states call it.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::Platform => "platform",
            Self::ProjectType => "projectType",
        }
    }

    /// Returns the filter that commands call `word`, if there is one.
    pub(crate) fn of_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|filter| filter.word() == word)
    }

    /// Returns its first row, which leaves out nothing.
    pub(crate) const fn all_text(self) -> &'static str {
        match self {
            Self::Language => "All languages",
            Self::Platform => "All platforms",
            Self::ProjectType => "All project types",
        }
    }

    /// Returns how `value`, one of its values, is written (NEWPROJ-118).
    pub(crate) const fn text_of(self, value: &str) -> &str {
        match self {
            Self::Language => language_text(value),
            Self::Platform | Self::ProjectType => value,
        }
    }

    /// Returns what `row` has of what it filters by.
    pub(crate) fn values_of(self, row: &KindRow) -> Vec<&str> {
        match self {
            Self::Language => row.kind.language.as_deref().into_iter().collect(),
            Self::Platform => row.platforms.to_vec(),
            Self::ProjectType => row.kind.labels.iter().map(String::as_str).collect(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/kind_filters.rs"]
mod tests;
