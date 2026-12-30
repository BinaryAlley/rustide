//! The commands that move, copy and link files and folders into a project without the clipboard, which is what a drop does (FILEOP-152, FILEOP-153,
//! FILEOP-210).

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, Context, Entity};
use rustide_commands::{AgentPermission, Command, CommandArguments, CommandError, CommandId, split_list_argument};
use rustide_platform::is_same_path;
use rustide_user_interface::{CommandDispatcher, DropEffect, Evaluations, FileAccess, InOwnFolder, RENAME_AND_MOVE_FILES, TransferKind, WantedTransfer};
use rustide_workspace::{EvaluationWork, SolutionTree};

use crate::{
    SolutionExplorer,
    explorer_commands::{COPY_TO, LINK_TO, MOVE_TO},
    explorer_tree::ExplorerTree,
    file_operations::{FileOperationKind, NOT_ADDED},
    item_pasting::{ExistingItem, TransferSource, check_full_paths, pasted_transfer},
    new_item_place::NewItemPlace,
    project_file_question::ItemProblem,
    solution_explorer::no_solution,
    transfer_work::TransferWords,
    tree_paths::path_at_or_above,
};

/// Files and folders that a command has named, with what becomes of them.
#[derive(Debug)]
pub(crate) struct NamedItems {
    /// The files and folders.
    paths: Vec<PathBuf>,
    /// Whether they stay where they are too.
    kind: TransferKind,
    /// Those of them that a project only links to and of which only the entry moves, each with the file of that project.
    links: Vec<(PathBuf, PathBuf)>,
    /// Whether they were named as nodes of the tree or by their paths.
    origin: ItemsOrigin,
    /// The solution.
    tree: Arc<SolutionTree>,
}

/// How files and folders were named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemsOrigin {
    /// As nodes of the tree.
    Tree,
    /// By their full paths, as those from the file manager are.
    Disk,
}

impl NamedItems {
    /// Returns the files and folders.
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// Returns what bringing them to `place` means. A message says that something cannot be `done`, such as "moved". This reads the disk, so it belongs on a
    /// background thread.
    ///
    /// # Errors
    ///
    /// Returns that one of them belongs to the solution itself (FILEOP-129), or cannot be linked there.
    pub(crate) fn wanted_in(self, place: &NewItemPlace, done: &str) -> Result<WantedTransfer, ItemProblem> {
        if self.origin == ItemsOrigin::Tree || self.kind == TransferKind::Move {
            return pasted_transfer(place, &self.tree, (self.paths, self.kind), self.links, done);
        }
        // As with Existing Item, what lies there already becomes part of the project (FILEOP-153). A folder has no entry of its own that it could get.
        let is_folder_there =
            |path: &Path| path.parent().is_some_and(|parent| is_same_path(parent, place.folder())) && fs::metadata(path).is_ok_and(|found| found.is_dir());
        Ok(WantedTransfer {
            project: place.project_path().to_path_buf(),
            folder: place.folder().to_path_buf(),
            items: self.paths.into_iter().filter(|path| !is_folder_there(path)).map(|path| (path, TransferKind::Copy)).collect(),
            links: Vec::new(),
            in_own_folder: InOwnFolder::BecomesPart,
        })
    }
}

impl SolutionExplorer {
    /// Starts to do `effect` with the files and folders that `arguments` name, or with the selected ones, in the project or folder that they name as the
    /// target. Returns the number of the operation.
    ///
    /// # Errors
    ///
    /// Returns why it cannot start.
    fn transfer_to(&mut self, effect: DropEffect, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.begin_transfer_to(effect, arguments, context).map_err(|reason| {
            let tree = self.shown_tree().map(ExplorerTree::solution_tree);
            let target = arguments.get("target").and_then(|key| self.find_node(key).ok());
            let nodes = self.nodes_or_selected(arguments).unwrap_or_default().into_iter().chain(target);
            let places = tree.map_or_default(|known| nodes.filter_map(|node_id| path_at_or_above(known, node_id)).collect::<Vec<PathBuf>>());
            let named = arguments.get("paths").and_then(|list| split_list_argument(list).ok()).unwrap_or_default();
            CommandDispatcher::reason_naming_files(context, reason, places.into_iter().chain(named.into_iter().map(PathBuf::from)).collect(), NOT_ADDED)
        })
    }

    /// Does what [`Self::transfer_to`] says.
    fn begin_transfer_to(&mut self, effect: DropEffect, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let place = self.check_place(Some(arguments.get("target").unwrap_or_default()), context)?;
        let source = self.source_of(effect, arguments, context)?;
        Ok(self.start_bringing(kind_of(effect), place, (words_of(effect), source), context))
    }

    /// Returns the files and folders that `arguments` name, or the selected ones, for `effect`.
    ///
    /// # Errors
    ///
    /// Returns that something else than files and folders is named, or something that whoever runs the command may not use.
    fn source_of(&self, effect: DropEffect, arguments: &CommandArguments, app: &App) -> Result<TransferSource, String> {
        let tree = Arc::clone(self.shown_tree().ok_or_else(no_solution)?.solution_tree());
        let kind = if effect == DropEffect::Move { TransferKind::Move } else { TransferKind::Copy };
        let items = if let Some(list) = arguments.get("paths") {
            if arguments.get("node").is_some() || arguments.get("nodes").is_some() {
                return Err("paths cannot be given together with node or nodes".to_owned());
            }
            let paths: Vec<PathBuf> = split_list_argument(list)?.into_iter().map(PathBuf::from).collect();
            check_full_paths(&paths)?;
            NamedItems { paths, kind, links: Vec::new(), origin: ItemsOrigin::Disk, tree }
        } else {
            let (paths, links) = self.items_to_copy(&self.nodes_or_selected(arguments)?, kind == TransferKind::Move)?.into_files_and_links();
            // A copy of a link is one of the file that it leads to.
            let links = if kind == TransferKind::Move { links } else { Vec::new() };
            NamedItems { paths, kind, links, origin: ItemsOrigin::Tree, tree }
        };
        let access = FileAccess::now(app);
        items.paths.iter().try_for_each(|path| access.check(path, None))?;
        Ok(if effect == DropEffect::Link { TransferSource::Chosen(items.paths, ExistingItem::Linked) } else { TransferSource::Named(items) })
    }

    /// Returns what an agent needs now to have something brought to the target that `arguments` name, because its project is evaluated again afterwards
    /// (MCPOPTIONS-061). Whether the build reads one of the files is looked at in the background, once they are known.
    fn needs_of_transfer(&self, arguments: &CommandArguments, app: &App) -> Vec<&'static AgentPermission> {
        let Ok((_, place)) = self.place_for_files(Some(arguments.get("target").unwrap_or_default()), app) else { return Vec::new() };
        Evaluations::further_needs(app, EvaluationWork::Project(place.project_path().to_path_buf()))
    }
}

/// Returns the command that does `effect`.
pub(crate) const fn command_for(effect: DropEffect) -> CommandId {
    match effect {
        DropEffect::Move => MOVE_TO,
        DropEffect::Copy => COPY_TO,
        DropEffect::Link => LINK_TO,
    }
}

/// Registers `command` when it is one that brings files to a target without the clipboard, acting on `explorer`.
pub(crate) fn register_transferring(command: &Command, explorer: &Entity<SolutionExplorer>, app: &mut App) -> Option<Result<(), CommandError>> {
    let effect = [DropEffect::Move, DropEffect::Copy, DropEffect::Link].into_iter().find(|effect| command_for(*effect) == command.id)?;
    let transferring = explorer.clone();
    let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        transferring.update(run_app, |this, context| this.transfer_to(effect, arguments, context))
    });
    Some(CommandDispatcher::register_starting(app, command.clone(), handler))
}

/// Says when the commands that bring files to a target can run in `explorer`, and what an agent needs for them.
pub(crate) fn limit_transferring(explorer: &Entity<SolutionExplorer>, app: &mut App) {
    for id in [MOVE_TO, COPY_TO, LINK_TO] {
        let (checked, enabled, needing) = (explorer.clone(), explorer.clone(), explorer.clone());
        CommandDispatcher::set_run_check(app, id, Rc::new(move |asked_app| checked.read(asked_app).check_can_operate(asked_app)));
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| enabled.read(enabled_app).check_can_operate(enabled_app).is_ok()));
        let needs = Rc::new(move |arguments: &CommandArguments, needs_app: &App| Ok(needing.read(needs_app).needs_of_transfer(arguments, needs_app)));
        if id == MOVE_TO {
            CommandDispatcher::set_further_agent_needs(app, id, needs);
        } else {
            CommandDispatcher::set_agent_needs(app, id, needs);
        }
    }
}

/// Returns the kind of the operation that does `effect`.
const fn kind_of(effect: DropEffect) -> FileOperationKind {
    match effect {
        DropEffect::Move => FileOperationKind::MoveTo,
        DropEffect::Copy => FileOperationKind::CopyTo,
        DropEffect::Link => FileOperationKind::LinkTo,
    }
}

/// Returns how `effect` is told.
const fn words_of(effect: DropEffect) -> TransferWords {
    match effect {
        DropEffect::Move => TransferWords { title: "Move", done: "moved", needs: &[&RENAME_AND_MOVE_FILES] },
        DropEffect::Copy => TransferWords { title: "Copy", done: "copied", needs: &[] },
        DropEffect::Link => TransferWords { title: "Link", done: "linked", needs: &[] },
    }
}
