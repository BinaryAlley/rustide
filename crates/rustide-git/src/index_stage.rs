//! The [`IndexStage`] type.

/// A version of a file that Git's index has: the staged one, or one of those of a file in conflict (COMPARE-071, COMPARE-076).
///
/// Whatever reads the version of a file in a commit reads one of these when it is given [`IndexStage::name`] in place of the commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IndexStage {
    /// What the next commit will hold.
    Staged,
    /// The version that both sides of a conflict come from.
    Common,
    /// The version of what is checked out while Git merges, which it calls "ours".
    Ours,
    /// The version of what is merged into that, which Git calls "theirs".
    Theirs,
}

impl IndexStage {
    /// Every stage.
    const ALL: [Self; 4] = [Self::Staged, Self::Common, Self::Ours, Self::Theirs];

    /// Returns the name that stands where the id of a commit does. No commit is called like that.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Staged => ":0",
            Self::Common => ":1",
            Self::Ours => ":2",
            Self::Theirs => ":3",
        }
    }

    /// Returns the stage that `name` stands for, or `None` when that is a commit.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|stage| stage.name() == name)
    }
}

#[cfg(test)]
#[path = "../tests/unit/index_stage.rs"]
mod tests;
