//! The [`RenamedFiles`] type: how the rest of Rustide learns that a file was renamed inside Rustide, with both names (GITCHANGES-066).

use std::{fmt, path::Path, rc::Rc};

use gpui::{App, Global};

/// A function told of every rename from now on.
type RenameFollower = Rc<dyn Fn(&Path, &Path, &mut App)>;

/// A feature that renames, moves or otherwise renames a file reports it here, so that the Git tooling knows both names and can offer to stage the rename
/// (GITCHANGES-066). It is the one place through which renames made in Rustide are announced.
///
/// Its contract:
///
/// - Code that renames a file or a folder in Rustide, such as a file operation of the Solution Explorer, calls [`RenamedFiles::report`] once with the old and
///   the new path.
/// - Features that care call [`RenamedFiles::follow`] once. They are told with the old and the new path on whose behalf the rename happened. When these are the
///   paths of a folder, everything below it has gone along, and nobody is told of that one by one ([`rustide_platform::path_after_rename`]).
#[derive(Default)]
pub struct RenamedFiles {
    /// Who is told, in the order in which they asked.
    followers: Vec<RenameFollower>,
}

impl fmt::Debug for RenamedFiles {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RenamedFiles").field("follower_count", &self.followers.len()).finish()
    }
}

impl Global for RenamedFiles {}

impl RenamedFiles {
    /// Tells `follower` of every rename from now on.
    pub fn follow(app: &mut App, follower: impl Fn(&Path, &Path, &mut App) + 'static) {
        app.default_global::<Self>().followers.push(Rc::new(follower));
    }

    /// Reports that the file or folder at `old` was renamed to `new` inside Rustide.
    pub fn report(app: &mut App, old: &Path, new: &Path) {
        let followers = app.try_global::<Self>().map_or_default(|renamed| renamed.followers.clone());
        for follower in followers {
            follower(old, new, app);
        }
    }
}
