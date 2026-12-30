//! Taking files out of a project that only links to them, with Remove (FILEOP-007, FILEOP-141, FILEOP-170). The files stay on the disk, so nobody is asked.

use std::{path::PathBuf, sync::Arc};

use gpui::{App, Context};
use rustide_commands::CommandArguments;
use rustide_user_interface::{CommandDispatcher, FileAccess, StatusMessage};
use rustide_workspace::NodeId;

use crate::{
    SolutionExplorer,
    file_operations::{FileOperationKind, OperationResult, target_of_several},
    link_removal_work::LinkRemovalWork,
    project_file_question::ItemProblem,
    project_item::{ProjectItem, check_loaded},
    several_nodes::CommonRemoval,
    solution_explorer::no_solution,
};

impl SolutionExplorer {
    /// Returns whether everything that `arguments` name, or that is selected, is a file that a project links to.
    pub(crate) fn are_links(&self, arguments: &CommandArguments) -> bool {
        let Some(shown) = self.shown_tree() else { return false };
        let is_link = |node_id: &NodeId| ProjectItem::of_node(shown.solution_tree(), *node_id).is_ok_and(|item| item.is_link);
        self.nodes_or_selected(arguments).is_ok_and(|nodes| nodes.iter().all(is_link))
    }

    /// Returns whether files are selected that can be taken out of their projects now.
    pub(crate) fn can_remove_links_here(&self, app: &App) -> bool {
        // What several nodes have in common is known already, which matters when they are very many.
        if self.several_nodes(app).is_some_and(|several| several.common().removal != CommonRemoval::Remove) {
            return false;
        }
        let arguments = CommandArguments::default();
        self.check_can_operate(app).is_ok() && self.are_links(&arguments) && self.links_of(&arguments, app).is_ok()
    }

    /// Takes the linked files that `arguments` name, or the selected ones, out of their projects. Returns the number of the operation.
    pub(crate) fn remove_links(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.begin_removing_links(arguments, context).map_err(|reason| self.refused_removing(arguments, reason, context))
    }

    /// Does what [`Self::remove_links`] says.
    fn begin_removing_links(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_can_operate(context)?;
        let links = self.links_of(arguments, context)?;
        let access = FileAccess::now(context);
        // Only the entry goes, so where the file lies does not matter (FILEOP-212).
        links.iter().try_for_each(|link| access.check(&link.project_path, None))?;
        Ok(self.start_removing_links(links, context))
    }

    /// Returns the linked files that `arguments` name, or the selected ones.
    ///
    /// # Errors
    ///
    /// Returns why one of them cannot be removed.
    fn links_of(&self, arguments: &CommandArguments, app: &App) -> Result<Vec<ProjectItem>, String> {
        let session = self.solution.read(app).session().ok_or_else(no_solution)?;
        let tree = self.shown_tree().ok_or_else(no_solution)?.solution_tree();
        let link_of = |node_id: NodeId| {
            let link = ProjectItem::of_node(tree, node_id).map_err(|_| "Only links can be removed together.".to_owned())?;
            check_loaded(session, &link.project_path, "removed").map(|()| link)
        };
        self.nodes_or_selected(arguments)?.into_iter().map(link_of).collect()
    }

    /// Starts to take `links` out of their projects, and returns the operation's number.
    fn start_removing_links(&mut self, links: Vec<ProjectItem>, context: &mut Context<'_, Self>) -> u64 {
        let stop = Arc::default();
        let target = if let [one] = links.as_slice() { one.place.clone() } else { target_of_several(links.iter().map(|link| link.name.clone())) };
        let number = self.begin_operation(FileOperationKind::RemoveLinks, target.clone(), links.len(), Arc::clone(&stop), context);
        self.operations.set_target_items(links.iter().map(|link| &link.path));
        let origin = CommandDispatcher::origin(context);
        let count = links.len();
        let work = LinkRemovalWork::new(self.solution.clone(), links, stop, origin);
        context
            .spawn(async move |explorer, task_context| {
                let (done, outcome) = work.run(task_context).await;
                task_context.update(|app| {
                    let Some(shown) = explorer.upgrade() else { return };
                    CommandDispatcher::run_for(app, origin, |origin_app| {
                        shown.update(origin_app, |this, end_context| this.end_removing_links((target, count), (done, outcome), work.files(), end_context));
                    });
                });
            })
            .detach();
        number
    }

    /// Records how the removal of `target`, `count` links, ended after so many `done`, and says so in the status bar. It is about `files`.
    fn end_removing_links(
        &mut self,
        (target, count): (String, usize),
        (done, outcome): (usize, Result<(), ItemProblem>),
        files: Vec<PathBuf>,
        context: &mut Context<'_, Self>,
    ) {
        self.operations.set_done(done);
        match outcome {
            Ok(()) => {
                self.operations.set_done(count);
                StatusMessage::set(context, StatusMessage::READY);
                self.operations.finish(OperationResult::Succeeded, None);
            }
            Err(ItemProblem::Stopped) => self.end_stopped(context),
            Err(ItemProblem::Refused { message, file }) => {
                let item = target.rsplit('/').next().unwrap_or(&target).to_owned();
                self.end_refused(item, message, files.into_iter().chain(file).collect(), context);
            }
        }
        context.notify();
    }
}
