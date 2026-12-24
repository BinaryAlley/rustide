//! The [`ListedItemCount`] type.

/// How many rows a menu has at most for things that there can be many of, such as recent solutions or open documents: 1 to 24 (RECENTSLN-003, OPTENV-020,
/// OPTENV-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub(crate) struct ListedItemCount(u8);

impl ListedItemCount {
    /// What holds until the user chooses something.
    pub(crate) const DEFAULT: Self = Self(10);

    /// Returns the number.
    pub(crate) fn get(self) -> usize {
        self.0.into()
    }
}

impl From<ListedItemCount> for u8 {
    fn from(count: ListedItemCount) -> Self {
        count.0
    }
}

impl TryFrom<u8> for ListedItemCount {
    type Error = String;

    fn try_from(count: u8) -> Result<Self, Self::Error> {
        if (1..=24).contains(&count) { Ok(Self(count)) } else { Err(format!("{count} is not from 1 to 24")) }
    }
}
