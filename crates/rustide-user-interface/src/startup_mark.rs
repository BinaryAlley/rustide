//! The [`StartupMark`] type.

use std::path::PathBuf;

use gpui::{App, Global};

/// What the tree of the solution shows in bold, because Start starts it (REFS-030, REFS-045).
///
/// Its contract: the feature that starts projects says what it is whenever that changes ([`Self::set`]); the window with the tree of the solution observes it.
/// Without such a feature nothing is bold.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum StartupMark {
    /// Nothing, because there is nothing to start.
    #[default]
    Nothing,
    /// The project with this project file.
    Project(PathBuf),
    /// The solution, because several of its projects are started together.
    Solution,
}

impl Global for StartupMark {}

impl StartupMark {
    /// Returns what is shown in bold now.
    pub fn now(app: &App) -> &Self {
        app.try_global::<Self>().unwrap_or(&Self::Nothing)
    }

    /// Says that `mark` is shown in bold, telling the observers only when that changes something.
    pub fn set(app: &mut App, mark: Self) {
        if *Self::now(app) != mark {
            app.set_global(mark);
        }
    }
}
