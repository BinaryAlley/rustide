//! The [`ChosenPart`] type.

use gpui::{App, BorrowAppContext as _, Global};

/// Which part of the current document is searched (FINDFILES-010, FINDFILES-087). Rustide does not keep it over a restart, so it is no setting: the selection
/// of another day means nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ChosenPart {
    /// All of it.
    #[default]
    EntireDocument,
    /// What is selected.
    CurrentSelection,
    /// The block around the caret (QUICKFIND-038).
    CurrentBlock,
}

/// The part that the user chose last.
#[derive(Debug, Default)]
pub(crate) struct LastChosenPart(ChosenPart);

impl Global for LastChosenPart {}

impl ChosenPart {
    /// Every part, in the order in which the window shows them.
    pub(crate) const ALL: [Self; 3] = [Self::EntireDocument, Self::CurrentSelection, Self::CurrentBlock];

    /// Returns the part that commands call `name`.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn from_name(name: &str) -> Result<Self, String> {
        let known = Self::ALL.into_iter().find(|part| part.name() == name);
        known.ok_or_else(|| format!("documentPart must be {}, not \"{name}\".", Self::ALL.map(Self::name).join(", ")))
    }

    /// Returns what commands and states call the part.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::EntireDocument => "entire-document",
            Self::CurrentSelection => "current-selection",
            Self::CurrentBlock => "current-block",
        }
    }

    /// Returns what the window calls the part. The name of a block stands behind it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::EntireDocument => "Entire document",
            Self::CurrentSelection => "Current selection",
            Self::CurrentBlock => "Current block",
        }
    }

    /// Returns the part that the user chose last.
    pub(crate) fn chosen_last(app: &App) -> Self {
        app.try_global::<LastChosenPart>().map_or_else(Self::default, |last| last.0)
    }

    /// Keeps the part as the user's last choice.
    pub(crate) fn keep(self, app: &mut App) {
        app.default_global::<LastChosenPart>();
        app.update_global::<LastChosenPart, _>(|last, _| last.0 = self);
    }
}
