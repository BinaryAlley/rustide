//! The [`SearchScope`] type.

/// Where the search looks (GOTOALL-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SearchScope {
    /// In the whole solution.
    EntireSolution,
    /// In the project of the active document.
    CurrentProject,
    /// In the active document.
    CurrentDocument,
}

impl SearchScope {
    /// Every scope, in the order of the menu.
    pub(crate) const ALL: [Self; 3] = [Self::EntireSolution, Self::CurrentProject, Self::CurrentDocument];

    /// Returns the name in commands, settings and state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::EntireSolution => "entire-solution",
            Self::CurrentProject => "current-project",
            Self::CurrentDocument => "current-document",
        }
    }

    /// Returns the scope with this name.
    ///
    /// # Errors
    ///
    /// Returns which names there are.
    pub(crate) fn from_name(name: &str) -> Result<Self, String> {
        let known = Self::ALL.into_iter().find(|scope| scope.name() == name);
        known.ok_or_else(|| format!("scope must be entire-solution, current-project or current-document, not \"{name}\"."))
    }

    /// Returns the row of the menu.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::EntireSolution => "Entire solution",
            Self::CurrentProject => "Current project",
            Self::CurrentDocument => "Current document",
        }
    }

    /// Returns the icon of the button.
    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::EntireSolution => "solution",
            Self::CurrentProject => "csharp-project",
            Self::CurrentDocument => "file",
        }
    }
}
