//! The [`ClosedFolders`] type: the extension point through which features close folders to AI agents.

use std::sync::Arc;

use gpui::{App, Global};

use crate::ClosedFolder;

/// The folders that are closed to AI agents, whatever permissions they have: what an agent starts opens, changes and saves nothing in them (GITBASE-098,
/// MCPOPTIONS-054). [`crate::FileAccess`] is where Rustide asks whether somebody may use a file, and it looks here.
///
/// This is the extension point for a feature whose files decide what Rustide or another program does. Its contract:
///
/// - The feature closes a folder with [`ClosedFolders::close`] as soon as it knows it, with the sentence that an agent gets. Nothing else is needed: the
///   commands that open, change and save files ask by themselves, for the folder and everything in it, at any depth and whether it exists yet or not.
/// - A folder can have several names, through links. On the user interface thread, where the disk must not be asked, only the names that were given are known.
///   A feature that finds its folder in the background calls [`ClosedFolder::follow`] there before it closes it. One that has only the name closes that at
///   once, and the followed folder as well once it is there, as the settings do.
/// - A folder stays closed until Rustide exits, also when the feature has no use for it any more: a document from it can still be open, and what is in the
///   folder keeps its meaning for other programs.
/// - People are not affected, nor is what Rustide does by itself.
///
/// Folders named `.git` are closed without this, wherever they are.
///
/// # Examples
///
/// ```
/// use gpui::App;
/// use rustide_user_interface::{ClosedFolder, ClosedFolders};
///
/// /// What agents are told about the folder of the keys.
/// const KEYS_REFUSAL: &str = "This did not run. AI agents cannot use the folder of the keys.";
///
/// /// Closes the folder of the keys.
/// fn close_keys(app: &mut App) {
///     ClosedFolders::close(app, ClosedFolder::new("/home/somebody/keys", KEYS_REFUSAL));
/// }
///
/// let context = gpui::TestAppContext::single();
/// context.update(close_keys);
/// ```
#[derive(Debug, Default)]
pub struct ClosedFolders {
    /// The folders. Whoever asks takes them along, also to another thread.
    folders: Arc<[ClosedFolder]>,
}

impl Global for ClosedFolders {}

impl ClosedFolders {
    /// Closes `folder` to agents from now on, also for the documents that are open.
    pub fn close(app: &mut App, folder: ClosedFolder) {
        let folders = Self::all(app);
        if !folders.contains(&folder) {
            app.set_global(Self { folders: folders.iter().cloned().chain([folder]).collect() });
        }
    }

    /// Returns the closed folders as they are now.
    pub(crate) fn all(app: &App) -> Arc<[ClosedFolder]> {
        app.try_global::<Self>().map_or_default(|closed| Arc::clone(&closed.folders))
    }
}

#[cfg(test)]
#[path = "../tests/unit/closed_folders.rs"]
mod tests;
