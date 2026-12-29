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
}

impl SearchFilter {
    /// Every filter, in the order of the buttons.
    pub(crate) const ALL: [Self; 4] = [Self::Files, Self::Types, Self::Members, Self::Text];

    /// Returns what stands at the start of the text while the filter is on.
    pub(crate) const fn prefix(self) -> &'static str {
        match self {
            Self::Files => "f:",
            Self::Types => "t:",
            Self::Members => "m:",
            Self::Text => "x:",
        }
    }

    /// Returns the name in commands, settings and state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Types => "types",
            Self::Members => "members",
            Self::Text => "text",
        }
    }

    /// Returns the filter with this name.
    ///
    /// # Errors
    ///
    /// Returns which names there are.
    pub(crate) fn from_name(name: &str) -> Result<Self, String> {
        Self::ALL.into_iter().find(|filter| filter.name() == name).ok_or_else(|| format!("filter must be files, types, members or text, not \"{name}\"."))
    }

    /// Returns the icon of the button.
    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::Files => "file",
            Self::Types => "completion-class",
            Self::Members => "completion-method",
            Self::Text => "text-line",
        }
    }

    /// Returns what the middle of the box says while the filter is on and nothing is typed (GOTOALL-005).
    pub(crate) const fn hint(self) -> &'static str {
        match self {
            Self::Files => "Type a part of a file's name, or a name and a line such as program:20.",
            Self::Types => "Type a part of the name of a class, an interface, a structure, an enum or a delegate.",
            Self::Members => "Type a part of the name of a method, a property, a field or an event.",
            Self::Text => "Type a text to find the lines that contain it.",
        }
    }
}
