//! The [`DropEffect`] type.

/// What a drop does with the files and folders that are dragged (FILEOP-152).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropEffect {
    /// They go to the target and are not where they were any more.
    Move,
    /// They stay where they are, and the target gets copies.
    Copy,
    /// They stay where they are, and the target links to them.
    Link,
}

impl DropEffect {
    /// Returns its name in the state of a drag.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Copy => "copy",
            Self::Link => "link",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/drop_effect.rs"]
mod tests;
