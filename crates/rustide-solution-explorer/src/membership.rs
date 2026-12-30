//! Exclude From Project and Include In Project, which change only the project file (FILEOP-096, FILEOP-210, FILEOP-220 to FILEOP-222).

use std::{path::PathBuf, rc::Rc, sync::Arc};

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError};
use rustide_user_interface::{CommandDispatcher, FileAccess, StatusMessage};
use rustide_workspace::{NodeId, SolutionNode};

use crate::{
    SolutionExplorer,
    explorer_commands::{EXCLUDE_FROM_PROJECT, INCLUDE_IN_PROJECT},
    explorer_tree::ExplorerTree,
    file_operations::{FileOperationKind, NOT_CHANGED_IN_PROJECT, OperationResult},
    item_creation::CreationFailure,
    membership_work::{Membership, MembershipWork},
    project_file_question::ItemProblem,
    project_item::{ProjectItem, check_loaded},
    several_nodes::SeveralNodes,
    solution_explorer::no_solution,
    tree_paths::path_at_or_above,
};

impl SolutionExplorer {
    /// Returns whether everything that is selected can be excluded or included now, as `membership` says.
    pub(crate) fn can_change_membership_here(&self, membership: Membership, app: &App) -> bool {
        if self.check_can_operate(app).is_err() {
            return false;
        }
        match self.several_nodes(app).map(SeveralNodes::common) {
            // What several nodes have in common is known already, which matters when they are very many.
            Some(common) => {
                let is_for_all = if membership == Membership::Excluded { common.can_all_be_excluded } else { common.can_all_be_included };
                is_for_all && common.are_in_loaded_projects
            }
            None => self.members_of(membership, &CommandArguments::default(), app).is_ok(),
        }
    }

    /// Does what `membership` says with the files and folders that `arguments` name, or with the selected ones. Returns the number of the operation.
    ///
    /// # Errors
    ///
    /// Returns why it cannot start. It can name one of the items or its project, so an agent that may not use them all reads another sentence (FILEOP-217).
    fn change_membership(&mut self, membership: Membership, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.begin_changing_membership(membership, arguments, context).map_err(|reason| {
            let nodes = self.nodes_or_selected(arguments).unwrap_or_default();
            let tree = self.shown_tree().map(ExplorerTree::solution_tree);
            let places = tree.map(|known| nodes.into_iter().filter_map(|node_id| path_at_or_above(known, node_id)).collect::<Vec<PathBuf>>());
            CommandDispatcher::reason_naming_files(context, reason, places.unwrap_or_default(), NOT_CHANGED_IN_PROJECT)
        })
    }

    /// Does what [`Self::change_membership`] says.
    fn begin_changing_membership(&mut self, membership: Membership, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_can_operate(context)?;
        let items = self.members_of(membership, arguments, context)?;
        let access = FileAccess::now(context);
        items.iter().flat_map(|item| [&item.path, &item.project_path]).try_for_each(|path| access.check(path, None))?;
        // Where the folder of a project leads can be known already. If not, the operation finds it out.
        let solution = self.solution.read(context);
        items
            .iter()
            .filter_map(|item| Some((item, solution.place_of_project(&item.project_path)?)))
            .try_for_each(|(item, place)| access.check(&item.project_path, Some(place)))?;
        Ok(self.start_changing_membership(membership, items, context))
    }

    /// Returns the files and folders that `arguments` name, or the selected ones.
    ///
    /// # Errors
    ///
    /// Returns why one of them cannot be excluded or included.
    fn members_of(&self, membership: Membership, arguments: &CommandArguments, app: &App) -> Result<Vec<ProjectItem>, String> {
        let session = self.solution.read(app).session().ok_or_else(no_solution)?;
        let tree = self.shown_tree().ok_or_else(no_solution)?.solution_tree();
        let mut loaded: Option<PathBuf> = None;
        let item_of = |node_id: NodeId| {
            let node = tree.node(node_id);
            let name = node.map_or_default(SolutionNode::text);
            let done = membership.done();
            let item = ProjectItem::of_node(tree, node_id).ok().filter(|item| !item.is_link).ok_or_else(|| format!("{name} cannot be {done}."))?;
            let is_excluded = node.is_some_and(SolutionNode::is_excluded);
            match membership {
                Membership::Excluded if is_excluded => return Err(format!("{name} is not in the project.")),
                Membership::Included if !is_excluded => return Err(format!("{name} is in the project already.")),
                Membership::Excluded | Membership::Included => {}
            }
            // Very many items are mostly of the same project.
            if loaded.as_ref() != Some(&item.project_path) {
                check_loaded(session, &item.project_path, done)?;
                loaded = Some(item.project_path.clone());
            }
            Ok(item)
        };
        self.nodes_or_selected(arguments)?.into_iter().map(item_of).collect()
    }

    /// Starts to do what `membership` says with `items`, and returns the operation's number.
    fn start_changing_membership(&mut self, membership: Membership, items: Vec<ProjectItem>, context: &mut Context<'_, Self>) -> u64 {
        let stop = Arc::default();
        let kind = match membership {
            Membership::Excluded => FileOperationKind::ExcludeFromProject,
            Membership::Included => FileOperationKind::IncludeInProject,
        };
        let count = items.len();
        let target = if let [one] = items.as_slice() { one.place.clone() } else { format!("{count} items") };
        let number = self.begin_operation(kind, target.clone(), count, Arc::clone(&stop), context);
        if let [one] = items.as_slice() {
            self.operations.set_target_file(one.path.clone());
        }
        let origin = CommandDispatcher::origin(context);
        let work = MembershipWork::new(self.solution.clone(), membership, items, (stop, origin));
        context
            .spawn(async move |explorer, task_context| {
                let (done, outcome) = work.run(task_context).await;
                task_context.update(|app| {
                    let Some(shown) = explorer.upgrade() else { return };
                    CommandDispatcher::run_for(app, origin, |origin_app| {
                        shown.update(origin_app, |this, end_context| this.end_changing_membership(&target, (done, outcome), work.files(), end_context));
                    });
                });
            })
            .detach();
        number
    }

    /// Records how the operation on `target` ended after so many items were `done`, and says so in the status bar. It is about `files`.
    fn end_changing_membership(
        &mut self,
        target: &str,
        (done, outcome): (usize, Result<(), ItemProblem>),
        files: Vec<PathBuf>,
        context: &mut Context<'_, Self>,
    ) {
        self.operations.set_done(done);
        match outcome {
            Ok(()) => {
                StatusMessage::set(context, StatusMessage::READY);
                self.operations.finish(OperationResult::Succeeded, None);
            }
            Err(ItemProblem::Stopped) => self.end_stopped(context),
            Err(ItemProblem::Refused { message, file }) => {
                let item = target.rsplit('/').next().unwrap_or(target).to_owned();
                let named: Vec<PathBuf> = files.into_iter().chain(file).collect();
                StatusMessage::set_naming_files(context, message.clone(), named.clone(), NOT_CHANGED_IN_PROJECT);
                self.operations.fail(CreationFailure { item, reason: message.clone(), message }, named);
            }
        }
        context.notify();
    }
}

/// Registers `command` when it is Exclude From Project or Include In Project, acting on `explorer`.
pub(crate) fn register_membership(command: &Command, explorer: &Entity<SolutionExplorer>, app: &mut App) -> Option<Result<(), CommandError>> {
    let membership = [(EXCLUDE_FROM_PROJECT, Membership::Excluded), (INCLUDE_IN_PROJECT, Membership::Included)]
        .into_iter()
        .find(|(id, _)| *id == command.id)
        .map(|(_, membership)| membership)?;
    let changing = explorer.clone();
    let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        changing.update(run_app, |this, context| this.change_membership(membership, arguments, context))
    });
    Some(CommandDispatcher::register_starting(app, command.clone(), handler))
}
