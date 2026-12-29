//! Renaming a file or folder in the Solution Explorer: which nodes have a name of their own, which names they can get, and the operation (FILEOP-073 to
//! FILEOP-083, FILEOP-210).
//!
//! What can be told from the names and the tree is checked at once. Everything that asks the disk runs in the background (AGENTS.md rule 24). The operation
//! keeps whoever started it, so that an agent's operation counts as the agent's to its end (MCPOPTIONS-055).

use std::{iter, path::PathBuf, sync::Arc};

use gpui::{App, AppContext as _, Context};
use rustide_commands::CommandArguments;
use rustide_user_interface::{CommandDispatcher, FileAccess, FileChangesError, FileRenameError, StatusMessage, rename_items};
use rustide_workspace::{NodeId, NodeKind, ProjectState, RenamePlan, SolutionNode, SolutionTree, item_name_of};

use crate::{
    SolutionExplorer,
    file_operations::{FileOperationKind, NOT_RENAMED, OperationResult},
    item_creation::CreationFailure,
    name_field::key_and_stem,
    reference_change::file_name,
    solution_explorer::no_selection,
    tree_paths::{item_in, path_at_or_above},
};

/// Why nothing can be renamed while no solution is open.
const NO_SOLUTION: &str = "No solution is open.";

/// A file or folder that can get another name.
#[derive(Debug)]
struct RenameableItem {
    /// Its path.
    path: PathBuf,
    /// Its name.
    name: String,
    /// Whether it is a folder.
    is_folder: bool,
    /// The node of the folder or project that it is in.
    container: NodeId,
    /// The names of its project, of the folders and of itself, with `/` between them.
    place: String,
}

impl RenameableItem {
    /// Returns what the node `node_id` of `tree` stands for, when that is a file or folder of a project with a name of its own.
    ///
    /// # Errors
    ///
    /// Returns why the node has none that Rustide can change (FILEOP-007, FILEOP-082).
    fn of_node(tree: &SolutionTree, node_id: NodeId) -> Result<(Self, PathBuf), String> {
        let node = tree.node(node_id).ok_or_else(|| "The node is not there any more.".to_owned())?;
        let name = node.text().to_owned();
        let not_yet = || format!("Rustide cannot rename {name} yet.");
        let is_folder = match node.kind() {
            NodeKind::File(_) if node.is_linked() => return Err(link_text(&name)),
            NodeKind::File(_) => false,
            NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder => true,
            NodeKind::Solution | NodeKind::SolutionFolder | NodeKind::Project(_) | NodeKind::FailedProject => return Err(not_yet()),
            _ => return Err(format!("{name} cannot be renamed.")),
        };
        let mut container = None;
        let mut names = vec![name.as_str()];
        let mut above = node.parent().and_then(|parent| Some((parent, tree.node(parent)?)));
        while let Some((parent_id, parent)) = above {
            match parent.kind() {
                // A file can be shown under another one.
                NodeKind::File(_) => {}
                NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder => {
                    container = container.or(Some(parent_id));
                    names.push(parent.text());
                }
                NodeKind::Project(_) | NodeKind::FailedProject => {
                    let project_path = parent.path().ok_or_else(not_yet)?.clone();
                    names.push(parent.text());
                    names.reverse();
                    let path = node.path().ok_or_else(not_yet)?.clone();
                    let place = names.join("/");
                    return Ok((Self { path, is_folder, container: container.unwrap_or(parent_id), place, name }, project_path));
                }
                // The file belongs to the solution itself.
                _ => return Err(not_yet()),
            }
            above = parent.parent().and_then(|next| Some((next, tree.node(next)?)));
        }
        Err(not_yet())
    }
}

/// Why a rename was not made, for the status bar and the state of the operations.
#[derive(Debug)]
struct RenameFailure {
    /// What is told.
    failure: CreationFailure,
    /// The files that it names.
    files: Vec<PathBuf>,
}

impl SolutionExplorer {
    /// Returns whether the selected node can be renamed now (FILEOP-004, FILEOP-007).
    pub(crate) fn can_rename_here(&self, app: &App) -> bool {
        self.check_can_operate(app).is_ok() && self.item_to_rename(None, app).is_ok()
    }

    /// Returns whether the selected node is something that the solution file names, of which Rustide cannot change the name yet (FILEOP-082).
    pub(crate) fn is_part_of_solution_selected(&self) -> bool {
        self.node_to_rename(None).is_ok_and(|(tree, node_id)| is_part_of_solution(tree, node_id))
    }

    /// Returns the name that `item` gets when `typed` is typed for it. It looks only at the names and the tree, so it can be asked with every key; whether the
    /// disk has something else with the name shows when the rename begins.
    ///
    /// # Errors
    ///
    /// Returns the message that says why the name cannot be used (FILEOP-073 to FILEOP-075).
    fn check_new_name(&self, item: &RenameableItem, typed: &str) -> Result<String, String> {
        let name = item_name_of(typed).map_err(|error| error.to_string())?;
        let new_path = item.path.with_file_name(name);
        let tree = self.shown_tree().ok_or_else(|| NO_SOLUTION.to_owned())?.solution_tree();
        // Another letter case leads to the item itself where that makes no difference.
        let other = item_in(tree, item.container, &new_path).and_then(|found| tree.node(found)).filter(|found| found.path() != Some(&item.path));
        match other {
            Some(_) => Err(format!("{name} already exists here.")),
            None => Ok(name.to_owned()),
        }
    }

    /// Returns the file or folder of the node with the key `key`, or of the selected one (FILEOP-006).
    fn item_to_rename(&self, key: Option<&str>, app: &App) -> Result<RenameableItem, String> {
        let session = self.solution.read(app).session().ok_or_else(|| NO_SOLUTION.to_owned())?;
        let (tree, node_id) = self.node_to_rename(key)?;
        let (item, project_path) = RenameableItem::of_node(tree, node_id)?;
        let project = file_name(&project_path);
        match session.project_state(&project_path) {
            Some(ProjectState::Loaded(_)) => Ok(item),
            Some(ProjectState::Failed { .. } | ProjectState::Outdated { .. }) => {
                Err(format!("Nothing can be renamed in {project}, because it could not be loaded."))
            }
            Some(ProjectState::Loading) | None => Err(format!("{project} is still loading.")),
        }
    }

    /// Returns the node with the key `key`, or the selected one, with its tree.
    pub(crate) fn node_to_rename(&self, key: Option<&str>) -> Result<(&SolutionTree, NodeId), String> {
        let shown = self.shown_tree().ok_or_else(|| NO_SOLUTION.to_owned())?;
        let node_id = key.map_or_else(|| shown.selected().ok_or_else(no_selection), |known| self.find_node(known))?;
        Ok((shown.solution_tree(), node_id))
    }

    /// Gives the file or folder of the node that `arguments` name, or of the selected one, the name in `arguments`, or has the name edited in the tree when
    /// there is none (FILEOP-070, FILEOP-210). Returns the number of the operation that this started, if it did.
    pub(crate) fn rename(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let key = arguments.get("node");
        self.begin_renaming(key, arguments.get("name"), context).map_err(|reason| self.refused_renaming(key, reason, context))
    }

    /// Returns `reason`, for which the node with the key `key`, or the selected one, was not renamed, as the command's reason: it can name the item or its
    /// project, so an agent that may not use it reads another sentence (FILEOP-217).
    pub(crate) fn refused_renaming(&self, key: Option<&str>, reason: String, context: &mut Context<'_, Self>) -> String {
        let place = self.node_to_rename(key).ok().and_then(|(tree, node_id)| path_at_or_above(tree, node_id));
        CommandDispatcher::reason_naming_files(context, reason, place.into_iter().collect(), NOT_RENAMED)
    }

    /// Does what [`Self::rename`] says, for the node with the key `key` and the name `typed`.
    pub(crate) fn begin_renaming(&mut self, key: Option<&str>, typed: Option<&str>, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_can_operate(context)?;
        let item = self.item_to_rename(key, context)?;
        let access = FileAccess::now(context);
        access.check(&item.path, None)?;
        let Some(typed) = typed else {
            let (tree, node_id) = self.node_to_rename(key)?;
            let (node, stem) = tree.node(node_id).map(|node| key_and_stem(node, item.is_folder)).ok_or_else(no_selection)?;
            self.edit_name(&node, &item.name, stem, context)?;
            return Ok(None);
        };
        let name = self.check_new_name(&item, typed)?;
        if name == item.name {
            return Ok(None);
        }
        let new_path = item.path.with_file_name(&name);
        access.check(&new_path, None)?;
        Ok(Some(self.start_renaming(item, new_path, context)))
    }

    /// Starts giving `item` the path `new_path`, whose name can be used, and returns the operation's number.
    fn start_renaming(&mut self, item: RenameableItem, new_path: PathBuf, context: &mut Context<'_, Self>) -> u64 {
        let stop = Arc::default();
        let number = self.begin_operation(FileOperationKind::Rename, item.place, 1, Arc::clone(&stop), context);
        self.operations.set_target_file(item.path.clone());
        let session = self.solution.read(context).session().cloned();
        let origin = CommandDispatcher::origin(context);
        let (old_path, is_folder, old_name) = (item.path, item.is_folder, item.name);
        let named = vec![old_path.clone(), new_path.clone()];
        let planning = context.background_spawn(async move {
            let known = session.ok_or_else(|| NO_SOLUTION.to_owned())?;
            let new_name = new_path.file_name().unwrap_or_default().to_string_lossy();
            RenamePlan::new(&known, &old_path, &new_name, is_folder).map_err(|error| error.to_string())
        });
        context
            .spawn(async move |explorer, task_context| {
                let outcome = match planning.await {
                    Ok(plan) => {
                        let renaming = task_context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| rename_items(origin_app, plan, stop)));
                        match renaming.await {
                            Err(FileChangesError::GivenUp) => Err(None),
                            other => other.map_err(|error| Some(message_of(&old_name, &error))),
                        }
                    }
                    Err(message) => Err(Some(message)),
                };
                let outcome = outcome.map_err(|told| {
                    told.map(|message| RenameFailure { failure: CreationFailure { item: old_name, reason: message.clone(), message }, files: named })
                });
                task_context.update(|app| {
                    if let Some(shown) = explorer.upgrade() {
                        CommandDispatcher::run_for(app, origin, |origin_app| {
                            shown.update(origin_app, |this, end_context| this.end_renaming(outcome, end_context));
                        });
                    }
                });
            })
            .detach();
        number
    }

    /// Records how the rename ended, and says so in the status bar: with the reason when it was not made, and `None` for one that was stopped (FILEOP-180).
    fn end_renaming(&mut self, outcome: Result<(), Option<RenameFailure>>, context: &mut Context<'_, Self>) {
        match outcome {
            Ok(()) => {
                // What was said before, such as about a name that could not be used, is over.
                StatusMessage::set(context, StatusMessage::READY);
                self.operations.set_done(1);
                self.operations.finish(OperationResult::Succeeded, None);
            }
            Err(None) => {
                StatusMessage::set(context, format!("Stopped after {}.", self.operations.progress_text()));
                self.operations.finish(OperationResult::Stopped, None);
            }
            Err(Some(RenameFailure { failure, files })) => {
                StatusMessage::set_naming_files(context, failure.message.clone(), files.clone(), NOT_RENAMED);
                self.operations.fail(failure, files);
            }
        }
        context.notify();
    }
}

/// Returns whether the node `node_id` of `tree` is the solution, a solution folder, a file in one, or a project.
fn is_part_of_solution(tree: &SolutionTree, node_id: NodeId) -> bool {
    let above = |node: &SolutionNode| node.parent().and_then(|parent| tree.node(parent));
    match tree.node(node_id) {
        Some(node) if matches!(node.kind(), NodeKind::File(_)) => {
            iter::successors(Some(node), |below| above(below)).all(|ancestor| !matches!(ancestor.kind(), NodeKind::Project(_) | NodeKind::FailedProject))
        }
        Some(node) => matches!(node.kind(), NodeKind::Solution | NodeKind::SolutionFolder | NodeKind::Project(_) | NodeKind::FailedProject),
        None => false,
    }
}

/// Returns what is said of the link `name` (FILEOP-082).
fn link_text(name: &str) -> String {
    format!("{name} is a link, which has no name of its own.")
}

/// Returns what is said when the item `name` was not renamed because of `error` (FILEOP-074, FILEOP-180).
fn message_of(name: &str, error: &FileChangesError) -> String {
    match error {
        FileChangesError::Refused { refusal } => refusal.clone(),
        FileChangesError::Rename(FileRenameError::AlreadyExists { path }) => format!("{} already exists here.", file_name(path)),
        FileChangesError::Rename(FileRenameError::Name { error: reason, .. }) => reason.to_string(),
        FileChangesError::Rename(FileRenameError::Link { path }) => link_text(&file_name(path)),
        FileChangesError::Rename(FileRenameError::Failed { path, reason }) => format!("{} could not be renamed: {reason}.", file_name(path)),
        FileChangesError::Rename(FileRenameError::Document { path, reason }) => {
            format!("{name} could not be renamed, because {} {reason}.", file_name(path))
        }
        FileChangesError::NotPutBack { cause, left } => {
            let kept = left.iter().map(|file| format!(" {} {}.", file_name(&file.path), file.reason.trim_end_matches('.')));
            kept.fold(message_of(name, cause), |text, sentence| text + &sentence)
        }
        other => format!("{name} could not be renamed: {other}."),
    }
}

#[cfg(test)]
#[path = "../tests/unit/item_renaming.rs"]
mod tests;
