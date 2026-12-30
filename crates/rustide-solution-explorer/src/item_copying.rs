//! Copy and Cut in the Solution Explorer: the files and folders of the nodes go onto the clipboard, and those that were cut are drawn dimmed (FILEOP-120,
//! FILEOP-121, FILEOP-210).
//!
//! Nothing changes on the disk. The clipboard can keep whoever uses it waiting, so it is used in the background (AGENTS.md rule 24), as an operation that
//! tells how it ended.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{App, BackgroundExecutor, Context, Task};
use rustide_commands::CommandArguments;
use rustide_platform::{ClipboardMark, CopiedFiles};
use rustide_user_interface::{CommandDispatcher, FileAccess, FileClipboard, FileClipboardInUse, StatusMessage};
use rustide_workspace::{NodeId, NodeKey, NodeKind};

use crate::{
    SolutionExplorer,
    file_operations::{FileOperationKind, NOT_COPIED, OperationResult},
    item_creation::CreationFailure,
    project_file_question::ItemProblem,
    project_item::ProjectItem,
    reference_change::file_name,
    several_nodes::CommonKind,
    solution_explorer::{no_selection, no_solution},
    tree_paths::path_at_or_above,
};

/// How often the clipboard is asked to take the files, since another program may have it open for a moment.
const ATTEMPTS: usize = 10;

/// How long to wait between two attempts.
const PAUSE: Duration = Duration::from_millis(20);

/// How often to look whether something else is on the clipboard, while an item is cut. No system tells it to a program that did not put it there.
const WATCH_PAUSE: Duration = Duration::from_millis(250);

/// The items that were cut, until they are pasted or something else is on the clipboard (FILEOP-121).
#[derive(Debug)]
pub(crate) struct CutItems {
    /// Their nodes.
    nodes: CutNodes,
    /// The files and folders.
    files: Arc<CopiedFiles>,
    /// The mark that the clipboard has while it holds them.
    mark: ClipboardMark,
    /// Looks at the clipboard.
    _watch: Task<()>,
}

/// The nodes that were chosen to be cut.
#[derive(Debug, Default)]
struct CutNodes {
    /// Their keys.
    keys: HashSet<NodeKey>,
    /// The files among them that a project only links to, each with the file of that project.
    links: Vec<(PathBuf, PathBuf)>,
}

/// The files and folders that go onto the clipboard, and their nodes.
#[derive(Debug)]
pub(crate) struct ItemsToCopy {
    /// The files and folders.
    files: CopiedFiles,
    /// All nodes that were chosen.
    nodes: CutNodes,
    /// Whether they were cut. The clipboard says that they were copied even so, when one of them is only linked to.
    is_cut: bool,
}

impl ItemsToCopy {
    /// Returns the files and folders, and those of them that a project only links to, each with the file of that project.
    pub(crate) fn into_files_and_links(self) -> (Vec<PathBuf>, Vec<(PathBuf, PathBuf)>) {
        (self.files.paths, self.nodes.links)
    }
}

impl SolutionExplorer {
    /// Returns whether everything that is selected can be copied and cut now (FILEOP-004, FILEOP-007).
    pub(crate) fn can_copy_here(&self, app: &App) -> bool {
        if self.check_can_operate(app).is_err() {
            return false;
        }
        match self.several_nodes(app).map(|several| several.common().kind) {
            Some(kind) => matches!(kind, CommonKind::Files | CommonKind::Folders | CommonKind::FilesAndFolders),
            None => self.nodes_or_selected(&CommandArguments::default()).and_then(|nodes| self.items_to_copy(&nodes, false)).is_ok(),
        }
    }

    /// Returns whether the node with the key `key` was cut.
    pub(crate) fn is_cut(&self, key: &NodeKey) -> bool {
        self.cut.as_ref().is_some_and(|cut| cut.nodes.keys.contains(key))
    }

    /// Returns whether anything was cut and not pasted yet.
    pub(crate) const fn has_cut(&self) -> bool {
        self.cut.is_some()
    }

    /// Puts the files and folders of the nodes that `arguments` name, or of the selected ones, on the clipboard, to be moved when `is_cut` (FILEOP-120).
    /// Returns the number of the operation.
    pub(crate) fn copy_items(&mut self, arguments: &CommandArguments, is_cut: bool, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.begin_copying(arguments, is_cut, context).map_err(|reason| {
            let nodes = self.nodes_or_selected(arguments).unwrap_or_default();
            let tree = self.shown_tree().map(|shown| shown.solution_tree());
            let places = tree.map(|known| nodes.iter().filter_map(|node_id| path_at_or_above(known, *node_id)).collect()).unwrap_or_default();
            CommandDispatcher::reason_naming_files(context, reason, places, NOT_COPIED)
        })
    }

    /// Does what [`Self::copy_items`] says.
    fn begin_copying(&mut self, arguments: &CommandArguments, is_cut: bool, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_can_operate(context)?;
        let items = self.items_to_copy(&self.nodes_or_selected(arguments)?, is_cut)?;
        let access = FileAccess::now(context);
        items.files.paths.iter().try_for_each(|path| access.check(path, None))?;
        Ok(self.start_copying(items, context))
    }

    /// Returns the files and folders that `nodes` stand for. What is in one of the folders goes with it and is not named again. When a project or a solution
    /// folder only links to one of them, they go onto the clipboard as copies even when they are cut, so that no other program moves the real file.
    ///
    /// # Errors
    ///
    /// Returns which node stands for no file or folder (FILEOP-007).
    pub(crate) fn items_to_copy(&self, nodes: &[NodeId], is_cut: bool) -> Result<ItemsToCopy, String> {
        let tree = self.shown_tree().ok_or_else(no_solution)?.solution_tree();
        let mut paths = Vec::with_capacity(nodes.len());
        let mut folders: HashSet<&Path> = HashSet::new();
        let mut chosen = CutNodes::default();
        let mut is_any_link = false;
        for node_id in nodes {
            let node = tree.node(*node_id).ok_or_else(no_selection)?;
            let is_folder = matches!(node.kind(), NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder);
            let is_item = is_folder || matches!(node.kind(), NodeKind::File(_));
            let path = node.path().filter(|_| is_item).ok_or_else(|| {
                let action = if is_cut { "cut" } else { "copied" };
                format!("{} cannot be {action}.", node.text())
            })?;
            if is_folder {
                folders.insert(path);
            }
            let item = ProjectItem::of_node(tree, *node_id).ok();
            is_any_link |= item.as_ref().is_none_or(|known| known.is_link);
            chosen.links.extend(item.filter(|known| known.is_link).map(|known| (known.path, known.project_path)));
            paths.push(path);
            chosen.keys.insert(node.key().clone());
        }
        let mut named: HashSet<&Path> = HashSet::with_capacity(paths.len());
        paths.retain(|path| named.insert(path) && !path.ancestors().skip(1).any(|above| folders.contains(above)));
        let files = CopiedFiles { paths: paths.into_iter().cloned().collect(), is_cut: is_cut && !is_any_link };
        Ok(ItemsToCopy { files, nodes: chosen, is_cut })
    }

    /// Starts to put `items` on the clipboard, and returns the operation's number.
    fn start_copying(&mut self, items: ItemsToCopy, context: &mut Context<'_, Self>) -> u64 {
        let ItemsToCopy { files, nodes, is_cut } = items;
        let cut_nodes = is_cut.then_some(nodes);
        let done = if is_cut { "cut" } else { "copied" };
        let stop: Arc<AtomicBool> = Arc::default();
        let kind = if is_cut { FileOperationKind::Cut } else { FileOperationKind::Copy };
        let target = if let [one] = files.paths.as_slice() { file_name(one) } else { format!("{} items", files.paths.len()) };
        let number = self.begin_operation(kind, target.clone(), files.paths.len(), Arc::clone(&stop), context);
        if let [one] = files.paths.as_slice() {
            self.operations.set_target_file(one.clone());
        }
        let origin = CommandDispatcher::origin(context);
        let clipboard = FileClipboardInUse::of(context);
        let files = Arc::new(files);
        let executor = context.background_executor().clone();
        let putting = context.background_executor().spawn(put_files(clipboard, (Arc::clone(&files), done), stop, executor));
        context
            .spawn(async move |explorer, task_context| {
                let outcome = putting.await;
                task_context.update(|app| {
                    let Some(shown) = explorer.upgrade() else { return };
                    CommandDispatcher::run_for(app, origin, |origin_app| {
                        shown.update(origin_app, |this, end_context| this.end_copying(target, &files, cut_nodes, outcome, end_context));
                    });
                });
            })
            .detach();
        number
    }

    /// Records how putting `files` on the clipboard ended, and says so in the status bar, where they are called `target`. The nodes `cut_nodes`
    /// are cut from now on, if there are any.
    fn end_copying(
        &mut self,
        target: String,
        files: &Arc<CopiedFiles>,
        cut_nodes: Option<CutNodes>,
        outcome: Result<ClipboardMark, ItemProblem>,
        context: &mut Context<'_, Self>,
    ) {
        match outcome {
            Ok(mark) => {
                self.operations.set_done(files.paths.len());
                self.operations.finish(OperationResult::Succeeded, None);
                StatusMessage::set(context, StatusMessage::READY);
                // What was cut before is not on the clipboard any more, whatever this is.
                self.cut = cut_nodes.map(|nodes| CutItems { nodes, files: Arc::clone(files), mark, _watch: Self::watch_clipboard(context) });
                self.clipboard_view.see(mark, Some(Arc::clone(files)));
                self.refresh_rows(context);
            }
            Err(ItemProblem::Stopped) => self.end_stopped(context),
            Err(ItemProblem::Refused { message, file }) => {
                let named: Vec<PathBuf> = files.paths.iter().cloned().chain(file).collect();
                StatusMessage::set_naming_files(context, message.clone(), named.clone(), NOT_COPIED);
                self.operations.fail(CreationFailure { item: target, reason: message.clone(), message }, named);
            }
        }
        context.notify();
    }

    /// Returns a task that ends the cut once something else is on the clipboard.
    fn watch_clipboard(context: &Context<'_, Self>) -> Task<()> {
        context.spawn(async move |explorer, task_context| {
            loop {
                task_context.background_executor().timer(WATCH_PAUSE).await;
                let is_still_cut = explorer.update(task_context, Self::follow_clipboard);
                if !is_still_cut.unwrap_or(false) {
                    return;
                }
            }
        })
    }

    /// Ends the cut if something else is on the clipboard by now. Returns whether anything is still cut.
    fn follow_clipboard(&mut self, context: &mut Context<'_, Self>) -> bool {
        let mark = FileClipboardInUse::of(context).mark();
        if self.cut.as_ref().is_some_and(|cut| cut.mark == mark) {
            return true;
        }
        self.end_cut(context);
        false
    }

    /// Draws what was cut as before.
    fn end_cut(&mut self, context: &mut Context<'_, Self>) {
        if self.cut.take().is_some() {
            self.refresh_rows(context);
            context.notify();
        }
    }

    /// Takes back Cut: nothing is cut any more, and the clipboard is empty unless something else is on it by now (FILEOP-121).
    ///
    /// # Errors
    ///
    /// Returns that nothing was cut.
    pub(crate) fn cancel_cut(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let mark = self.cut.as_ref().map(|cut| cut.mark).ok_or_else(|| "Nothing is cut.".to_owned())?;
        self.forget_cut(mark, context);
        Ok(())
    }

    /// Returns the links among what was cut here, each with the project that links to it, when the clipboard with the mark `mark` still holds that. `None`
    /// says that what it holds was not cut here.
    pub(crate) fn links_cut_with(&self, mark: ClipboardMark) -> Option<Vec<(PathBuf, PathBuf)>> {
        self.cut.as_ref().filter(|cut| cut.mark == mark).map(|cut| cut.nodes.links.clone())
    }

    /// Takes back Cut when what was at `old`, which has another name now, or something in it was cut: the clipboard would lead to nothing (FILEOP-121). What
    /// Paste moves itself ends the cut in its own way.
    pub(crate) fn follow_renamed_cut(&mut self, old: &Path, context: &mut Context<'_, Self>) {
        let Some(cut) = self.cut.as_ref().filter(|_| !self.operations.is_pasting()) else { return };
        if cut.files.paths.iter().any(|path| path.starts_with(old)) {
            self.forget_cut(cut.mark, context);
        }
    }

    /// Ends the cut, and empties the clipboard if it still has the mark `mark`.
    pub(crate) fn forget_cut(&mut self, mark: ClipboardMark, context: &mut Context<'_, Self>) {
        self.end_cut(context);
        let clipboard = FileClipboardInUse::of(context);
        let executor = context.background_executor().clone();
        let emptying = async move {
            if let Err(error) = try_often(|| clipboard.empty(mark), &executor).await {
                tracing::warn!(%error, "the clipboard still has the files that were cut");
            }
        };
        context.background_executor().spawn(emptying).detach();
    }
}

/// Puts `files` on `clipboard`, unless `stop` is set before it takes them. A message says that they were not `done`, such as "cut". Returns the mark that the
/// clipboard has then.
///
/// # Errors
///
/// Returns that one of the files is gone, why the clipboard did not take them, or that the user stopped it. The clipboard is as it was then.
async fn put_files(
    clipboard: Arc<dyn FileClipboard>,
    (files, done): (Arc<CopiedFiles>, &'static str),
    stop: Arc<AtomicBool>,
    executor: BackgroundExecutor,
) -> Result<ClipboardMark, ItemProblem> {
    for path in &files.paths {
        if stop.load(Ordering::Relaxed) {
            return Err(ItemProblem::Stopped);
        }
        if let Err(error) = fs::symlink_metadata(path) {
            let message = format!("Nothing was {done}, because {} cannot be found: {error}.", file_name(path));
            return Err(ItemProblem::Refused { message, file: Some(path.clone()) });
        }
    }
    try_often(|| clipboard.put(&files), &executor)
        .await
        .map_err(|error| ItemProblem::Refused { message: format!("The clipboard did not take the files: {error}."), file: None })
}

/// Does `attempt` until it succeeds, a few times.
///
/// # Errors
///
/// Returns why the last attempt failed.
pub(crate) async fn try_often<Done, Problem>(attempt: impl Fn() -> Result<Done, Problem>, executor: &BackgroundExecutor) -> Result<Done, Problem> {
    for _ in 1..ATTEMPTS {
        if let Ok(done) = attempt() {
            return Ok(done);
        }
        executor.timer(PAUSE).await;
    }
    attempt()
}
