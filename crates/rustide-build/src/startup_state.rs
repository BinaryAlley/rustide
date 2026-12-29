//! The [`StartupState`] type.

use std::path::{Path, PathBuf};

use rustide_workspace::{LaunchProfileKey, StartupChoice};

/// What is started of the open solution, beside its single startup project (REFS-041, REFS-058).
#[derive(Debug, Default)]
pub(crate) struct StartupState {
    /// Which of the ways to say what is started is on.
    pub choice: StartupChoice,
    /// Whether it was chosen since the solution was opened, so that a remembered one that arrives later does not replace it.
    pub is_chosen: bool,
    /// The launch profile that was chosen last.
    pub last_profile: Option<LaunchProfileKey>,
    /// The number of the change that makes a launch profile, which is chosen once it is there (REFS-043).
    pub awaited: Option<u64>,
    /// The project of the item that was selected last in the tree of the solution.
    pub selected_project: Option<PathBuf>,
}

impl StartupState {
    /// Makes `choice` what is started, and returns whether it was not before.
    pub(crate) fn choose(&mut self, choice: StartupChoice) -> bool {
        self.is_chosen = true;
        self.awaited = None;
        let is_new = self.choice != choice;
        self.set(choice);
        is_new
    }

    /// Takes the `choice` that was remembered for the solution.
    pub(crate) fn take_remembered(&mut self, choice: StartupChoice) {
        self.set(choice);
    }

    /// Returns the project that the selection in the tree makes the startup project, if it does.
    pub(crate) fn followed_project(&self) -> Option<&Path> {
        match self.choice {
            StartupChoice::CurrentSelection => self.selected_project.as_deref(),
            StartupChoice::Single | StartupChoice::Profile(_) => None,
        }
    }

    /// Keeps `choice`.
    fn set(&mut self, choice: StartupChoice) {
        if let StartupChoice::Profile(key) = &choice {
            self.last_profile = Some(key.clone());
        }
        self.choice = choice;
    }
}
