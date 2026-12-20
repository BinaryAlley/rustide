//! The [`OperationCommand`] type.

use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandParameter, ParameterKind};

use crate::{
    ChangeSection, CommitScope, GitOperation, IdentityScope, OngoingOperationKind, RepositorySnapshot,
    changes_selection::{SelectedPath, SelectedRows},
    git_commands::NEEDS_COMMIT,
    identity_form::identity_text,
    operation_kind::OperationKind,
    repository_state::RepositoryState,
};

/// What a command takes that acts on everything there is.
const NOTHING: &[CommandParameter] = &[];

/// The file or folder that a command acts on; without it, the selected row of the section that the command is for.
const PATH: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The absolute path of a changed file, or of a folder whose changed files are meant; the selected row when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The name and the e-mail address for commits, and where Git keeps them.
const IDENTITY: &[CommandParameter] = &[
    CommandParameter { name: "name", description: "The name that your commits show.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "email", description: "The e-mail address that your commits show.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "scope",
        description: "Where Git stores the name and e-mail address: all for every repository (the default), or repository for this repository only.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// A command that starts an operation (GITCHANGES-090, GITBASE-096).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperationCommand {
    /// Stages a file, or the files of a folder.
    Stage,
    /// Stages the whole section Changes.
    StageAll,
    /// Unstages a file, or the files of a folder.
    Unstage,
    /// Unstages everything.
    UnstageAll,
    /// Commits all changes, while nothing is staged.
    CommitAll,
    /// Commits what is staged.
    CommitStaged,
    /// Sets who makes commits.
    SetIdentity,
}

impl OperationCommand {
    /// Every command.
    pub(crate) const ALL: [Self; 7] = [Self::Stage, Self::StageAll, Self::Unstage, Self::UnstageAll, Self::CommitAll, Self::CommitStaged, Self::SetIdentity];

    /// Returns the command as it is registered.
    pub(crate) fn command(self) -> Command {
        let (id, label, parameters, agent_access) = match self {
            Self::Stage => ("git.stage", "Stage", PATH, AgentAccess::Harmless),
            Self::StageAll => ("git.stage-all", "Stage All", NOTHING, AgentAccess::Harmless),
            Self::Unstage => ("git.unstage", "Unstage", PATH, AgentAccess::Harmless),
            Self::UnstageAll => ("git.unstage-all", "Unstage All", NOTHING, AgentAccess::Harmless),
            Self::CommitAll => ("git.commit-all", "Commit All", NOTHING, NEEDS_COMMIT),
            Self::CommitStaged => ("git.commit-staged", "Commit Staged", NOTHING, NEEDS_COMMIT),
            Self::SetIdentity => ("git.set-identity", "Set Name and E-mail Address", IDENTITY, NEEDS_COMMIT),
        };
        let command = Command::new(CommandId::new(id), label).with_parameters(parameters).with_agent_access(agent_access);
        match self {
            Self::CommitAll | Self::CommitStaged => command.with_shortcut("Ctrl+Enter").with_icon("commit"),
            Self::Stage | Self::StageAll | Self::Unstage | Self::UnstageAll | Self::SetIdentity => command,
        }
    }

    /// Returns the commit command that makes a commit of `scope`.
    pub(crate) const fn from_commit_scope(scope: CommitScope) -> Self {
        match scope {
            CommitScope::Staged => Self::CommitStaged,
            CommitScope::AllChanges | CommitScope::ChangesToKnownFiles => Self::CommitAll,
        }
    }

    /// Returns the kind of operation it starts.
    pub(crate) const fn kind(self) -> OperationKind {
        match self {
            Self::Stage | Self::StageAll => OperationKind::Stage,
            Self::Unstage | Self::UnstageAll => OperationKind::Unstage,
            Self::CommitAll | Self::CommitStaged => OperationKind::Commit,
            Self::SetIdentity => OperationKind::SetIdentity,
        }
    }

    /// Checks whether it has something to do in a repository with the state `state`. `includes_new_files` says whether Commit All commits new files.
    ///
    /// # Errors
    ///
    /// Returns why not, in a sentence.
    pub(crate) fn check(self, state: &RepositoryState, includes_new_files: bool) -> Result<(), String> {
        let snapshot = state.usable_snapshot()?;
        let Some(counts) = state.counts() else { return Ok(()) };
        let problem = match self {
            Self::StageAll => (counts.changes == 0).then_some("There are no changes to stage."),
            Self::UnstageAll => (counts.staged == 0).then_some("Nothing is staged."),
            Self::CommitAll | Self::CommitStaged if is_in_progress(snapshot, OngoingOperationKind::Rebase) => {
                Some("A rebase is in progress. It has to be finished in a terminal.")
            }
            Self::CommitAll | Self::CommitStaged if counts.unmerged > 0 => Some("Some files are in conflict. Solve the conflicts and stage these files first."),
            Self::CommitAll if snapshot.ongoing_operation.is_some() => {
                Some("A merge or the like is in progress. Commit Staged finishes it with what is staged.")
            }
            Self::CommitAll if counts.staged > 0 => Some("Something is staged, so only Commit Staged can commit."),
            Self::CommitAll if counts.changes == 0 => Some("Nothing has changed since the last commit."),
            Self::CommitAll if counts.changes_to_known_files == 0 && !includes_new_files => {
                Some("There are only new files, which have to be staged before they can be committed.")
            }
            Self::CommitStaged if counts.staged == 0 && !is_in_progress(snapshot, OngoingOperationKind::Merge) => Some("Nothing is staged."),
            Self::Stage | Self::Unstage | Self::SetIdentity | Self::CommitAll | Self::CommitStaged => None,
        };
        problem.map_or(Ok(()), |problem| Err(problem.to_owned()))
    }

    /// Returns the operation that the command starts in the repository `snapshot` with `arguments`. `message` is the message of a commit.
    ///
    /// # Errors
    ///
    /// Returns why the arguments name nothing it can act on, in a sentence.
    pub(crate) fn operation(
        self,
        snapshot: &RepositorySnapshot,
        arguments: &CommandArguments,
        message: String,
        includes_new_files: bool,
        selected: &SelectedRows,
    ) -> Result<GitOperation, String> {
        let path = arguments.get("path");
        match self {
            Self::Stage => match path {
                Some(path) => stage_named(snapshot, path),
                None => stage_selected(snapshot, selected.changes.as_ref()).map(|paths| GitOperation::Stage { paths }),
            },
            Self::StageAll => Ok(GitOperation::Stage { paths: snapshot.files_at(ChangeSection::Changes, None) }),
            Self::Unstage => match path {
                Some(path) => unstage_named(snapshot, path),
                None => unstage_selected(snapshot, selected.staged.as_ref()).map(|paths| GitOperation::Unstage { paths }),
            },
            Self::UnstageAll => Ok(GitOperation::Unstage { paths: snapshot.files_at(ChangeSection::Staged, None) }),
            Self::CommitAll if includes_new_files => Ok(GitOperation::Commit { message, scope: CommitScope::AllChanges }),
            Self::CommitAll => Ok(GitOperation::Commit { message, scope: CommitScope::ChangesToKnownFiles }),
            Self::CommitStaged => Ok(GitOperation::Commit { message, scope: CommitScope::Staged }),
            Self::SetIdentity => Ok(GitOperation::SetIdentity {
                name: identity_part(arguments, "name", "The name")?,
                email: identity_part(arguments, "email", "The e-mail address")?,
                scope: identity_scope_argument(arguments)?,
            }),
        }
    }
}

/// Returns the operation that stages the file or folder that `path` names.
fn stage_named(snapshot: &RepositorySnapshot, path: &str) -> Result<GitOperation, String> {
    let place = snapshot.named_place(path)?;
    // A file in conflict is staged only when it is named itself, because that marks the conflict as solved (GITCHANGES-040).
    let conflict = place.as_ref().filter(|place| snapshot.files.iter().any(|file| file.section == ChangeSection::Unmerged && file.path == **place));
    let paths = conflict.map_or_else(|| snapshot.files_at(ChangeSection::Changes, place.as_ref()), |place| vec![place.clone()]);
    if paths.is_empty() { Err(format!("There are no changes to stage at {path}.")) } else { Ok(GitOperation::Stage { paths }) }
}

/// Returns the operation that stages the files under the row of Changes with the path `selected`, or all of Changes when it is the repository row.
fn stage_selected(snapshot: &RepositorySnapshot, selected: Option<&SelectedPath>) -> Result<Vec<crate::RepositoryPath>, String> {
    let place = selected.ok_or_else(|| "No row is selected in Changes.".to_owned())?;
    let paths = snapshot.files_at(ChangeSection::Changes, place.place());
    if paths.is_empty() {
        return Err(format!("There are no changes to stage at {}.", selected_place_name(place)));
    }
    Ok(paths)
}

/// Returns the operation that unstages the file or folder that `path` names.
fn unstage_named(snapshot: &RepositorySnapshot, path: &str) -> Result<GitOperation, String> {
    let place = snapshot.named_place(path)?;
    let paths = snapshot.files_at(ChangeSection::Staged, place.as_ref());
    if paths.is_empty() { Err(format!("Nothing is staged at {path}.")) } else { Ok(GitOperation::Unstage { paths }) }
}

/// Returns the operation that unstages the files under the row of Staged Changes with the path `selected`, or all of Staged Changes when it is the
/// repository row.
fn unstage_selected(snapshot: &RepositorySnapshot, selected: Option<&SelectedPath>) -> Result<Vec<crate::RepositoryPath>, String> {
    let place = selected.ok_or_else(|| "No row is selected in Staged Changes.".to_owned())?;
    let paths = snapshot.files_at(ChangeSection::Staged, place.place());
    if paths.is_empty() {
        return Err(format!("Nothing is staged at {}.", selected_place_name(place)));
    }
    Ok(paths)
}

/// Returns the path of `selected` as a sentence names it: the top folder for the repository row.
fn selected_place_name(selected: &SelectedPath) -> String {
    match selected {
        SelectedPath::Repository => "the repository".to_owned(),
        SelectedPath::At(path) => path.to_shown_text(),
    }
}

/// Returns whether an operation of `kind` is in progress in the repository `snapshot`.
fn is_in_progress(snapshot: &RepositorySnapshot, kind: OngoingOperationKind) -> bool {
    snapshot.ongoing_operation.as_ref().is_some_and(|operation| operation.kind == kind)
}

/// Returns the argument `name`, which is called `description`, without the spaces around it.
fn identity_part(arguments: &CommandArguments, name: &str, description: &str) -> Result<String, String> {
    identity_text(arguments.get(name).unwrap_or_default(), description)
}

/// Returns the scope that the `scope` argument of `arguments` names, which is all repositories when it is left out.
fn identity_scope_argument(arguments: &CommandArguments) -> Result<IdentityScope, String> {
    match arguments.get("scope") {
        None => Ok(IdentityScope::AllRepositories),
        Some(value) => identity_scope_from_text(value),
    }
}

/// Returns the scope that `text` names.
///
/// # Errors
///
/// Returns what to type instead, in a sentence.
pub(crate) fn identity_scope_from_text(text: &str) -> Result<IdentityScope, String> {
    IdentityScope::parse(text).ok_or_else(|| format!("{text} is not a place where Git keeps the name and e-mail address. Use all or repository."))
}
