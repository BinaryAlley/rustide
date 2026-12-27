//! Compare with Previous: a file of a commit or a stash beside the version before (COMPARE-072, GITHISTORY-050, GITSTASH-026).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Context, Entity, Task};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandParameter, ParameterKind};
use rustide_editor_view::{ComparisonOfVersions, VersionName};
use rustide_text::{EncodingDetection, LineIndex};
use rustide_user_interface::{CommandDispatcher, FileAccess, SystemEncoding};

use crate::{
    ChangeKind, CommitFile, GitService, HistoryCommit, RepositoryPath, RepositoryReader, RepositorySnapshot,
    changes_commands::COMPARE_WITH_PREVIOUS,
    changes_rows::absolute_os_path,
    changes_window::short_id,
    commit_details_files::repository_of_shown_details,
    compared_versions::{AskedComparison, ReadComparison, WantedRight, WantedVersion, WantedVersions},
    repository_snapshot::named_place_in,
};

/// The input of the command.
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "path", description: "The absolute path that the file has in the commit.", kind: ParameterKind::Path, is_required: true },
    CommandParameter {
        name: "commit",
        description: "The id of the commit or stash; the one whose files are shown when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "line",
        description: "The line of the commit's version to go to, counted from 1; the first difference when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The repository that a commit is of, which can be another one than the one that is shown by now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommitRepository {
    /// Its top folder.
    pub(crate) top_folder: PathBuf,
    /// Whether the commit is one of its stashes.
    is_stash: bool,
}

/// Which file of which commit is compared, before Git is asked about them.
struct CommittedFile {
    /// The repository.
    repository: CommitRepository,
    /// The id of the commit, as it was given.
    commit: String,
    /// The path of the file in the commit.
    place: RepositoryPath,
    /// How the encodings are found.
    detection: EncodingDetection,
}

/// Registers Compare with Previous, which acts with `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_compare_with_previous(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let compared = service.downgrade();
    let command = Command::new(COMPARE_WITH_PREVIOUS, "Compare with Previous...")
        .with_icon("compare")
        .with_parameters(PARAMETERS)
        .with_agent_access(AgentAccess::Harmless);
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let known = compared.upgrade().ok_or_else(|| "The Git feature has ended.".to_owned())?;
        let path = arguments.get("path").ok_or_else(|| "The path is missing.".to_owned())?;
        let shown_in = arguments.get("commit").and_then(|commit| repository_of_shown_details(path, commit, run_app));
        known.update(run_app, |git, context| {
            let named = (path, arguments.get("commit"));
            GitService::tell_in_bar(git.show_with_previous(named, arguments.get("line"), shown_in, context)?, context);
            Ok(())
        })
    });
    CommandDispatcher::register(app, command, Some(run))
}

impl GitService {
    /// Shows the file at `path` as `commit` has it, or as the commit whose files are shown has it, beside the version before. They are of `repository`, or
    /// else of the one that is shown. The task ends with why nothing is shown when that is so.
    ///
    /// # Errors
    ///
    /// Returns why nothing is compared: there is no usable repository, the path is not in it, no commit is known, `line` is none, or an agent may not use the
    /// path.
    pub(crate) fn show_with_previous(
        &self,
        (path, commit): (&str, Option<&str>),
        line: Option<&str>,
        repository: Option<CommitRepository>,
        context: &Context<'_, Self>,
    ) -> Result<Task<Result<(), String>>, String> {
        let access = FileAccess::now(context);
        if Path::new(path).is_absolute() {
            // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
            access.check(Path::new(path), None)?;
        }
        let line = line.map(line_named).transpose()?;
        let no_commit = || "No commit is named, and the files of none are shown.".to_owned();
        let named = commit.or_else(|| self.commit_files().commit.as_deref());
        let repository = match repository {
            Some(known) => known,
            None => CommitRepository::shown(self.state().usable_snapshot()?, named.unwrap_or_default()),
        };
        let place = named_place_in(&repository.top_folder, path)?.ok_or_else(|| "This is not a file of the repository.".to_owned())?;
        let file = on_this_computer(&repository.top_folder, &place)?;
        access.check(&file, None)?;
        let top_folder = repository.top_folder.clone();
        let committed = CommittedFile::new(repository, place, named.ok_or_else(no_commit)?, context);
        let asked = AskedComparison { top_folder, file, in_index: None, line };
        Ok(self.show_versions(asked, move |reader| committed.find(reader), context))
    }

    /// Reads the file at `place` in `repository` as `commit` has it, and the version before, in the background, for whoever shows them in a view of its own.
    /// The result is why there is nothing to compare when that is so.
    pub(crate) fn read_with_previous(
        &self,
        repository: CommitRepository,
        place: &RepositoryPath,
        commit: &str,
        app: &App,
    ) -> Task<Result<ComparisonOfVersions, String>> {
        let file = match on_this_computer(&repository.top_folder, place) {
            Ok(known) => known,
            Err(sentence) => return Task::ready(Err(sentence)),
        };
        let committed = CommittedFile::new(repository, place.clone(), commit, app);
        let (reader, access) = (self.versions_reader(), FileAccess::now(app));
        app.background_spawn(async move {
            let (_, versions) = reader.find_and_read((&committed.repository.top_folder, &file), |known| committed.find(known), &access)?;
            match versions.comparison {
                ReadComparison::Both(comparison) => Ok(comparison),
                ReadComparison::WithFile(_) | ReadComparison::WithDeletedFile(_) => Err("A commit is not compared with a file.".to_owned()),
            }
        })
    }
}

impl CommitRepository {
    /// Returns the repository of `snapshot`, which is shown now, for its commit `commit`.
    pub(crate) fn shown(snapshot: &RepositorySnapshot, commit: &str) -> Self {
        Self { top_folder: snapshot.top_folder.clone(), is_stash: snapshot.stashes.iter().any(|stash| stash.id == commit) }
    }
}

impl CommittedFile {
    /// Returns the file at `place` of `commit` in `repository`.
    fn new(repository: CommitRepository, place: RepositoryPath, commit: &str, app: &App) -> Self {
        Self { repository, commit: commit.to_owned(), place, detection: SystemEncoding::detection(app) }
    }

    /// Asks Git for the commit and its files, and returns which versions are compared. Blocks, so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns that there is no such commit or that it does not change the file. Agents can read the sentence, so it names no file.
    fn find(&self, reader: &dyn RepositoryReader) -> Result<WantedVersions, String> {
        let commit = reader.find_commit(&self.repository.top_folder, &self.commit)?;
        let files = reader.read_commit_files(&self.repository.top_folder, &commit.id).map_err(|said| {
            tracing::debug!(reason = said.reason(), "the files of a commit could not be read");
            "Git cannot read the files of this commit.".to_owned()
        })?;
        let changed = files.into_iter().find(|file| file.path == self.place).ok_or_else(|| "This commit does not change this file.".to_owned())?;
        let earlier_place = changed.old_path.clone().unwrap_or_else(|| self.place.clone());
        let short = short_id(&commit.id);
        let left = WantedVersion {
            revision: commit.parents.first().cloned(),
            path: on_this_computer(&self.repository.top_folder, &earlier_place)?,
            place: earlier_place,
            name: self.name_before(&commit),
        };
        let right = WantedVersion {
            revision: Some(self.revision_of(&commit, &changed, reader)),
            path: on_this_computer(&self.repository.top_folder, &self.place)?,
            place: self.place.clone(),
            name: short.clone().into(),
        };
        Ok(WantedVersions {
            top_folder: self.repository.top_folder.clone(),
            left,
            right: WantedRight::Version(right),
            detection: self.detection,
            kept_as: commit.id,
            commit: Some(short.into()),
        })
    }

    /// Returns what the version before `commit` is called: the short id of its first parent, which says so when there are others.
    fn name_before(&self, commit: &HistoryCommit) -> VersionName {
        let parent = commit.parents.first().map_or_default(|id| short_id(id));
        // The other parents of a stash are how Git keeps it, not something that was merged.
        let shown = if commit.is_merge() && !self.repository.is_stash { format!("{parent}, first parent") } else { parent.clone() };
        VersionName::new(shown, parent).told_at_left()
    }

    /// Returns the commit that has the text of `changed`: `commit`, or the one in which Git keeps the files of a stash that it did not know.
    fn revision_of(&self, commit: &HistoryCommit, changed: &CommitFile, reader: &dyn RepositoryReader) -> String {
        let untracked = commit.parents.get(2).filter(|_| self.repository.is_stash && changed.kind == ChangeKind::Added);
        let is_there = |id: &str| matches!(reader.read_version_id(&self.repository.top_folder, id, &self.place), Ok(Some(_)));
        untracked.filter(|_| !is_there(&commit.id)).unwrap_or(&commit.id).clone()
    }
}

/// Returns the line that `text` counts from 1.
///
/// # Errors
///
/// Returns that this is no line.
fn line_named(text: &str) -> Result<LineIndex, String> {
    let counted = text.parse::<usize>().ok().and_then(|number| number.checked_sub(1));
    counted.map(LineIndex::new).ok_or_else(|| "The line is a number, counted from 1.".to_owned())
}

/// Returns the path of the file `place` below `top_folder` on this computer.
///
/// # Errors
///
/// Returns that no file here can be called like that.
fn on_this_computer(top_folder: &Path, place: &RepositoryPath) -> Result<PathBuf, String> {
    absolute_os_path(top_folder, place).ok_or_else(|| "The file cannot be opened on this computer.".to_owned())
}
