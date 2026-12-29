//! The [`SearchFilter`] type.

/// What the search is limited to, when it is (GOTOALL-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchFilter {
    /// The names of files.
    Files,
    /// The names of types.
    Types,
    /// The names of members.
    Members,
    /// Lines of text.
    Text,
    /// The files that were open last (GOTOALL-024).
    RecentFiles,
    /// The names of types and of members (GOTOALL-025).
    Symbols,
}

impl SearchFilter {
    /// Every filter.
    pub(crate) const ALL: [Self; 6] = [Self::Files, Self::Types, Self::Members, Self::Text, Self::RecentFiles, Self::Symbols];
    /// The filters that have a button, in the order of the buttons (GOTOALL-006, GOTOALL-026).
    pub(crate) const WITH_BUTTON: [Self; 4] = [Self::Files, Self::Types, Self::Members, Self::Text];

    /// Returns what stands at the start of the text while the filter is on.
    pub(crate) const fn prefix(self) -> &'static str {
        match self {
            Self::Files => "f:",
            Self::Types => "t:",
            Self::Members => "m:",
            Self::Text => "x:",
            Self::RecentFiles => "r:",
            Self::Symbols => "s:",
        }
    }

    /// Returns the name in commands, settings and state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Types => "types",
            Self::Members => "members",
            Self::Text => "text",
            Self::RecentFiles => "recent-files",
            Self::Symbols => "symbols",
        }
    }

    /// Returns the filter with this name.
    ///
    /// # Errors
    ///
    /// Returns which names there are.
    pub(crate) fn from_name(name: &str) -> Result<Self, String> {
        let found = Self::ALL.into_iter().find(|filter| filter.name() == name);
        found.ok_or_else(|| format!("filter must be files, types, members, text, recent-files or symbols, not \"{name}\"."))
    }

    /// Returns the icon of the button.
    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::Files => "file",
            Self::Types => "completion-class",
            Self::Members => "completion-method",
            Self::Text => "text-line",
            Self::RecentFiles => "recent-file",
            Self::Symbols => "completion-class",
        }
    }

    /// Returns what the middle of the box says while the filter is on and nothing is typed (GOTOALL-005).
    pub(crate) const fn hint(self) -> &'static str {
        match self {
            Self::Files => "Type a part of a file's name, or a name and a line such as program:20.",
            Self::Types => "Type a part of the name of a class, an interface, a structure, an enum or a delegate.",
            Self::Members => "Type a part of the name of a method, a property, a field or an event.",
            Self::Text => "Type a text to find the lines that contain it.",
            Self::RecentFiles => "The files that you open are listed here, the last one first.",
            Self::Symbols => "Type a part of the name of a type or of one of its members.",
        }
    }
}
