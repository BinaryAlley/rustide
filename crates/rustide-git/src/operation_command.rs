//! The [`OperationCommand`] type.

use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_user_interface::{DELETE_FILES, DISCARD_UNSAVED_WORK};

use crate::{
    ChangeKind, ChangeSection, ChangedFile, CommitScope, GitOperation, IdentityScope, OngoingOperationKind, RepositoryPath, RepositorySnapshot,
    changes_filter::ChangesFilter,
    changes_selection::{SelectedPath, SelectedRows},
    git_commands::NEEDS_COMMIT,
    identity_form::identity_text,
    ignore_rules::{extension_pattern, path_pattern},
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

/// The file or folder and the pattern of Ignore this Extension, either of which can be left out.
const PATH_AND_PATTERN: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The absolute path of a changed file, or of a file whose extension is ignored; the selected row when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "pattern",
        description: "The .gitignore pattern for the extension, such as *.log; derived from the file of the selected row when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The old and the new path of a renamed file, for staging the rename (GITCHANGES-066).
const STAGE_RENAME_PATHS: &[CommandParameter] = &[
    CommandParameter {
        name: "oldPath",
        description: "The absolute path of the file before the rename; the pending rename of Rustide when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "path",
        description: "The absolute path of the file after the rename; the pending rename of Rustide when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
];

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

/// What agents need for a command that changes `.gitignore`, which is harmless while that file is open in the editor (ADR 0006).
const EDITS_GITIGNORE: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Change Closed Files unless .gitignore is open in Rustide." };

/// What [`OperationCommand::operation`] needs besides the repository and the command's arguments.
pub(crate) struct OperationContext<'a> {
    /// The message of a commit.
    pub(crate) message: String,
    /// Whether Commit All commits new files too.
    pub(crate) includes_new_files: bool,
    /// The rows that the sections have selected.
    pub(crate) selected: &'a SelectedRows,
    /// The text of the filter box, which Stage All and Unstage All act on (GITCHANGES-060).
    pub(crate) filter: &'a str,
    /// Whether the Amend check box is ticked and applies (GITCHANGES-072).
    pub(crate) is_amend_ticked: bool,
}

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
    /// Undoes the changes of files of Changes (GITCHANGES-062).
    UndoChanges,
    /// Adds a file to `.gitignore` and stops tracking it (GITCHANGES-065).
    IgnoreAndUntrack,
    /// Adds a file's path to `.gitignore` (GITCHANGES-083).
    IgnoreFile,
    /// Adds a pattern for an extension to `.gitignore` (GITCHANGES-083).
    IgnoreExtension,
    /// Deletes a new file that Git does not know yet (GITCHANGES-083).
    DeleteChangedFile,
    /// Stages both names of a rename (GITCHANGES-066).
    StageRename,
}

impl OperationCommand {
    /// Every command.
    pub(crate) const ALL: [Self; 13] = [
        Self::Stage,
        Self::StageAll,
        Self::Unstage,
        Self::UnstageAll,
        Self::CommitAll,
        Self::CommitStaged,
        Self::SetIdentity,
        Self::UndoChanges,
        Self::IgnoreAndUntrack,
        Self::IgnoreFile,
        Self::IgnoreExtension,
        Self::DeleteChangedFile,
        Self::StageRename,
    ];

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
            Self::UndoChanges => ("git.undo-changes", "Undo Changes", PATH, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)])),
            Self::IgnoreAndUntrack => ("git.ignore-and-untrack", "Ignore and Untrack item", PATH, EDITS_GITIGNORE),
            Self::IgnoreFile => ("git.ignore-file", "Ignore this local item", PATH, EDITS_GITIGNORE),
            Self::IgnoreExtension => ("git.ignore-extension", "Ignore this extension", PATH_AND_PATTERN, EDITS_GITIGNORE),
            Self::DeleteChangedFile => ("git.delete-changed-file", "Delete", PATH, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DELETE_FILES)])),
            Self::StageRename => ("git.stage-rename", "Stage the Rename", STAGE_RENAME_PATHS, AgentAccess::Harmless),
        };
        let command = Command::new(CommandId::new(id), label).with_parameters(parameters).with_agent_access(agent_access);
        match self {
            Self::CommitAll | Self::CommitStaged => command.with_shortcut("Ctrl+Enter").with_icon("commit"),
            Self::UndoChanges => command.with_icon("undo"),
            Self::DeleteChangedFile => command.with_icon("remove"),
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::SetIdentity
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::StageRename => command,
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
            Self::Stage | Self::StageAll | Self::StageRename => OperationKind::Stage,
            Self::Unstage | Self::UnstageAll => OperationKind::Unstage,
            Self::CommitAll | Self::CommitStaged => OperationKind::Commit,
            Self::SetIdentity => OperationKind::SetIdentity,
            Self::UndoChanges => OperationKind::UndoChanges,
            Self::IgnoreAndUntrack | Self::IgnoreFile | Self::IgnoreExtension => OperationKind::Ignore,
            Self::DeleteChangedFile => OperationKind::DeleteFile,
        }
    }

    /// Returns why it has nothing to do in a repository with the state `state`, when it has not (GITCHANGES-035). `includes_new_files` says
    /// whether Commit All commits new files (GITCHANGES-036), and `is_amend_ticked` whether the Amend check box is ticked (GITCHANGES-072).
    pub(crate) fn problem(self, state: &RepositoryState, includes_new_files: bool, is_amend_ticked: bool) -> Option<OperationProblem> {
        let snapshot = match state.usable_snapshot() {
            Ok(snapshot) => snapshot,
            Err(sentence) => return Some(OperationProblem::other(sentence)),
        };
        let counts = state.counts()?;
        let is_amend = is_amend_ticked && snapshot.commit.is_some() && snapshot.ongoing_operation.is_none();
        let is_commit = matches!(self, Self::CommitAll | Self::CommitStaged);
        if is_commit && is_in_progress(snapshot, OngoingOperationKind::Rebase) {
            return Some(OperationProblem::other("A rebase is in progress. It has to be finished in a terminal."));
        }
        if is_commit && counts.unmerged > 0 {
            return Some(OperationProblem::other("Some files are in conflict. Solve the conflicts and stage these files first."));
        }
        if matches!(self, Self::CommitAll) {
            if snapshot.ongoing_operation.is_some() {
                return Some(OperationProblem::other("A merge or the like is in progress. Commit Staged finishes it with what is staged."));
            }
            if counts.staged > 0 {
                return Some(OperationProblem::other("Something is staged, so only Commit Staged can commit."));
            }
            if counts.changes == 0 && !is_amend {
                return Some(OperationProblem::other("Nothing has changed since the last commit."));
            }
            if counts.changes_to_known_files == 0 && !includes_new_files {
                return Some(OperationProblem::only_new_files("There are only new files, which have to be staged before they can be committed."));
            }
        }
        if matches!(self, Self::CommitStaged) && counts.staged == 0 && !is_in_progress(snapshot, OngoingOperationKind::Merge) {
            return Some(OperationProblem::other("Nothing is staged."));
        }
        match self {
            Self::StageAll if counts.changes == 0 => Some(OperationProblem::other("There are no changes to stage.")),
            Self::UnstageAll if counts.staged == 0 => Some(OperationProblem::other("Nothing is staged.")),
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::SetIdentity
            | Self::UndoChanges
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::DeleteChangedFile
            | Self::StageRename
            | Self::CommitAll
            | Self::CommitStaged => None,
        }
    }

    /// Returns the operation that the command starts in the repository `snapshot` with `arguments`.
    ///
    /// # Errors
    ///
    /// Returns why the arguments name nothing it can act on, in a sentence.
    pub(crate) fn operation(self, snapshot: &RepositorySnapshot, arguments: &CommandArguments, context: OperationContext<'_>) -> Result<GitOperation, String> {
        let OperationContext { message, includes_new_files, selected, filter, is_amend_ticked } = context;
        let path = arguments.get("path");
        let filter = (!filter.is_empty()).then(|| ChangesFilter::new(filter));
        match self {
            Self::Stage => match path {
                Some(path) => stage_named(snapshot, path),
                None => stage_selected(snapshot, selected.changes.as_ref()).map(|paths| GitOperation::Stage { paths }),
            },
            Self::StageAll => {
                let paths = snapshot.files_at_matching(ChangeSection::Changes, None, filter.as_ref());
                if paths.is_empty() { Err("There are no changes to stage.".to_owned()) } else { Ok(GitOperation::Stage { paths }) }
            }
            Self::Unstage => match path {
                Some(path) => unstage_named(snapshot, path),
                None => unstage_selected(snapshot, selected.staged.as_ref()).map(|paths| GitOperation::Unstage { paths }),
            },
            Self::UnstageAll => {
                let paths = snapshot.files_at_matching(ChangeSection::Staged, None, filter.as_ref());
                if paths.is_empty() { Err("Nothing is staged.".to_owned()) } else { Ok(GitOperation::Unstage { paths }) }
            }
            Self::CommitAll => {
                let scope = if includes_new_files { CommitScope::AllChanges } else { CommitScope::ChangesToKnownFiles };
                Ok(commit_operation(message, scope, is_amend_ticked && snapshot.commit.is_some() && snapshot.ongoing_operation.is_none()))
            }
            Self::CommitStaged => {
                let scope = CommitScope::Staged;
                Ok(commit_operation(message, scope, is_amend_ticked && snapshot.commit.is_some() && snapshot.ongoing_operation.is_none()))
            }
            Self::SetIdentity => Ok(GitOperation::SetIdentity {
                name: identity_part(arguments, "name", "The name")?,
                email: identity_part(arguments, "email", "The e-mail address")?,
                scope: identity_scope_argument(arguments)?,
            }),
            Self::UndoChanges => undo_changes_operation(snapshot, path, selected),
            Self::IgnoreAndUntrack => {
                let (file, _) = changed_file_argument(snapshot, path, selected)?;
                Ok(GitOperation::Ignore { entries: vec![path_pattern(&file.path)?], untrack: Some(file.path) })
            }
            Self::IgnoreFile => {
                let (file, _) = changed_file_argument(snapshot, path, selected)?;
                Ok(GitOperation::Ignore { entries: vec![path_pattern(&file.path)?], untrack: None })
            }
            Self::IgnoreExtension => Ok(GitOperation::Ignore { entries: vec![ignore_extension_pattern(snapshot, path, selected, arguments)?], untrack: None }),
            Self::DeleteChangedFile => {
                let (file, section) = changed_file_argument(snapshot, path, selected)?;
                if section != ChangeSection::Changes || file.kind != ChangeKind::Added {
                    return Err(format!("{} is not a new file that Git does not know yet, so it cannot be deleted here.", file.path.to_shown_text()));
                }
                Ok(GitOperation::DeleteFile { path: file.path })
            }
            Self::StageRename => stage_rename(snapshot, arguments),
        }
    }
}

/// Why an operation cannot run right now, from [`OperationCommand::problem`] (GITCHANGES-035, GITCHANGES-036).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OperationProblem {
    /// The sentence that says why.
    sentence: String,
    /// Whether the command is disabled only because new files would be left out (GITCHANGES-036).
    is_only_new_files: bool,
}

impl OperationProblem {
    /// Creates the problem that `sentence` says, which is not about new files that are left out.
    pub(crate) fn other(sentence: impl Into<String>) -> Self {
        Self { sentence: sentence.into(), is_only_new_files: false }
    }

    /// Creates the problem that only new files would be committed, which the setting leaves out (GITCHANGES-036).
    fn only_new_files(sentence: &str) -> Self {
        Self { sentence: sentence.to_owned(), is_only_new_files: true }
    }

    /// Returns the sentence that says why.
    pub(crate) fn sentence(&self) -> &str {
        &self.sentence
    }

    /// Returns the sentence when the command is disabled only because new files would be left out, as the Commit button's tooltip says
    /// (GITCHANGES-036).
    pub(crate) fn only_new_files_sentence(self) -> Option<String> {
        self.is_only_new_files.then_some(self.sentence)
    }
}

/// Returns the pattern of the ignored extension: the one in `arguments`, or made from the changed file that `path` or the selected row names
/// (GITCHANGES-083).
fn ignore_extension_pattern(
    snapshot: &RepositorySnapshot,
    path: Option<&str>,
    selected: &SelectedRows,
    arguments: &CommandArguments,
) -> Result<String, String> {
    let Some(pattern) = arguments.get("pattern").filter(|pattern| !pattern.is_empty()) else {
        let (file, _) = changed_file_argument(snapshot, path, selected)?;
        return extension_pattern(&file.path);
    };
    if pattern.contains(['\n', '\r']) {
        return Err("The pattern of an ignored extension has to be one line.".to_owned());
    }
    Ok(pattern.to_owned())
}

/// Returns the operation that makes a commit of `scope` with `message`, amending the last commit when `is_amend`.
fn commit_operation(message: String, scope: CommitScope, is_amend: bool) -> GitOperation {
    if is_amend { GitOperation::Amend { message, scope } } else { GitOperation::Commit { message, scope } }
}

/// Returns the operation that undoes the changes under `path`, or of the selected row of Changes, and the files as they are in the section Changes
/// (GITCHANGES-062).
fn undo_changes_operation(snapshot: &RepositorySnapshot, path: Option<&str>, selected: &SelectedRows) -> Result<GitOperation, String> {
    let place = match path {
        Some(path) => {
            let place = snapshot.named_place(path)?;
            if let Some(place) = &place
                && !snapshot.files.iter().any(|file| file.section == ChangeSection::Changes && (&file.path == place || file.path.is_inside(place)))
            {
                return Err(format!("There are no changes to undo at {}.", place.to_shown_text()));
            }
            place
        }
        None => match selected.changes.as_ref().ok_or_else(|| "No row is selected in Changes.".to_owned())? {
            SelectedPath::Repository => None,
            SelectedPath::At(place) => Some(place.clone()),
        },
    };
    let mut restore = Vec::new();
    let mut delete = Vec::new();
    for file in snapshot
        .files
        .iter()
        .filter(|file| file.section == ChangeSection::Changes && place.as_ref().is_none_or(|place| file.path == *place || file.path.is_inside(place)))
    {
        if file.kind == ChangeKind::Added { delete.push(file.path.clone()) } else { restore.push(file.path.clone()) }
    }
    restore.sort_unstable();
    restore.dedup();
    delete.sort_unstable();
    delete.dedup();
    if restore.is_empty() && delete.is_empty() {
        let problem = match place {
            Some(place) => format!("There are no changes to undo at {}.", place.to_shown_text()),
            None => "There are no changes to undo.".to_owned(),
        };
        return Err(problem);
    }
    Ok(GitOperation::UndoChanges { restore, delete })
}

/// Returns the changed file that `path` names, or the selected row of the section that had the focus last, with its section.
fn changed_file_argument(snapshot: &RepositorySnapshot, path: Option<&str>, selected: &SelectedRows) -> Result<(ChangedFile, ChangeSection), String> {
    let wanted = if let Some(path) = path {
        snapshot.named_place(path)?.ok_or_else(|| "A file is needed, not the repository's folder.".to_owned())?
    } else {
        let section = selected
            .last_focused
            .filter(|section| matches!(section, ChangeSection::Changes | ChangeSection::Staged))
            .or_else(|| selected.changes.as_ref().map(|_| ChangeSection::Changes))
            .or_else(|| selected.staged.as_ref().map(|_| ChangeSection::Staged))
            .ok_or_else(|| "No row is selected.".to_owned())?;
        let row = match section {
            ChangeSection::Changes => selected.changes.as_ref(),
            ChangeSection::Staged => selected.staged.as_ref(),
            ChangeSection::Unmerged => None,
        };
        match row {
            Some(SelectedPath::At(place)) => place.clone(),
            Some(SelectedPath::Repository) | None => return Err("The selected row is not a file.".to_owned()),
        }
    };
    if snapshot.files.iter().any(|file| file.section == ChangeSection::Changes && file.path.is_inside(&wanted) && file.path != wanted) {
        return Err("A file is needed, not a folder.".to_owned());
    }
    snapshot
        .files
        .iter()
        .find(|file| file.path == wanted)
        .cloned()
        .map(|file| {
            let section = file.section;
            (file, section)
        })
        .ok_or_else(|| format!("{} has not changed.", wanted.to_shown_text()))
}

/// Returns the operation that stages both names of the rename that `arguments` names (GITCHANGES-066).
fn stage_rename(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let (Some(old_path), Some(new_path)) = (arguments.get("oldPath"), arguments.get("path")) else {
        return Err("The old and the new path of the rename are needed.".to_owned());
    };
    let old = snapshot.named_place(old_path)?.ok_or_else(|| format!("{old_path} is not a file of the repository."))?;
    let new = snapshot.named_place(new_path)?.ok_or_else(|| format!("{new_path} is not a file of the repository."))?;
    let is_old_changed = snapshot.files.iter().any(|file| {
        (file.path == old && matches!(file.kind, ChangeKind::Deleted | ChangeKind::Renamed))
            || (file.kind == ChangeKind::Renamed && file.old_path.as_ref() == Some(&old))
    });
    let is_new_changed = snapshot.files.iter().any(|file| file.path == new && matches!(file.kind, ChangeKind::Added | ChangeKind::Renamed));
    for (place, is_changed) in [(&old, is_old_changed), (&new, is_new_changed)] {
        if !is_changed {
            return Err(format!("{} has not changed, so there is no rename to stage.", place.to_shown_text()));
        }
    }
    let mut paths = vec![old, new];
    paths.sort_unstable();
    paths.dedup();
    Ok(GitOperation::Stage { paths })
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
fn stage_selected(snapshot: &RepositorySnapshot, selected: Option<&SelectedPath>) -> Result<Vec<RepositoryPath>, String> {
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
fn unstage_selected(snapshot: &RepositorySnapshot, selected: Option<&SelectedPath>) -> Result<Vec<RepositoryPath>, String> {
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
