//! The [`TabRepository`] type: the repository that a tab belongs to, whichever one is shown later (GITBASE-104).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Global};
use rustide_commands::CommandArguments;
use rustide_platform::is_same_path;

use crate::{
    GitService, RepositorySnapshot,
    commit_details_pane::{CommitDetailsPane, OTHER_REPOSITORY_SHOWN},
    history_details_tab::addressed_tab,
};

/// The repository that a tab shows something of. It names the tab, and everything that the tab reads, links to or offers is asked of it (GITBASE-104).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TabRepository {
    /// Its top folder.
    pub(crate) top_folder: PathBuf,
    /// The whole ids of its stashes, as far as they are known.
    stashes: Arc<[String]>,
}

/// The top folders that tabs were named after since the program began. The place of one is its number.
#[derive(Debug, Default)]
struct NumberedRepositories(Vec<PathBuf>);

impl Global for NumberedRepositories {}

impl TabRepository {
    /// Returns the repository of `snapshot`, which is shown now.
    pub(crate) fn shown(snapshot: &RepositorySnapshot) -> Self {
        Self { top_folder: snapshot.top_folder.clone(), stashes: snapshot.stashes.iter().map(|stash| stash.id.clone()).collect() }
    }

    /// Returns the repository with the top folder `top_folder`. Its stashes are known when `service` shows it.
    pub(crate) fn at(top_folder: &Path, service: &GitService) -> Self {
        let shown = service.state().snapshot().filter(|snapshot| is_same_path(&snapshot.top_folder, top_folder));
        shown.map_or_else(|| Self { top_folder: top_folder.to_path_buf(), stashes: Arc::default() }, Self::shown)
    }

    /// Returns whether the commit with the whole id `commit` is one of its stashes.
    pub(crate) fn is_stash(&self, commit: &str) -> bool {
        self.stashes.iter().any(|stash| stash == commit)
    }
}

/// Returns what the tab of a `kind` that shows `name` of the repository at `top_folder` is kept as. Agents can read it, and the folder can be closed to them,
/// so it has a number for the repository.
pub(crate) fn tab_identifier(kind: &str, top_folder: &Path, name: &str, app: &mut App) -> PathBuf {
    let NumberedRepositories(known) = app.default_global();
    let number = known.iter().position(|folder| is_same_path(folder, top_folder)).unwrap_or_else(|| {
        known.push(top_folder.to_path_buf());
        known.len().saturating_sub(1)
    });
    PathBuf::from(format!("{kind}:{number}:{name}"))
}

impl GitService {
    /// Returns whether the repository at `top_folder` is the one that is shown.
    pub(crate) fn shows_repository(&self, top_folder: &Path) -> bool {
        self.state().snapshot().is_some_and(|snapshot| is_same_path(&snapshot.top_folder, top_folder))
    }

    /// Checks that no commit that `arguments` name is one that the active tab shows of another repository than the one that is shown. Commands change only that
    /// one, and it can have the same commit when it is a copy.
    ///
    /// # Errors
    ///
    /// Returns that such a commit is named, in a sentence that says no more than an agent may read.
    pub(crate) fn check_repository_of_tab(&self, arguments: &CommandArguments, app: &App) -> Result<(), String> {
        let tab = addressed_tab(&CommandArguments::default(), app);
        let is_elsewhere = |named: &str| {
            let of_details = tab.as_ref().map(|pane| pane.read(app)).filter(|pane| pane.names_commit(named)).and_then(CommitDetailsPane::top_folder);
            let of_notes = self.repository_of_noted_commit(named, app).map(|repository| repository.top_folder);
            of_details.map(Path::to_path_buf).or(of_notes).is_some_and(|top_folder| !self.shows_repository(&top_folder))
        };
        let mut named =
            ["commit", "commits", "based-on"].into_iter().filter_map(|name| arguments.get(name)).flat_map(|text| text.split([',', ' ', '\n', '\r', '\t']));
        if named.any(|commit| is_elsewhere(commit.trim())) { Err(OTHER_REPOSITORY_SHOWN.to_owned()) } else { Ok(()) }
    }

    /// Returns whether a tab of the file at `file`, which belongs to the repository at `top_folder`, follows the one that is shown: that is the same one, or
    /// one inside it that has the file by now. The file belongs to the innermost one (GITBASE-104).
    pub(crate) fn follows_shown_repository(&self, top_folder: &Path, file: &Path) -> bool {
        let is_inner = |snapshot: &RepositorySnapshot| file.starts_with(&snapshot.top_folder) && snapshot.top_folder.starts_with(top_folder);
        self.shows_repository(top_folder) || self.state().snapshot().is_some_and(is_inner)
    }
}
