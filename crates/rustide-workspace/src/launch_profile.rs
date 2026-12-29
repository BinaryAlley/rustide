//! The [`LaunchProfile`] type and what it consists of.

use std::path::PathBuf;

/// How a launch profile starts one of its projects (REFS-043). A project that it does not start is not in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchAction {
    /// With the debugger.
    Start,
    /// Without the debugger.
    StartWithoutDebugging,
}

impl LaunchAction {
    /// Every action.
    const ALL: [Self; 2] = [Self::Start, Self::StartWithoutDebugging];

    /// Returns the word that stands for the action in a file (REFS-044).
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::StartWithoutDebugging => "StartWithoutDebugging",
        }
    }

    /// Returns the action that `word` stands for in a file, if it is one that Rustide knows.
    pub(crate) fn of_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.word() == word)
    }
}

/// One of the projects that a launch profile starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchProject {
    /// The absolute path of the project file, as the profile has it. Nobody has looked whether it exists or whether the solution has it.
    pub path: PathBuf,
    /// How it is started.
    pub action: LaunchAction,
}

/// What tells a launch profile from the others of its solution (REFS-063).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LaunchProfileKey {
    /// Its name.
    pub name: String,
    /// Whether it is in the file that is shared with others.
    pub is_shared: bool,
}

/// Several projects of a solution that are started together (REFS-042).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchProfile {
    /// Its name, and the file that it is in.
    pub key: LaunchProfileKey,
    /// Whether one before it in the same file has its name, so that nothing can choose or change it.
    pub is_duplicate: bool,
    /// The projects that it starts, in the order of starting.
    pub projects: Vec<LaunchProject>,
}
