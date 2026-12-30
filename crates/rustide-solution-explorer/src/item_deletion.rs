//! Deleting files and folders in the Solution Explorer: which nodes stand for one, and the operation (FILEOP-050 to FILEOP-057, FILEOP-141 to FILEOP-143,
//! FILEOP-210).
//!
//! What can be told from the tree is checked at once. Everything that asks the disk runs in the background (AGENTS.md rule 24), and so does the question, which
//! needs what the disk says. The operation keeps whoever started it, so that an agent's operation counts as the agent's to its end (MCPOPTIONS-055).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Context};
use rustide_commands::CommandArguments;
use rustide_user_interface::{CommandDispatcher, DeletionError, FileAccess, StatusMessage};
use rustide_workspace::{NodeId, NodeKind, SolutionNode, SolutionTree};

use crate::{
    SolutionExplorer,
    deletion_work::{DeletionReport, DeletionWork},
    explorer_tree::ExplorerTree,
    file_operations::{FileOperationKind, NOT_DELETED, OperationResult, target_of_several},
    item_creation::CreationFailure,
    project_file_question::ItemProblem,
    project_item::{NoProjectItem, ProjectItem, check_loaded},
    reference_change::file_name,
    several_nodes::{CommonRemoval, SeveralNodes},
    solution_explorer::{no_selection, no_solution},
    tree_paths::path_at_or_above,
};

impl SolutionExplorer {
    /// Returns whether everything that is selected can be deleted now (FILEOP-004, FILEOP-007, FILEOP-141).
    pub(crate) fn can_delete_here(&self, app: &App) -> bool {
        if self.check_can_operate(app).is_err() {
            return false;
        }
        match self.several_nodes(app).map(SeveralNodes::common) {
            Some(common) => common.removal == CommonRemoval::Delete && common.are_in_loaded_projects,
            None => self.nodes_or_selected(&CommandArguments::default()).and_then(|nodes| self.items_to_delete(&nodes, app)).is_ok(),
        }
    }

    /// Deletes the files and folders of the nodes that `arguments` name, or of the selected ones, once somebody has agreed (FILEOP-050, FILEOP-210). Returns
    /// the number of the operation.
    pub(crate) fn delete(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.begin_deleting(arguments, context).map_err(|reason| self.refused_removing(arguments, reason, context))
    }

    /// Returns `reason`, for which nothing was deleted or removed of what `arguments` name, as the command's reason: it can name one of the items or its
    /// project, so an agent that may not use them all reads another sentence (FILEOP-217).
    pub(crate) fn refused_removing(&self, arguments: &CommandArguments, reason: String, context: &mut Context<'_, Self>) -> String {
        let nodes = self.nodes_or_selected(arguments).unwrap_or_default();
        let tree = self.shown_tree().map(ExplorerTree::solution_tree);
        let places = tree.map_or_default(|known| nodes.iter().filter_map(|node_id| path_at_or_above(known, *node_id)).collect());
        CommandDispatcher::reason_naming_files(context, reason, places, NOT_DELETED)
    }

    /// Does what [`Self::delete`] says.
    fn begin_deleting(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_can_operate(context)?;
        let nodes = self.nodes_or_selected(arguments)?;
        let items = self.items_to_delete(&nodes, context)?;
        let access = FileAccess::now(context);
        items.iter().try_for_each(|item| access.check(&item.path, None))?;
        let solution_path = self.solution.read(context).session().ok_or_else(no_solution)?.solution().path().to_path_buf();
        let shown_under = self.shown_tree().map_or_default(|shown| files_shown_under(shown.solution_tree(), &nodes));
        Ok(self.start_deleting(items, shown_under, solution_path, context))
    }

    /// Returns the files and folders that `nodes` stand for.
    ///
    /// # Errors
    ///
    /// Returns why one of them cannot be deleted (FILEOP-007, FILEOP-011).
    fn items_to_delete(&self, nodes: &[NodeId], app: &App) -> Result<Vec<ProjectItem>, String> {
        let session = self.solution.read(app).session().ok_or_else(no_solution)?;
        let tree = self.shown_tree().ok_or_else(no_solution)?.solution_tree();
        let mut loaded: Option<PathBuf> = None;
        let item_of = |node_id: &NodeId| {
            let name = tree.node(*node_id).map_or_default(SolutionNode::text);
            let item = ProjectItem::of_node(tree, *node_id).map_err(|reason| match reason {
                NoProjectItem::Gone => no_selection(),
                NoProjectItem::OfSolution => format!("Rustide cannot remove {name} from the solution yet."),
                NoProjectItem::Other => format!("{name} cannot be deleted."),
            })?;
            if item.is_link {
                return Err(format!("{name} is a link, so it can be removed from the project and not deleted."));
            }
            // Very many items are mostly of the same project.
            if loaded.as_ref() != Some(&item.project_path) {
                check_loaded(session, &item.project_path, "deleted")?;
                loaded = Some(item.project_path.clone());
            }
            Ok(item)
        };
        nodes.iter().map(item_of).collect()
    }

    /// Starts the deletion of `items` of the solution at `solution_path`, under which the tree shows the files `shown_under`, and returns its number.
    fn start_deleting(&mut self, items: Vec<ProjectItem>, shown_under: Vec<PathBuf>, solution_path: PathBuf, context: &mut Context<'_, Self>) -> u64 {
        let stop = Arc::default();
        let target = if let [one] = items.as_slice() { one.place.clone() } else { target_of_several(items.iter().map(|item| item.name.clone())) };
        let number = self.begin_operation(FileOperationKind::Delete, target, items.len(), Arc::clone(&stop), context);
        self.operations.set_target_items(items.iter().map(|item| &item.path));
        let origin = CommandDispatcher::origin(context);
        let work = DeletionWork {
            explorer: context.weak_entity(),
            solution: self.solution.clone(),
            solution_path,
            items: items.into_iter().map(|item| (item.path, item.is_folder)).collect(),
            shown_under,
            stop,
            origin,
        };
        context
            .spawn(async move |explorer, task_context| {
                let outcome = work.run(task_context).await;
                task_context.update(|app| {
                    if let Some(shown) = explorer.upgrade() {
                        CommandDispatcher::run_for(app, origin, |origin_app| {
                            shown.update(origin_app, |this, end_context| this.end_deleting(&work.items, outcome, end_context));
                        });
                    }
                });
            })
            .detach();
        number
    }

    /// Records that the running operation begins to change `total` items.
    pub(crate) fn begin_changing(&mut self, total: usize, context: &mut Context<'_, Self>) {
        self.operations.begin(total);
        self.count_made(0, context);
    }

    /// Records how the deletion of `items` ended, and says so in the status bar (FILEOP-143, FILEOP-180). What is left of several items stays selected, since
    /// the tree still has it, and beside what is gone the next row is selected (FILEOP-054).
    fn end_deleting(&mut self, items: &[(PathBuf, bool)], outcome: Result<DeletionReport, ItemProblem>, context: &mut Context<'_, Self>) {
        match outcome {
            Ok(report) if !report.failed.is_empty() => {
                self.operations.set_done(report.deleted_count);
                let files: Vec<PathBuf> = report.failed.iter().map(|(path, _)| path.clone()).collect();
                let has_folder = items.iter().any(|(_, is_folder)| *is_folder);
                StatusMessage::set_naming_files(context, message_of_failures(&report, has_folder), files.clone(), NOT_DELETED);
                self.operations.fail_several(report.failed.iter().map(failure_of).collect(), files);
            }
            Ok(report) => {
                self.operations.set_done(report.deleted_count);
                if report.is_stopped {
                    self.end_stopped(context);
                } else {
                    // What was said before, such as about an item that could not be deleted, is over.
                    StatusMessage::set(context, StatusMessage::READY);
                    self.operations.finish(OperationResult::Succeeded, None);
                }
            }
            Err(ItemProblem::Stopped) => self.end_stopped(context),
            Err(ItemProblem::Refused { message, file }) => {
                let files = items.iter().map(|(path, _)| path.clone()).chain(file).collect();
                let item = if let [(path, _)] = items { file_name(path) } else { format!("{} items", items.len()) };
                self.end_refused(item, message, files, context);
            }
        }
        context.notify();
    }

    /// Records that the running operation was stopped, and says how far it came.
    pub(crate) fn end_stopped(&mut self, context: &mut Context<'_, Self>) {
        StatusMessage::set(context, format!("Stopped after {}.", self.operations.progress_text()));
        self.operations.finish(OperationResult::Stopped, None);
    }

    /// Records that nothing was done with `item` for the reason `message`, and says so. Both name `files`.
    pub(crate) fn end_refused(&mut self, item: String, message: String, files: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        StatusMessage::set_naming_files(context, message.clone(), files.clone(), NOT_DELETED);
        self.operations.fail(CreationFailure { item, reason: message.clone(), message }, files);
    }
}

/// Returns the files that `tree` shows under those of `nodes` that are files (FILEOP-055).
fn files_shown_under(tree: &SolutionTree, nodes: &[NodeId]) -> Vec<PathBuf> {
    let files = nodes.iter().filter_map(|node_id| tree.node(*node_id)).filter(|node| matches!(node.kind(), NodeKind::File(_)));
    files.flat_map(SolutionNode::children).filter_map(|child| tree.node(*child)?.path().cloned()).collect()
}

/// Returns `failed`, an item that could not be deleted and the reason, as the state tells it.
fn failure_of(failed: &(PathBuf, DeletionError)) -> CreationFailure {
    let (path, error) = failed;
    CreationFailure { item: file_name(path), reason: sentence_of(path, error), message: sentence_of(path, error) }
}

/// Returns the sentence that says why the file or folder at `path` stayed.
fn sentence_of(path: &Path, error: &DeletionError) -> String {
    let name = file_name(path);
    if *error == DeletionError::EntriesLost { format!("{name} was written, but {error}.") } else { format!("{name} could not be deleted, because {error}.") }
}

/// Returns what the status bar says of `report`, in which something failed, about files only unless `has_folder` (FILEOP-143).
fn message_of_failures(report: &DeletionReport, has_folder: bool) -> String {
    let is_lost = |failed: &&(PathBuf, DeletionError)| failed.1 == DeletionError::EntriesLost;
    let stayed: Vec<_> = report.failed.iter().filter(|failed| !is_lost(failed)).collect();
    let lost = report.failed.iter().filter(is_lost).map(|(path, error)| sentence_of(path, error));
    let first = stayed.first().map(|(path, error)| {
        if report.item_count == 1 {
            return sentence_of(path, error);
        }
        let noun = if has_folder { "items" } else { "files" };
        let count = stayed.len().min(report.item_count);
        format!("{count} of {} {noun} could not be deleted: {}, because {error}.", report.item_count, file_name(path))
    });
    first.into_iter().chain(lost).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
#[path = "../tests/unit/item_deletion.rs"]
mod tests;
