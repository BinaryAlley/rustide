//! Paste and Existing Item in the Solution Explorer: files and folders come into a project (FILEOP-035, FILEOP-036, FILEOP-122 to FILEOP-127, FILEOP-129).

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Task, WeakEntity};
use rustide_commands::{AgentPermission, Command, CommandArguments, CommandError, CommandOrigin, split_list_argument};
use rustide_platform::{ClipboardMark, CopiedFiles, PathSet};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, Evaluations, FileAccess, FileClipboardInUse, InOwnFolder, OPEN_SOLUTIONS, PathDialog, READ_THE_CLIPBOARD,
    RENAME_AND_MOVE_FILES, SolutionService, StatusMessage, TransferError, TransferKind, WantedTransfer,
};
use rustide_workspace::{EvaluationWork, LinkTransfer, NodeId, NodeKey, SolutionTree};

use crate::{
    SolutionExplorer,
    clipboard_view::files_without_a_desktop,
    explorer_commands::{ADD_EXISTING_ITEM, ADD_EXISTING_ITEM_AS_LINK, PASTE},
    file_operations::{FileOperationKind, NOT_ADDED},
    item_adding::NewSelection,
    item_copying::try_often,
    item_creation::CreationFailure,
    item_transferring::NamedItems,
    new_item_place::NewItemPlace,
    project_file_question::ItemProblem,
    reference_change::file_name,
    solution_explorer::no_solution,
    transfer_work::{TransferReport, TransferWords, TransferWork},
    tree_paths::path_at_or_above,
};

/// How Paste is told.
const PASTE_WORDS: TransferWords = TransferWords { title: "Paste", done: "pasted", needs: &[&RENAME_AND_MOVE_FILES] };

/// How Existing Item is told, also as a link.
const EXISTING_WORDS: TransferWords = TransferWords { title: "Existing Item", done: "added", needs: &[] };

/// How a file that somebody chose comes into the project (FILEOP-035, FILEOP-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExistingItem {
    /// It is copied into the folder, unless it is there already.
    Copied,
    /// It stays where it is, and the project links to it.
    Linked,
}

/// Where the files come from.
pub(crate) enum TransferSource {
    /// The clipboard, read by the task, with the mark that it had.
    Clipboard(Task<Result<(ClipboardMark, CopiedFiles), ItemProblem>>),
    /// Files that somebody chose.
    Chosen(Vec<PathBuf>, ExistingItem),
    /// Files and folders that a command has named, or a drop.
    Named(NamedItems),
}

/// An operation that brings files into a project, while it runs.
struct RunningTransfer {
    /// The Solution Explorer.
    explorer: WeakEntity<SolutionExplorer>,
    /// The solution file.
    solution_path: PathBuf,
    /// Where the files go.
    place: NewItemPlace,
    /// How it is told.
    words: TransferWords,
    /// Whether nobody wants it any more.
    stop: Arc<AtomicBool>,
    /// Who wants it.
    origin: CommandOrigin,
}

/// How the operation ended.
struct EndedTransfer {
    /// What was done, or why nothing was.
    result: Result<TransferReport, ItemProblem>,
    /// The mark of the clipboard whose files were moved away.
    moved_from: Option<ClipboardMark>,
}

impl SolutionExplorer {
    /// Returns whether Paste can run on the selected node now: the clipboard holds something that can go there (FILEOP-122, FILEOP-124, FILEOP-129).
    fn can_paste_here(&self, app: &App) -> bool {
        if self.check_can_operate(app).is_err() {
            return false;
        }
        let Ok((tree, place)) = self.place_for_files(None, app) else { return false };
        self.is_any_copied(app, |path| !tree.is_solution_item(path) && !place.folder().starts_with(path))
    }

    /// Returns whether existing files can be added to the selected node now.
    fn can_add_existing_here(&self, app: &App) -> bool {
        self.check_can_operate(app).is_ok() && self.place_for_files(None, app).is_ok()
    }

    /// Returns what an agent needs to add the existing files that `arguments` name (MCPOPTIONS-061): Open Solutions once it has changed what the project is
    /// made from, and for a file that the build reads. A link does not make the build read its file.
    fn needs_to_add_existing(&self, how: ExistingItem, arguments: &CommandArguments, app: &App) -> Vec<&'static AgentPermission> {
        let Ok((_, place)) = self.place_for_files(arguments.get("node"), app) else { return Vec::new() };
        let project = place.project_path();
        let files = arguments.get("paths").and_then(|list| split_list_argument(list).ok()).unwrap_or_default();
        let new_path = |file: &String| Path::new(file).file_name().map(|name| place.folder().join(name));
        let is_read = || {
            files.iter().any(|file| Evaluations::is_read_by(app, project, Path::new(file)))
                || files.iter().filter_map(new_path).any(|path| Evaluations::is_read_by(app, project, &path))
        };
        if how != ExistingItem::Linked && is_read() {
            vec![&OPEN_SOLUTIONS]
        } else {
            Evaluations::further_needs(app, EvaluationWork::Project(project.to_path_buf()))
        }
    }

    /// Returns the project or folder that files go to: that of the node whose key is `key`, or of the selected one, with the tree. For a file, it is the
    /// folder that it is in.
    ///
    /// # Errors
    ///
    /// Returns why nothing can go there.
    pub(crate) fn place_for_files(&self, key: Option<&str>, app: &App) -> Result<(&Arc<SolutionTree>, NewItemPlace), String> {
        let session = self.solution.read(app).session().ok_or_else(no_solution)?;
        let (tree, node_id) = self.node_for_files(key)?;
        Ok((tree, NewItemPlace::of_node(tree, session, node_id)?))
    }

    /// Returns the node whose key is `key`, or the selected one, with its tree.
    fn node_for_files(&self, key: Option<&str>) -> Result<(&Arc<SolutionTree>, NodeId), String> {
        let shown = self.shown_tree().ok_or_else(no_solution)?;
        let node_id = key.map_or_else(|| shown.only_selected(), |known| self.find_node(known))?;
        Ok((shown.solution_tree(), node_id))
    }

    /// Returns `reason`, for which nothing was brought to the node with the key `key`, or to the selected one, as the command's reason (FILEOP-217).
    fn refused_bringing(&self, key: Option<&str>, reason: String, context: &mut Context<'_, Self>) -> String {
        let place = self.node_for_files(key).ok().and_then(|(tree, node_id)| path_at_or_above(tree, node_id));
        CommandDispatcher::reason_naming_files(context, reason, place.into_iter().collect(), NOT_ADDED)
    }

    /// Brings the files on the clipboard to the node that `arguments` name, or to the selected one (FILEOP-122). Returns the number of the operation.
    ///
    /// # Errors
    ///
    /// Returns why it cannot start.
    fn paste(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let key = arguments.get("node");
        self.check_place(key, context).map(|place| self.start_pasting(place, context)).map_err(|reason| self.refused_bringing(key, reason, context))
    }

    /// Returns the place of the node with the key `key`, or of the selected one, for files that come there now.
    ///
    /// # Errors
    ///
    /// Returns why nothing can come there now.
    pub(crate) fn check_place(&self, key: Option<&str>, app: &App) -> Result<NewItemPlace, String> {
        self.check_can_operate(app)?;
        let (_, place) = self.place_for_files(key, app)?;
        place.check_folder(&FileAccess::now(app))?;
        Ok(place)
    }

    /// Starts to paste into `place`, and returns the operation's number.
    fn start_pasting(&mut self, place: NewItemPlace, context: &mut Context<'_, Self>) -> u64 {
        let without_desktop = files_without_a_desktop(context);
        let clipboard = FileClipboardInUse::of(context);
        let executor = context.background_executor().clone();
        let reading = context.background_spawn(async move {
            // The mark comes first: when something else is put there meanwhile, it is not taken for what was cut.
            let mark = clipboard.mark();
            let read = try_often(|| clipboard.files(), &executor).await;
            let files = read.map_err(|error| ItemProblem::refused(format!("The clipboard could not be read: {error}.")))?;
            let files = files.or(without_desktop).filter(|files| !files.paths.is_empty());
            files.map(|found| (mark, found)).ok_or_else(|| ItemProblem::refused("There are no files on the clipboard.".to_owned()))
        });
        self.start_bringing(FileOperationKind::Paste, place, (PASTE_WORDS, TransferSource::Clipboard(reading)), context)
    }

    /// Starts to bring the files of `source` to `place`, told with `words`, and returns the operation's number.
    pub(crate) fn start_bringing(
        &mut self,
        kind: FileOperationKind,
        place: NewItemPlace,
        (words, source): (TransferWords, TransferSource),
        context: &mut Context<'_, Self>,
    ) -> u64 {
        let stop: Arc<AtomicBool> = Arc::default();
        let number = self.begin_operation(kind, place.text(), 0, Arc::clone(&stop), context);
        self.operations.set_target_file(place.folder().to_path_buf());
        let solution = self.solution.clone();
        let solution_path = solution.read(context).session().map_or_default(|session| session.solution().path().to_path_buf());
        let origin = CommandDispatcher::origin(context);
        let running = RunningTransfer { explorer: context.weak_entity(), solution_path, place, words, stop, origin };
        context
            .spawn(async move |explorer, task_context| {
                let ended = running.run(solution, source, task_context).await;
                task_context.update(|app| {
                    if let Some(shown) = explorer.upgrade() {
                        CommandDispatcher::run_for(app, origin, |origin_app| {
                            shown.update(origin_app, |this, end_context| this.end_bringing(&running, ended, end_context));
                        });
                    }
                });
            })
            .detach();
        number
    }

    /// Records that `done` of `total` files and folders have been copied or moved.
    pub(crate) fn count_transferred(&mut self, done: usize, total: usize, context: &mut Context<'_, Self>) {
        self.operations.begin(total);
        self.count_made(done, context);
    }

    /// Records how bringing the files of `running` `ended`, says so, and selects what has come (FILEOP-127, FILEOP-143, FILEOP-180).
    fn end_bringing(&mut self, running: &RunningTransfer, ended: EndedTransfer, context: &mut Context<'_, Self>) {
        let has_arrived = ended.result.as_ref().is_ok_and(|report| !report.arrived.is_empty());
        if let Some(mark) = ended.moved_from.filter(|_| has_arrived) {
            // What was cut is pasted, so nobody pastes it again.
            self.forget_cut(mark, context);
        }
        let folder = running.place.folder().to_path_buf();
        match ended.result {
            Ok(report) if !report.outcome.failed.is_empty() => {
                let failed = report.outcome.failed;
                let files: Vec<PathBuf> = failed.iter().map(|(path, _)| path.clone()).chain([folder]).collect();
                StatusMessage::set_naming_files(context, message_of_failures(&failed, running.words.done), files.clone(), NOT_ADDED);
                let failure_of = |(path, error): &(PathBuf, TransferError)| {
                    let sentence = sentence_of(path, error, running.words.done);
                    CreationFailure { item: file_name(path), reason: sentence.clone(), message: sentence }
                };
                self.operations.fail_several(failed.iter().map(failure_of).collect(), files);
            }
            Ok(report) if report.outcome.is_stopped => self.end_stopped(context),
            Ok(report) => {
                StatusMessage::set(context, StatusMessage::READY);
                self.operations.complete();
                if !report.arrived.is_empty() {
                    self.new_selection = Some(NewSelection::of_items(running.place.node().clone(), report.arrived));
                    self.select_new_item(context);
                }
            }
            Err(ItemProblem::Stopped) => self.end_stopped(context),
            Err(ItemProblem::Refused { message, file }) => {
                let files: Vec<PathBuf> = [folder].into_iter().chain(file).collect();
                StatusMessage::set_naming_files(context, message.clone(), files.clone(), NOT_ADDED);
                self.operations.fail(CreationFailure { item: running.place.name().to_owned(), reason: message.clone(), message }, files);
            }
        }
        context.notify();
    }
}

impl RunningTransfer {
    /// Brings the files of `source` into the project of `solution`.
    async fn run(&self, solution: Entity<SolutionService>, source: TransferSource, app: &mut AsyncApp) -> EndedTransfer {
        let mut moved_from = None;
        let result = async {
            let (wanted, mark) = self.wanted(source, app).await?;
            moved_from = mark;
            let work = TransferWork {
                explorer: self.explorer.clone(),
                solution,
                solution_path: self.solution_path.clone(),
                words: self.words,
                place: self.place.name().to_owned(),
                wanted,
                stop: Arc::clone(&self.stop),
                origin: self.origin,
            };
            work.run(app).await
        }
        .await;
        EndedTransfer { result, moved_from }
    }

    /// Returns what the files of `source` mean, and the mark of the clipboard when they are moved away from where they are.
    ///
    /// # Errors
    ///
    /// Returns why one of them cannot go to the place.
    async fn wanted(&self, source: TransferSource, app: &mut AsyncApp) -> Result<(WantedTransfer, Option<ClipboardMark>), ItemProblem> {
        let place = self.place.clone();
        match source {
            TransferSource::Chosen(paths, how) => {
                let access = app.update(|access_app| FileAccess::of(access_app, self.origin));
                let looking = async move {
                    // Whoever may not use a file hears nothing about it, not even whether it is there.
                    paths.iter().try_for_each(|path| access.check_on_disk(path)).map_err(ItemProblem::refused)?;
                    chosen_transfer(&place, &paths, how)
                };
                app.background_spawn(looking).await.map(|wanted| (wanted, None))
            }
            TransferSource::Named(items) => {
                let access = app.update(|access_app| FileAccess::of(access_app, self.origin));
                let done = self.words.done;
                let looking = async move {
                    items.paths().iter().try_for_each(|path| access.check_on_disk(path)).map_err(ItemProblem::refused)?;
                    items.wanted_in(&place, done)
                };
                app.background_spawn(looking).await.map(|wanted| (wanted, None))
            }
            TransferSource::Clipboard(reading) => {
                let (mark, files) = reading.await?;
                // The user can have turned the permission off meanwhile. Then nothing is done with what was read (FILEOP-210).
                app.update(|check_app| AgentPermissions::check_going_on_for(check_app, self.origin, &[&READ_THE_CLIPBOARD])).map_err(ItemProblem::refused)?;
                let known = self.explorer.read_with(app, |explorer, _| {
                    let tree = explorer.shown_tree().map(|shown| Arc::clone(shown.solution_tree()));
                    (tree, explorer.links_cut_with(mark))
                });
                let Ok((Some(tree), cut_links)) = known else { return Err(ItemProblem::Stopped) };
                // A cut link is on the clipboard as a copy, so Rustide goes by what it has cut itself (FILEOP-120).
                let is_moved = files.is_cut || cut_links.is_some();
                let kind = if is_moved { TransferKind::Move } else { TransferKind::Copy };
                let links = cut_links.unwrap_or_default();
                let done = self.words.done;
                let wanted = app.background_spawn(async move { pasted_transfer(&place, &tree, (files.paths, kind), links, done) }).await?;
                Ok((wanted, is_moved.then_some(mark)))
            }
        }
    }
}

/// Returns what pasting `paths` into `place` means, as `kind` says, with the solution of `tree`. Those of `links`, each with the project that links to it, only
/// get another entry (FILEOP-036). A message says that something cannot be `done`, such as "pasted".
///
/// # Errors
///
/// Returns that one of them belongs to the solution itself (FILEOP-129), or cannot be linked there.
pub(crate) fn pasted_transfer(
    place: &NewItemPlace,
    tree: &SolutionTree,
    (paths, kind): (Vec<PathBuf>, TransferKind),
    links: Vec<(PathBuf, PathBuf)>,
    done: &str,
) -> Result<WantedTransfer, ItemProblem> {
    if let Some(path) = paths.iter().find(|path| tree.is_solution_item(path)) {
        let message = format!("{} belongs to the solution itself, and cannot be {done} into a project.", file_name(path));
        return Err(ItemProblem::Refused { message, file: Some(path.clone()) });
    }
    let linked: PathSet = links.iter().map(|(path, _)| path.clone()).collect();
    let items = paths.into_iter().filter(|path| !linked.contains(path)).map(|path| (path, kind)).collect();
    let links = links.into_iter().map(|(path, project)| link_to(place, path, Some(project))).collect::<Result<_, _>>()?;
    Ok(WantedTransfer {
        project: place.project_path().to_path_buf(),
        folder: place.folder().to_path_buf(),
        items,
        links,
        in_own_folder: InOwnFolder::GetsNewName,
    })
}

/// Returns what adding the files at `paths` to `place` means, as `how` says. This reads the disk, so it belongs on a background thread.
///
/// # Errors
///
/// Returns that one of them is no file, or cannot be linked there.
fn chosen_transfer(place: &NewItemPlace, paths: &[PathBuf], how: ExistingItem) -> Result<WantedTransfer, ItemProblem> {
    for path in paths {
        let refused = |message| ItemProblem::Refused { message, file: Some(path.clone()) };
        let found = fs::metadata(path).map_err(|error| refused(format!("{} cannot be found: {error}.", file_name(path))))?;
        if !found.is_file() {
            return Err(refused(format!("{} is a folder, and only files can be added this way.", file_name(path))));
        }
    }
    let (items, links) = match how {
        ExistingItem::Copied => (paths.iter().map(|path| (path.clone(), TransferKind::Copy)).collect(), Vec::new()),
        ExistingItem::Linked => (Vec::new(), paths.iter().map(|path| link_to(place, path.clone(), None)).collect::<Result<_, _>>()?),
    };
    Ok(WantedTransfer {
        project: place.project_path().to_path_buf(),
        folder: place.folder().to_path_buf(),
        items,
        links,
        in_own_folder: InOwnFolder::BecomesPart,
    })
}

/// Returns the link to the file at `path` in `place`, which `from_project` links to so far, if any does (FILEOP-036).
///
/// # Errors
///
/// Returns that the file lies in the project's own folder, or that the project has it already.
fn link_to(place: &NewItemPlace, path: PathBuf, from_project: Option<PathBuf>) -> Result<LinkTransfer, ItemProblem> {
    let name = file_name(&path);
    let project = file_name(place.project_path());
    let is_in_folder = place.project_path().parent().is_some_and(|folder| path.starts_with(folder));
    let is_moved_inside = from_project.as_deref() == Some(place.project_path());
    let refusal = if is_in_folder {
        Some(format!("{name} lies in the folder of {project}, so the project cannot link to it."))
    } else if !is_moved_inside && place.has_file(&path) {
        Some(format!("{name} is in {project} already."))
    } else {
        None
    };
    match refusal {
        Some(message) => Err(ItemProblem::Refused { message, file: Some(path) }),
        None => Ok(LinkTransfer { from_project, place: place.link_place(&name), path }),
    }
}

/// Registers `command` when it is one that brings files into a project, acting on `explorer`.
pub(crate) fn register_bringing(command: &Command, explorer: &Entity<SolutionExplorer>, app: &mut App) -> Option<Result<(), CommandError>> {
    let bringing = explorer.clone();
    let how = match command.id {
        PASTE => {
            let handler =
                Rc::new(move |arguments: &CommandArguments, run_app: &mut App| bringing.update(run_app, |this, context| this.paste(arguments, context)));
            return Some(CommandDispatcher::register_starting(app, command.clone(), handler));
        }
        ADD_EXISTING_ITEM => ExistingItem::Copied,
        ADD_EXISTING_ITEM_AS_LINK => ExistingItem::Linked,
        _ => return None,
    };
    let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| add_existing(&bringing, how, arguments, run_app));
    Some(CommandDispatcher::register_maybe_starting(app, command.clone(), handler))
}

/// Says when the commands that bring files into a project can run in `explorer`, and what an agent needs for them.
pub(crate) fn limit_bringing(explorer: &Entity<SolutionExplorer>, app: &mut App) {
    for id in [PASTE, ADD_EXISTING_ITEM, ADD_EXISTING_ITEM_AS_LINK] {
        let (checked, enabled) = (explorer.clone(), explorer.clone());
        CommandDispatcher::set_run_check(app, id, Rc::new(move |asked_app| checked.read(asked_app).check_can_operate(asked_app)));
        let is_enabled = if id == PASTE { SolutionExplorer::can_paste_here } else { SolutionExplorer::can_add_existing_here };
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| is_enabled(enabled.read(enabled_app), enabled_app)));
    }
    for (id, how) in [(ADD_EXISTING_ITEM, ExistingItem::Copied), (ADD_EXISTING_ITEM_AS_LINK, ExistingItem::Linked)] {
        let adding = explorer.clone();
        let needs = Rc::new(move |arguments: &CommandArguments, needs_app: &App| Ok(adding.read(needs_app).needs_to_add_existing(how, arguments, needs_app)));
        CommandDispatcher::set_agent_needs(app, id, needs);
    }
}

/// Adds the files that `arguments` name to the node that they name, or to the selected one in `explorer`, as `how` says. Without files, a person chooses them
/// in the dialog of the operating system (FILEOP-035, FILEOP-036). Returns the number of the operation, if it has started.
///
/// # Errors
///
/// Returns why it cannot start.
fn add_existing(explorer: &Entity<SolutionExplorer>, how: ExistingItem, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let key = arguments.get("node");
    let refused = |reason: String, refuse_app: &mut App| explorer.update(refuse_app, |this, context| this.refused_bringing(key, reason, context));
    let place = match explorer.read(app).check_place(key, app) {
        Ok(place) => place,
        Err(reason) => return Err(refused(reason, app)),
    };
    if let Some(list) = arguments.get("paths") {
        let paths: Vec<PathBuf> = split_list_argument(list)?.into_iter().map(PathBuf::from).collect();
        return explorer.update(app, |this, context| this.add_chosen(place.node(), paths, how, context)).map(Some);
    }
    if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
        return Err("Say with paths which files to add. Only a person can choose them in the dialog.".to_owned());
    }
    let (chooser, node) = (explorer.downgrade(), place.node().clone());
    PathDialog::ask_for_files(app, "Add", move |paths, chosen_app| {
        let Some(shown) = chooser.upgrade() else { return Ok(()) };
        shown.update(chosen_app, |this, context| this.add_chosen(&node, paths, how, context)).map(drop)
    });
    Ok(None)
}

impl SolutionExplorer {
    /// Starts to add the files at `paths` to the node with the key `node`, as `how` says. Since the user can take long in the dialog, the node is looked up
    /// again.
    ///
    /// # Errors
    ///
    /// Returns why it cannot start.
    fn add_chosen(&mut self, node: &NodeKey, paths: Vec<PathBuf>, how: ExistingItem, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let place = self.check_place(Some(node.as_str()), context)?;
        check_full_paths(&paths)?;
        let access = FileAccess::now(context);
        paths.iter().try_for_each(|path| access.check(path, None))?;
        let kind = match how {
            ExistingItem::Copied => FileOperationKind::AddExistingItem,
            ExistingItem::Linked => FileOperationKind::AddLink,
        };
        Ok(self.start_bringing(kind, place, (EXISTING_WORDS, TransferSource::Chosen(paths, how)), context))
    }
}

/// Checks that `paths` name files by their full paths.
///
/// # Errors
///
/// Returns that one of them does not, or that there is none.
pub(crate) fn check_full_paths(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Err("No file is named.".to_owned());
    }
    if paths.iter().all(|path| path.is_absolute()) { Ok(()) } else { Err("Each file has to be named with its full path.".to_owned()) }
}

/// Returns the sentence that says why the file or folder at `path` was not `done`, such as "pasted", or not as it should be.
fn sentence_of(path: &Path, error: &TransferError, done: &str) -> String {
    let name = file_name(path);
    if *error == TransferError::EntriesLost {
        format!("{name} was not written, because {error}.")
    } else if error.has_arrived() {
        format!("{name} is there twice now, because {error}.")
    } else {
        format!("{name} could not be {done}, because {error}.")
    }
}

/// Returns what the status bar says when `failed` were not `done`, such as "pasted" (FILEOP-143).
fn message_of_failures(failed: &[(PathBuf, TransferError)], done: &str) -> String {
    match failed {
        [] => String::new(),
        [(path, error)] => sentence_of(path, error, done),
        [(path, error), ..] => format!("{} files could not be {done} as they should: {}, because {error}.", failed.len(), file_name(path)),
    }
}

#[cfg(test)]
#[path = "../tests/unit/item_pasting.rs"]
mod tests;
