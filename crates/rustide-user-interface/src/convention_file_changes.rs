//! The [`ConventionFileChanges`] type.

use gpui::{App, Context, Global, Subscription};
use rustide_platform::FolderWatchEvent;
use rustide_workspace::ConventionFiles;

/// Tells editors when a file with the coding conventions of a project can have changed, so that they read those of their documents again (CONVENTION-060).
///
/// Whoever saves such a file, or follows a folder with a [`rustide_platform::FolderWatch`], reports it. Nobody watches the disk for this alone.
#[derive(Debug, Clone, Copy)]
pub struct ConventionFileChanges;

impl Global for ConventionFileChanges {}

impl ConventionFileChanges {
    /// Reports that one can have changed, whichever it is.
    pub fn report(app: &mut App) {
        app.set_global(Self);
    }

    /// Reports it when `event`, which came from a watch, is about one, or when nobody knows what has changed.
    pub fn report_event(app: &mut App, event: &FolderWatchEvent) {
        let is_about_one = match event {
            FolderWatchEvent::Changed { paths } => paths.iter().any(|path| ConventionFiles::is_one(path)),
            FolderWatchEvent::ChangesLost => true,
        };
        if is_about_one {
            Self::report(app);
        }
    }

    /// Calls `on_changed` each time that one can have changed, until what this returns is dropped.
    pub fn observe<T: 'static>(context: &mut Context<'_, T>, on_changed: impl FnMut(&mut T, &mut Context<'_, T>) + 'static) -> Subscription {
        context.observe_global::<Self>(on_changed)
    }
}
