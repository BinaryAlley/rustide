//! The [`PathDialog`] type.

use std::path::{Path, PathBuf};

use futures_channel::oneshot;
use gpui::{App, Global, PathPromptOptions};

use crate::{CommandDispatcher, StatusMessage, single_line};

/// The operating system's dialog for one file or folder that exists. Everything in Rustide that asks for one does it with this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathDialog {
    /// Asks for a file. What the button that takes it says comes with it.
    File(&'static str),
    /// Asks for a folder, in the same way.
    Folder(&'static str),
}

impl PathDialog {
    /// Returns whether one is open, in which the user works then, though none of Rustide's own windows is active.
    pub(crate) fn is_any_open(app: &App) -> bool {
        app.try_global::<OpenPathDialogs>().is_some_and(|open| open.0 > 0)
    }

    /// Opens the dialog and gives the path that the user chooses there to `take`, on behalf of whoever wants the dialog now. Nothing happens when the user
    /// chooses none. The status bar says why when `take` fails, or when the dialog cannot be opened, for example because a Linux desktop has none for programs
    /// (FINDFILES-085).
    pub fn ask(self, app: &mut App, take: impl FnOnce(PathBuf, &mut App) -> Result<(), String> + 'static) {
        #[cfg(any(test, feature = "fixtures"))]
        if let Some(reason) = app.try_global::<FailingPathDialogs>().map(|failing| failing.0.clone()) {
            StatusMessage::set(app, self.failure(&reason));
            return;
        }
        let (files, button) = match self {
            Self::File(button) => (true, button),
            Self::Folder(button) => (false, button),
        };
        let receiver = app.prompt_for_paths(PathPromptOptions { files, directories: !files, multiple: false, prompt: Some(button.into()) });
        follow(app, receiver, |mut paths| paths.pop(), move |reason| self.failure(reason), take);
    }

    /// Opens the dialog of the operating system for a file that is written then, which starts in `folder` with the name `name`, and gives the path to `take` as
    /// [`PathDialog::ask`] does. The dialog itself asks before an existing file is chosen (BREAKPOINT-071).
    pub fn ask_for_new_file(app: &mut App, folder: &Path, name: &str, take: impl FnOnce(PathBuf, &mut App) -> Result<(), String> + 'static) {
        let failure = |reason: &str| Self::File("").failure(reason);
        #[cfg(any(test, feature = "fixtures"))]
        if let Some(reason) = app.try_global::<FailingPathDialogs>().map(|failing| failing.0.clone()) {
            StatusMessage::set(app, failure(&reason));
            return;
        }
        let receiver = app.prompt_for_new_path(folder, Some(name));
        follow(app, receiver, Some, failure, take);
    }

    /// Returns what the status bar says when the dialog cannot be opened because of `reason`.
    fn failure(self, reason: &str) -> String {
        let sought = match self {
            Self::File(_) => "file",
            Self::Folder(_) => "folder",
        };
        format!("The dialog for a {sought} could not be opened: {}", single_line(reason))
    }
}

/// What a dialog of the operating system answers: what was chosen, nothing, or why it could not be opened.
type DialogAnswer<T> = oneshot::Receiver<gpui::Result<Option<T>>>;

/// Waits for the answer of the open dialog and gives the path that `path_of` finds in it to `take`, on behalf of whoever is behind this now. The status bar
/// says it when `take` fails, and what `failure` makes of the reason when the dialog could not be opened.
fn follow<T: 'static>(
    app: &mut App,
    receiver: DialogAnswer<T>,
    path_of: impl FnOnce(T) -> Option<PathBuf> + 'static,
    failure: impl FnOnce(&str) -> String + 'static,
    take: impl FnOnce(PathBuf, &mut App) -> Result<(), String> + 'static,
) {
    let origin = CommandDispatcher::origin(app);
    app.default_global::<OpenPathDialogs>().0 += 1;
    app.spawn(async move |task_app| {
        let answer = receiver.await;
        task_app.update(|answered_app| answered_app.default_global::<OpenPathDialogs>().0 -= 1);
        let failure = match answer {
            Ok(Ok(chosen)) => {
                let Some(path) = chosen.and_then(path_of) else { return };
                task_app.update(|chosen_app| CommandDispatcher::run_for(chosen_app, origin, |origin_app| take(path, origin_app))).err()
            }
            Ok(Err(error)) => {
                tracing::warn!(%error, "a dialog for a path could not be opened");
                Some(failure(&format!("{error:#}")))
            }
            // The program ends.
            Err(_) => None,
        };
        if let Some(message) = failure {
            task_app.update(|failed_app| StatusMessage::set(failed_app, message));
        }
    })
    .detach();
}

/// How many of the dialogs are open.
#[derive(Debug, Default)]
struct OpenPathDialogs(usize);

impl Global for OpenPathDialogs {}

/// Why no dialog can be opened, in a test.
#[cfg(any(test, feature = "fixtures"))]
#[derive(Debug)]
struct FailingPathDialogs(gpui::SharedString);

#[cfg(any(test, feature = "fixtures"))]
impl Global for FailingPathDialogs {}

/// Makes every dialog for a file or a folder fail from now on because of `reason`. This is for tests only: gpui has no way to make its own one fail.
#[cfg(any(test, feature = "fixtures"))]
pub fn fail_path_dialogs(app: &mut App, reason: impl Into<gpui::SharedString>) {
    app.set_global(FailingPathDialogs(reason.into()));
}
