//! The [`FindPage`] type.

/// The pages of the window "Find and Replace" (FINDFILES-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FindPage {
    /// The page for finding.
    #[default]
    Find,
    /// The page for replacing, which has more controls.
    Replace,
}

impl FindPage {
    /// Both pages, from left to right.
    pub(crate) const ALL: [Self; 2] = [Self::Find, Self::Replace];

    /// Returns the page that commands call `name`, or `None` when there is none.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.name() == name)
    }

    /// Returns what commands and states call the page.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Find => "find",
            Self::Replace => "replace",
        }
    }

    /// Returns what the window calls the page.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Find => "Find in Files",
            Self::Replace => "Replace in Files",
        }
    }
}
