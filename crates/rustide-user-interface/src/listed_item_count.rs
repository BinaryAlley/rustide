//! The [`RecentSolutionCount`] type.

/// How many solutions the menu with the recent ones shows: 1 to 24 (RECENTSLN-003, OPTENV-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub(crate) struct RecentSolutionCount(u8);

impl RecentSolutionCount {
    /// What holds until the user chooses something.
    pub(crate) const DEFAULT: Self = Self(10);

    /// Returns the number.
    pub(crate) fn get(self) -> usize {
        self.0.into()
    }
}

impl From<RecentSolutionCount> for u8 {
    fn from(count: RecentSolutionCount) -> Self {
        count.0
    }
}

impl TryFrom<u8> for RecentSolutionCount {
    type Error = String;

    fn try_from(count: u8) -> Result<Self, Self::Error> {
        if (1..=24).contains(&count) { Ok(Self(count)) } else { Err(format!("{count} is not from 1 to 24")) }
    }
}
