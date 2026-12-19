//! The [`GitVersion`] type.

use std::fmt;

/// The version of a Git program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GitVersion {
    /// The first number.
    major: u32,
    /// The second number.
    minor: u32,
    /// The third number, or 0 where a version has none.
    patch: u32,
}

impl GitVersion {
    /// The oldest version Rustide works with, from March 2021. It is the first that returns absolute paths on request, whatever is asked for.
    pub const MINIMUM: Self = Self { major: 2, minor: 31, patch: 0 };

    /// Returns the version that `text` names, which is what `git version` prints, or `None` when it names none.
    pub fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.strip_prefix("git version ")?.split_whitespace().next()?.split('.');
        let major = leading_number(numbers.next()?)?;
        let minor = leading_number(numbers.next()?)?;
        let patch = numbers.next().and_then(leading_number).unwrap_or(0);
        Some(Self { major, minor, patch })
    }
}

impl fmt::Display for GitVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Returns the number that `text` begins with, such as 0 for `0-rc1`.
fn leading_number(text: &str) -> Option<u32> {
    text.split(|character: char| !character.is_ascii_digit()).next()?.parse().ok()
}

#[cfg(test)]
#[path = "../tests/unit/git_version.rs"]
mod tests;
