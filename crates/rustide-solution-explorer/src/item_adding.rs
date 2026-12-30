//! Adding files and folders in the Solution Explorer: where they go, the dialog's state, and the operation that makes them (FILEOP-001 to FILEOP-032).
//!
//! What can be told from the names and the project is checked at once. Everything that asks the disk runs in the background (AGENTS.md rule 24). The operation
//! keeps whoever started it, so that an agent's operation counts as the agent's to its end (MCPOPTIONS-055).

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Task, WeakEntity};
use rustide_commands::{AgentPermission, CommandArguments, CommandId, CommandOrigin};
use rustide_editor_view::new_file_contents_for;
use rustide_platform::PathSet;
use rustide_user_interface::{
    CommandDispatcher, DialogError, Evaluations, FileAccess, OPEN_FILE, OPEN_SOLUTIONS, SolutionEvent, StatusMessage, SystemEncoding, ToolWindowInUse,
    active_document,
};
use rustide_workspace::{AgentChange, EvaluationWork, NewItem, NodeId, NodeKey, SolutionNode, SolutionTree};

use crate::{
    SolutionExplorer,
    explorer_commands::{ADD_NEW_FOLDER, CONFIRM_NEW_ITEM},
    explorer_tree::ExplorerTree,
    file_operations::{FileOperationKind, NOT_ADDED, OperationResult},
    item_creation::{CreationEnd, CreationFailure, ItemCreation, WantedItems, first_free_name, first_taken},
    new_item_dialog::NewItemDialog,
    new_item_form::{NewItemForm, parse_items},
    new_item_place::NewItemPlace,
    tree_paths::{file_in, file_of_a_project, folders_below, items_in, names_in, path_at_or_above},
};

/// How long an operation runs before the progress line shows (FILEOP-004).
const PROGRESS_DELAY: Duration = Duration::from_millis(500);

/// Why nothing can be added.
const NO_SOLUTION: &str = "No solution is open.";

/// Why nothing can be added while an operation runs (FILEOP-004).
const OPERATION_RUNS: &str = "Another operation on files is still running.";

/// Why nothing can be stopped (FILEOP-213).
const NO_OPERATION: &str = "No operation on files is running.";

/// What running a command that would open the dialog says while it is open (FILEOP-032).
const DIALOG_IS_OPEN: &str = "The dialog for a new item is open already.";

/// What the commands of the dialog say while it is closed.
const NO_DIALOG: &str = "The dialog for a new item is not open.";

/// How what was just added is found in the tree, once the tree has it.
#[derive(Debug)]
pub(crate) struct NewSelection {
    /// The folders of all new files, as their names from the node that they were added to, so that every one of the files can be seen.
    folders_to_expand: BTreeSet<Vec<String>>,
    /// The key of the node it was added to.
    place: NodeKey,
    /// The folders from there to the item that is selected.
    folders: Vec<String>,
    /// The file that is selected, or `None` when the last folder is the new item.
    file: Option<PathBuf>,
    /// Whether its name is edited once it is selected (FILEOP-030).
    edits_name: bool,
    /// Files and folders directly in the place that are selected together instead, once the tree has one of them (FILEOP-127).
    items: PathSet,
}

impl NewSelection {
    /// Returns the selection of `items`, which are files and folders directly in the node with the key `place`.
    pub(crate) fn of_items(place: NodeKey, items: Vec<PathBuf>) -> Self {
        let items = items.into_iter().collect();
        Self { folders_to_expand: BTreeSet::new(), place, folders: Vec::new(), file: None, edits_name: false, items }
    }

    /// Returns the nodes of the files and folders that are selected together, as far as `tree` has them.
    fn nodes_in(&self, tree: &SolutionTree) -> Vec<NodeId> {
        tree.find(&self.place).map(|place| items_in(tree, place, &self.items)).unwrap_or_default()
    }
}

impl SolutionExplorer {
    /// Returns why no operation on files can start now, if that is so (FILEOP-004).
    pub(crate) fn check_can_operate(&self, app: &App) -> Result<(), String> {
        if self.solution.read(app).session().is_none() {
            Err(NO_SOLUTION.to_owned())
        } else if self.operations.is_running() {
            Err(OPERATION_RUNS.to_owned())
        } else {
            Ok(())
        }
    }

    /// Returns why a new item cannot be added now, if that is so, whatever it is and wherever it would go (FILEOP-032).
    pub(crate) fn check_can_add_item(&self, app: &App) -> Result<(), String> {
        self.check_can_operate(app)?;
        if self.new_item.is_some() { Err(DIALOG_IS_OPEN.to_owned()) } else { Ok(()) }
    }

    /// Returns whether a new item can be added where the user works now: to the selected node, or the folder of the active document (FILEOP-011).
    pub(crate) fn can_add_item_here(&self, app: &App) -> bool {
        self.check_can_add_item(app).is_ok() && self.place_to_add_to(None, app).is_ok_and(|place| place.check_first_file().is_ok())
    }

    /// Returns whether a new folder can be added where the user works now.
    pub(crate) fn can_add_folder_here(&self, app: &App) -> bool {
        self.check_can_operate(app).is_ok() && self.place_to_add_to(None, app).is_ok_and(|place| place.check(&first_folder()).is_ok())
    }

    /// Returns why the dialog's Add button does nothing now, if that is so. An agent that may not use the folder is told only that (FILEOP-217).
    pub(crate) fn check_can_confirm(&self, app: &App) -> Result<(), String> {
        let form = self.new_item.as_ref().ok_or_else(|| NO_DIALOG.to_owned())?;
        form.place().check_folder(&FileAccess::now(app))?;
        self.check_can_operate(app)?;
        form.check_can_add()
    }

    /// Returns where a command adds to: the node whose key is `key`, or else where the user works. That is the folder of the active document while a document
    /// has the focus and is in the tree, and otherwise the selected node, which is also the one that a context menu was opened on (FILEOP-006, FILEOP-020).
    fn place_to_add_to(&self, key: Option<&str>, app: &App) -> Result<NewItemPlace, String> {
        let session = self.solution.read(app).session().ok_or_else(|| NO_SOLUTION.to_owned())?;
        let (tree, node_id) = self.node_to_add_to(key, app)?;
        NewItemPlace::of_node(tree, session, node_id)
    }

    /// Returns the node that [`Self::place_to_add_to`] is about, with its tree.
    fn node_to_add_to(&self, key: Option<&str>, app: &App) -> Result<(&Arc<SolutionTree>, NodeId), String> {
        if key.is_none()
            && let Some(found) = self.node_of_active_document(app)
        {
            return Ok(found);
        }
        let shown = self.shown_tree().ok_or_else(|| NO_SOLUTION.to_owned())?;
        let node_id = match key {
            Some(key) => self.find_node(key)?,
            None => shown.only_selected()?,
        };
        Ok((shown.solution_tree(), node_id))
    }

    /// Returns `reason`, for which nothing was added to the node with the key `key`, or where the user works, as the command's reason: it can name the item or
    /// the project, so an agent that may not use the place reads another sentence (FILEOP-217).
    fn refused_adding(&self, key: Option<&str>, reason: String, context: &mut Context<'_, Self>) -> String {
        let place = self.node_to_add_to(key, context).ok().and_then(|(tree, node_id)| path_at_or_above(tree, node_id));
        CommandDispatcher::reason_naming_files(context, reason, place.into_iter().collect(), NOT_ADDED)
    }

    /// Returns what an agent needs to add what the command `id` with `arguments` names: Open Solutions for a file that the build reads, and for every item once
    /// an agent has written what the project is made from, because the project is evaluated again afterwards (MCPOPTIONS-061). A command that cannot add
    /// anything, or that opens the dialog only, needs nothing.
    pub(crate) fn needs_to_add(&self, id: CommandId, arguments: &CommandArguments, app: &App) -> Vec<&'static AgentPermission> {
        let wanted = if id == CONFIRM_NEW_ITEM {
            self.new_item.as_ref().map(|form| (form.place().clone(), form.items().to_vec()))
        } else {
            let name = arguments.get("name");
            let items = if id == ADD_NEW_FOLDER {
                name.map_or_else(|| Some(first_folder()), |folder| NewItem::folder(folder).ok().map(|item| vec![item]))
            } else {
                name.and_then(|text| parse_items(text).ok())
            };
            self.place_to_add_to(arguments.get("node"), app).ok().zip(items)
        };
        let Some((place, items)) = wanted else { return Vec::new() };
        let evaluation = EvaluationWork::Project(place.project_path().to_path_buf());
        let is_open = Evaluations::is_open_to_agents(app, evaluation) && place.build_files(&items, app).is_empty();
        if is_open { Vec::new() } else { vec![&OPEN_SOLUTIONS] }
    }

    /// Returns the node of the active document's file in the full tree, unless the user works in a tool window or chooses from the context menu of a node.
    fn node_of_active_document(&self, app: &App) -> Option<(&Arc<SolutionTree>, NodeId)> {
        if self.is_context_menu_open() || ToolWindowInUse::current(app).is_some() {
            return None;
        }
        let tree = self.full_tree.as_ref()?.solution_tree();
        Some((tree, file_of_a_project(tree, active_document(app)?.path())?))
    }

    /// Adds the files and folders that `arguments` name, or opens the dialog when they give no name (FILEOP-020, FILEOP-210). Returns the number of the
    /// operation that this started, if it did.
    pub(crate) fn add_new_item(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.begin_adding_items(arguments, context).map_err(|reason| self.refused_adding(arguments.get("node"), reason, context))
    }

    /// Does what [`Self::add_new_item`] says.
    fn begin_adding_items(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let place = self.place_to_add_to(arguments.get("node"), context)?;
        let Some(text) = arguments.get("name") else {
            place.check_folder(&FileAccess::now(context))?;
            place.check_first_file()?;
            self.open_new_item_dialog(place, context).map_err(|error| error.to_string())?;
            return Ok(None);
        };
        let items = parse_items(text)?;
        place.check_access(&items, &FileAccess::now(context))?;
        place.check(&items)?;
        let wanted = with_contents(items, &place, context);
        Ok(Some(self.start_operation(FileOperationKind::AddNewItem, &place, wanted, context)))
    }

    /// Adds the folder that `arguments` name, or one with the lowest number that is free (FILEOP-030). Returns the number of the operation.
    pub(crate) fn add_new_folder(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.begin_adding_folder(arguments, context).map_err(|reason| self.refused_adding(arguments.get("node"), reason, context))
    }

    /// Does what [`Self::add_new_folder`] says.
    fn begin_adding_folder(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let place = self.place_to_add_to(arguments.get("node"), context)?;
        let name = arguments.get("name");
        let items = name.map_or_else(|| Ok(first_folder()), |name| NewItem::folder(name).map(|item| vec![item])).map_err(|error| error.to_string())?;
        place.check_access(&items, &FileAccess::now(context))?;
        place.check(&items)?;
        let wanted = if name.is_some() { with_contents(items, &place, context) } else { WantedItems::FirstFreeFolder };
        Ok(self.start_operation(FileOperationKind::AddNewFolder, &place, wanted, context))
    }

    /// Opens the dialog for new items at `place`, with the first name that nothing in the tree has there.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005). Nothing has changed then.
    fn open_new_item_dialog(&mut self, place: NewItemPlace, context: &mut Context<'_, Self>) -> Result<(), DialogError> {
        let window = NewItemDialog::open(&context.entity(), context)?;
        let tree = self.full_tree.as_ref().map(ExplorerTree::solution_tree);
        let taken = tree.and_then(|tree| tree.find(place.node()).map(|node_id| names_in(tree, node_id))).unwrap_or_default();
        let free = (1..=usize::MAX).map(|number| place.first_file_name(number)).find(|name| !taken.contains(&name.to_lowercase()));
        let mut form = NewItemForm::new(place, free.unwrap_or_default());
        form.set_window(window);
        self.new_item = Some(form);
        self.find_free_first_name(context);
        context.notify();
        Ok(())
    }

    /// Asks the disk for the first name that is free, since the tree does not show everything, and puts it in the box unless the user has typed meanwhile.
    fn find_free_first_name(&mut self, context: &mut Context<'_, Self>) {
        let Some(form) = &mut self.new_item else { return };
        let place = form.place().clone();
        let access = FileAccess::now(context);
        let search = context.background_spawn(async move {
            // Whoever may not look there is not told what is there.
            access.check_on_disk(place.folder()).ok()?;
            first_free_name(place.folder(), |number| place.first_file_name(number))
        });
        form.follow_disk_check(context.spawn(async move |explorer, task_context| {
            let Some(name) = search.await else { return };
            let is_put = explorer.update(task_context, |this, update_context| {
                if let Some(open) = this.new_item.as_mut().filter(|open| open.holds_first_name() && open.name() != name) {
                    open.set_first_name(name);
                    update_context.notify();
                }
            });
            if is_put.is_err() {
                tracing::debug!("the Solution Explorer was gone before a free name was found");
            }
        }));
    }

    /// Puts `name` in the dialog's box and checks it: the name itself at once, and whether something has it already in the background (FILEOP-024). An agent
    /// cannot ask that way what is in a folder that it may not use (FILEOP-212).
    pub(crate) fn set_new_item_name(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let access = FileAccess::now(context);
        let form = self.new_item.as_mut().ok_or_else(|| NO_DIALOG.to_owned())?;
        form.place().check_folder(&access)?;
        form.place().check_access(&parse_items(name).unwrap_or_default(), &access)?;
        form.set_name(name.to_owned());
        context.notify();
        if form.items().is_empty() {
            return Ok(());
        }
        let (folder, items) = (form.place().folder().to_path_buf(), form.items().to_vec());
        let check = context.background_spawn(async move {
            // Where a link leads only shows here. Then nothing is said of what is there, and adding is refused later.
            let access = access.with_followed_folders();
            let may_look = |path: &Path| access.is_unrestricted() || access.follow_in_folders(path).is_ok();
            first_taken(&folder, items.iter().filter(|item| may_look(&item.path_in(&folder))))
        });
        form.follow_disk_check(context.spawn(async move |explorer, task_context| {
            let Some(error) = check.await else { return };
            let is_shown = explorer.update(task_context, |this, update_context| {
                if let Some(open) = &mut this.new_item {
                    open.refuse(error.to_string());
                    update_context.notify();
                }
            });
            if is_shown.is_err() {
                tracing::debug!("the Solution Explorer was gone before a name was checked");
            }
        }));
        Ok(())
    }

    /// Makes what the dialog names (FILEOP-025). The dialog closes when everything is there. Returns the number of the operation.
    pub(crate) fn confirm_new_item(&mut self, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_can_confirm(context)?;
        let form = self.new_item.as_ref().ok_or_else(|| NO_DIALOG.to_owned())?;
        let (place, items) = (form.place().clone(), form.items().to_vec());
        place.check_access(&items, &FileAccess::now(context))?;
        let wanted = with_contents(items, &place, context);
        Ok(self.start_operation(FileOperationKind::AddNewItem, &place, wanted, context))
    }

    /// Has the running operation stop after the current item, if `number` is its number or there is none (FILEOP-213).
    pub(crate) fn stop_file_operation(&self, number: Option<&str>) -> Result<(), String> {
        if let (Some(number), Some(running)) = (number, self.operations.running_number())
            && number.parse() != Ok(running)
        {
            return Err(format!("The operation on files with the number {number} is not running."));
        }
        if self.operations.stop() { Ok(()) } else { Err(NO_OPERATION.to_owned()) }
    }

    /// Returns whether Cancel in the dialog has an operation to stop first.
    pub(crate) const fn has_operation_to_cancel(&self) -> bool {
        self.new_item.is_some() && self.operations.is_running()
    }

    /// Closes the dialog.
    pub(crate) fn cancel_new_item(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let form = self.new_item.take().ok_or_else(|| NO_DIALOG.to_owned())?;
        form.close(context);
        context.notify();
        Ok(())
    }

    /// Gives up everything that has to do with adding items, because the solution was closed.
    pub(crate) fn abandon_adding(&mut self, context: &mut Context<'_, Self>) {
        self.operations.stop();
        self.new_selection = None;
        self.close_form(context);
    }

    /// Stops the running operation after the current item, and returns what is ready once that is complete (EXITING-010). It does not need the user interface
    /// thread any more (EXITING-014).
    pub(crate) fn finish_operations(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        self.operations.stop();
        let finished = self.operations.under_way().clone().finished();
        context.background_spawn(async move {
            finished.await;
            Ok(())
        })
    }

    /// Starts making `wanted` at `place` in the background and returns the operation's number.
    fn start_operation(&mut self, kind: FileOperationKind, place: &NewItemPlace, wanted: WantedItems, context: &mut Context<'_, Self>) -> u64 {
        let stop = Arc::new(AtomicBool::new(false));
        let total = wanted.count();
        let named = AgentChange::of_files(place.build_files(wanted.named(), context));
        let mut writing = Evaluations::note_writing(context, named);
        let place_text = place.text();
        let creation =
            ItemCreation::new(place.folder().to_path_buf(), wanted, FileAccess::now(context), Arc::clone(&stop), self.operations.under_way().clone())
                .with_detection(SystemEncoding::detection(context));
        let (origin, node) = (CommandDispatcher::origin(context), place.node().clone());
        context
            .spawn(async move |explorer, task_context| {
                match Evaluations::note_on_disk(&mut writing, task_context).await {
                    Ok(()) => run_operation(&explorer, creation, node, origin, task_context).await,
                    Err(message) => {
                        let failure = CreationFailure { item: place_text, reason: message.clone(), message };
                        let ended = explorer.update(task_context, |this, end_context| this.end_operation(CreationEnd::Failed(failure), None, end_context));
                        if ended.is_err() {
                            tracing::debug!("the Solution Explorer was gone before its operation was refused");
                        }
                    }
                }
                Evaluations::end_writing(writing, task_context).await;
            })
            .detach();
        let number = self.begin_operation(kind, place.text(), total, stop, context);
        self.operations.set_target_file(place.folder().to_path_buf());
        number
    }

    /// Records that an operation of the kind `kind` with `total` items in `target` starts, which `stop` stops, and shows after a while that it takes long
    /// (FILEOP-004). Returns its number.
    pub(crate) fn begin_operation(
        &mut self,
        kind: FileOperationKind,
        target: String,
        total: usize,
        stop: Arc<AtomicBool>,
        context: &mut Context<'_, Self>,
    ) -> u64 {
        let timer = context.background_executor().timer(PROGRESS_DELAY);
        let delay = context.spawn(async move |explorer, task_context| {
            timer.await;
            if explorer.update(task_context, Self::show_long_operation).is_err() {
                tracing::debug!("the Solution Explorer was gone before its operation took long");
            }
        });
        context.notify();
        self.operations.start(kind, target, total, stop, delay)
    }

    /// Shows the progress line, and in the status bar how far the operation is.
    fn show_long_operation(&mut self, context: &mut Context<'_, Self>) {
        self.operations.mark_long();
        self.show_progress(context);
    }

    /// Says in the status bar how far the operation is, once it takes long.
    fn show_progress(&self, context: &mut Context<'_, Self>) {
        if self.operations.takes_long() {
            let instead = self.operations.unnamed_long_text();
            StatusMessage::set_naming_files(context, self.operations.long_text(), self.operations.target_files(), instead);
            context.notify();
        }
    }

    /// Records that the running operation has made `done` items.
    pub(crate) fn count_made(&mut self, done: usize, context: &mut Context<'_, Self>) {
        self.operations.set_done(done);
        self.show_progress(context);
    }

    /// Records how the operation ended and says so: in the status bar, and in the dialog if it started there, which stays open with the reason when an item
    /// failed (FILEOP-025, FILEOP-180). After a success `selection` is selected as soon as the tree has it.
    fn end_operation(&mut self, end: CreationEnd, selection: Option<NewSelection>, context: &mut Context<'_, Self>) {
        match end {
            CreationEnd::Succeeded => {
                // What was said before, such as about a name that could not be used, is over.
                StatusMessage::set(context, StatusMessage::READY);
                self.operations.finish(OperationResult::Succeeded, None);
                self.new_selection = selection;
                self.close_form(context);
                self.select_new_item(context);
            }
            CreationEnd::Stopped => {
                StatusMessage::set(context, format!("Stopped after {}.", self.operations.progress_text()));
                self.operations.finish(OperationResult::Stopped, None);
                self.close_form(context);
            }
            CreationEnd::Failed(failure) => {
                let named = self.operations.target_files();
                StatusMessage::set_naming_files(context, failure.message.clone(), named.clone(), NOT_ADDED);
                if let Some(form) = &mut self.new_item {
                    form.refuse(failure.message.clone());
                }
                self.operations.fail(failure, named);
            }
        }
        context.notify();
    }

    /// Closes the dialog if it is open.
    fn close_form(&mut self, context: &mut Context<'_, Self>) {
        if let Some(form) = self.new_item.take() {
            form.close(context);
        }
    }

    /// Selects and expands the project that `event` says was added to the solution, now or as soon as the tree has it (NEWPROJ-043, NEWPROJ-050). What
    /// something else changed leaves the selection alone (OUTSIDE-073).
    pub(crate) fn follow_added_project(&mut self, event: &SolutionEvent, context: &mut Context<'_, Self>) {
        let SolutionEvent::ProjectAdded { path } = event else { return };
        let place = NodeKey::of_project(path);
        self.new_selection =
            Some(NewSelection { folders_to_expand: BTreeSet::new(), place, folders: Vec::new(), file: None, edits_name: false, items: PathSet::default() });
        self.select_new_item(context);
    }

    /// Expands the node that something was added to and the folders of the new files, and selects the item that was added last, if it was not selected yet and
    /// the tree has it now. While the results of a search are shown, it waits until they are those of the new tree, and clears the search when they do not have
    /// it (FILEOP-190). The name of a new folder is edited then, unless another one is (FILEOP-030).
    pub(crate) fn select_new_item(&mut self, context: &mut Context<'_, Self>) {
        let Some(key) = self.key_of_new_item() else {
            self.open_way_to_new_item(context);
            return;
        };
        let edits_name = self.new_selection.as_ref().is_some_and(|selection| selection.edits_name) && !self.is_editing_name();
        let selection = self.new_selection.take();
        if let Some((selection, tree)) = selection.as_ref().zip(self.full_tree.as_mut()) {
            let solution_tree = Arc::clone(tree.solution_tree());
            let place = solution_tree.find(&selection.place);
            if let Some(node_id) = place {
                tree.set_expanded(node_id, true);
            }
            let folders = selection.folders_to_expand.iter().filter_map(|names| folders_below(&solution_tree, place?, names));
            folders.flatten().for_each(|folder| tree.set_expanded(folder, true));
        }
        self.clear_search_hiding(key.as_str(), context);
        if let Err(reason) = self.select_node(key.as_str(), context) {
            tracing::debug!(reason, "a new item could not be selected");
        } else if let Some(several) = selection.filter(|known| !known.items.is_empty()) {
            self.select_together(&several, context);
        } else if edits_name && let Err(reason) = self.begin_renaming(Some(key.as_str()), None, context) {
            tracing::debug!(reason, "the name of a new folder cannot be edited");
        }
    }

    /// Expands the folders on the way to the item that was added last whose contents were not read yet, as in a folder that the project does not include, so
    /// that they are read and the tree gets the item (SETOOL-024).
    fn open_way_to_new_item(&mut self, context: &mut Context<'_, Self>) {
        let Some((selection, tree)) = self.new_selection.as_ref().zip(self.full_tree.as_mut()) else { return };
        let solution_tree = Arc::clone(tree.solution_tree());
        let Some(place) = solution_tree.find(&selection.place) else { return };
        let mut is_any_opened = tree.expand_unread(place);
        for count in 1..=selection.folders.len() {
            let way = selection.folders.get(..count).and_then(|names| folders_below(&solution_tree, place, names));
            let Some(folder) = way.and_then(|folders| folders.last().copied()) else { break };
            is_any_opened |= tree.expand_unread(folder);
        }
        if is_any_opened {
            self.refresh_rows(context);
        }
    }

    /// Selects the files and folders of `selection` together.
    fn select_together(&mut self, selection: &NewSelection, context: &mut Context<'_, Self>) {
        let nodes = self.shown_tree().map(|shown| selection.nodes_in(shown.solution_tree())).unwrap_or_default();
        if let Ok(tree) = self.shown_tree_mut()
            && nodes.len() > 1
        {
            tree.select_nodes(&nodes);
            self.finish_selecting(context);
        }
    }

    /// Returns the key of the item that was added last, when it is to be selected and can be found.
    fn key_of_new_item(&self) -> Option<NodeKey> {
        let selection = self.new_selection.as_ref()?;
        let tree = self.full_tree.as_ref()?.solution_tree();
        let has_old_results = self.search.results().is_some_and(|results| !Arc::ptr_eq(results.solution_tree(), tree));
        if self.search.is_running() || has_old_results {
            return None;
        }
        if !selection.items.is_empty() {
            return selection.nodes_in(tree).first().and_then(|node_id| tree.node(*node_id)).map(SolutionNode::key).cloned();
        }
        let place = tree.find(&selection.place)?;
        let folder = folders_below(tree, place, &selection.folders)?.last().copied().unwrap_or(place);
        let node_id = match &selection.file {
            Some(path) => file_in(tree, folder, path)?,
            None => folder,
        };
        tree.node(node_id).map(SolutionNode::key).cloned()
    }
}

/// Returns the folder that a project is asked about when the user gave no name.
fn first_folder() -> Vec<NewItem> {
    NewItem::folder("NewFolder1").into_iter().collect()
}

/// Returns `items` with the contents that their languages give the files (FILEOP-026, FILEOP-027).
fn with_contents(items: Vec<NewItem>, place: &NewItemPlace, app: &App) -> WantedItems {
    let contents_of = |item: &NewItem| item.file_name().map_or_default(|name| new_file_contents_for(app, &place.new_file_place(item, name)));
    WantedItems::Named(items.into_iter().map(|item| (contents_of(&item), item)).map(|(contents, item)| (item, contents)).collect())
}

/// Does the work of `creation` in the background, which adds to the node whose key is `node`, and brings what was made into the solution on behalf of `origin`.
async fn run_operation(explorer: &WeakEntity<SolutionExplorer>, mut creation: ItemCreation, node: NodeKey, origin: CommandOrigin, task_context: &mut AsyncApp) {
    let executor = task_context.background_executor().clone();
    let end = loop {
        let turn = executor.spawn(async move {
            let end = creation.advance();
            (creation, end)
        });
        let (advanced, end) = turn.await;
        creation = advanced;
        let done = creation.made().len();
        if explorer.update(task_context, |this, update_context| this.count_made(done, update_context)).is_err() {
            tracing::debug!("the Solution Explorer was gone before its operation ended");
            return;
        }
        if let Some(end) = end {
            break end;
        }
    };
    task_context.update(|app| {
        if let Some(explorer) = explorer.upgrade() {
            CommandDispatcher::run_for(app, origin, |origin_app| take_in(&explorer, &creation, node, end, origin_app));
        }
    });
}

/// Brings what `creation` made into the solution, and after a success opens the files in their order, so that the last one is active (FILEOP-025). The language
/// services hear of the files before they are opened (FILEOP-192).
fn take_in(explorer: &Entity<SolutionExplorer>, creation: &ItemCreation, node: NodeKey, end: CreationEnd, app: &mut App) {
    let (files, folders): (Vec<&NewItem>, Vec<&NewItem>) = creation.made().iter().partition(|item| item.file_name().is_some());
    let paths = |items: &[&NewItem]| items.iter().map(|item| item.path_in(creation.root())).collect::<Vec<PathBuf>>();
    let (files, folders) = (paths(&files), paths(&folders));
    let solution = explorer.read(app).solution.clone();
    solution.update(app, |service, context| service.add_items(&files, &folders, context));
    let is_complete = end == CreationEnd::Succeeded;
    // An agent may add a folder without being allowed to rename it.
    let edits_name = creation.has_first_free_name() && !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_));
    let last_file = creation.made().iter().rev().find(|item| item.file_name().is_some());
    let selection = last_file.or_else(|| creation.made().last()).map(|item| NewSelection {
        folders_to_expand: creation.made().iter().filter(|made| made.file_name().is_some()).map(|made| made.folders().to_vec()).collect(),
        place: node,
        folders: item.folders().to_vec(),
        file: item.file_name().map(|_| item.path_in(creation.root())),
        edits_name,
        items: PathSet::default(),
    });
    explorer.update(app, |this, context| this.end_operation(end, selection, context));
    if is_complete && solution.read(app).session().is_some() {
        for file in files {
            let outcome = CommandDispatcher::run(OPEN_FILE, &CommandArguments::default().with("path", file.to_string_lossy()), app);
            tracing::debug!(?outcome, "a new file was opened");
        }
    }
}
