//! The [`EntrySources`] type.

/// Which sources the Error List shows entries of (DIAG-055).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EntrySources {
    /// Those of builds and those found while typing. What both found is shown once, and what the compiler said in a build gives way to what it says now
    /// (DIAG-052, DIAG-053).
    #[default]
    BuildAndLive,
    /// Those of builds only, all of them.
    BuildOnly,
    /// Those found while typing only.
    LiveOnly,
}

impl EntrySources {
    /// All of them, in the order that the list of them has.
    pub const ALL: [Self; 3] = [Self::BuildAndLive, Self::BuildOnly, Self::LiveOnly];

    /// Returns what it is called, as people and agents choose it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::BuildAndLive => "Build + Live Analysis",
            Self::BuildOnly => "Build Only",
            Self::LiveOnly => "Live Analysis Only",
        }
    }

    /// Returns the one that is called `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sources| sources.name() == name)
    }

    /// Returns whether entries of builds are shown.
    pub(crate) const fn has_build(self) -> bool {
        matches!(self, Self::BuildAndLive | Self::BuildOnly)
    }

    /// Returns whether entries found while typing are shown.
    pub(crate) const fn has_live(self) -> bool {
        matches!(self, Self::BuildAndLive | Self::LiveOnly)
    }
}

#[cfg(test)]
#[path = "../tests/unit/entry_sources.rs"]
mod tests;
