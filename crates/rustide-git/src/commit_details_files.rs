//! The [`CommitDetailsFiles`] type: the files of a commit with the comparison of the chosen one (GITHISTORY-050, COMPARE-072).

use std::{
    collections::BTreeSet,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, Pixels, Point, Subscription, Task, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, FileAccess, TreeView, TreeViewEvent, active_document};

use crate::{
    CommitFile, GitMessage, GitRepositoryWindow, GitService, RepositoryPath,
    agent_paths::{NO_SUCH_NAME, follow_then},
    changes_commands::COMPARE_WITH_PREVIOUS,
    changes_rows::absolute_os_path,
    commit_file_tree::{CommitFileTree, CommitTreeRow},
    history_comparison::DetailsComparison,
    history_details_tab::CommitDetailsTab,
    history_window::commit_file_tree_row,
};

/// Shows the comparison of one of the files of the commit whose details are shown.
pub(crate) const CHOOSE_COMMIT_FILE: CommandId = CommandId::new("git.choose-commit-file");

/// The input of [`CHOOSE_COMMIT_FILE`].
const PATH: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path below the repository's top folder, as git.commit-files gives it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The files of a commit as a tree, and the comparison of the chosen one with the version before. The Git Repository window and the tab with the details of a
/// commit each have one, and place its two parts.
pub(crate) struct CommitDetailsFiles {
    /// The Git feature.
    service: WeakEntity<GitService>,
    /// The commit, unless no details are shown.
    commit: Option<String>,
    /// The files that it changes, once they were read.
    files: Vec<CommitFile>,
    /// The read of the files that is under way, which ends when it is dropped.
    reading: Option<Task<()>>,
    /// The folders that are collapsed.
    collapsed: BTreeSet<String>,
    /// The rows of the tree.
    rows: Arc<[CommitTreeRow]>,
    /// The tree.
    tree: Entity<TreeView>,
    /// The chosen file.
    chosen: Option<RepositoryPath>,
    /// What looks whether an agent may use the file that it wants to be shown. Until that is known, the one before stays chosen.
    checking: Option<Task<()>>,
    /// The comparison of the chosen file.
    pub(crate) comparison: DetailsComparison,
    /// Follows the tree.
    _subscription: Subscription,
}

/// What whoever shows the files is told.
#[derive(Debug, Clone)]
pub(crate) enum CommitDetailsFilesEvent {
    /// The files of the commit are being read.
    Began,
    /// The files of the commit were read.
    Arrived,
    /// The context menu of the file at the path was asked for, at a place of the window.
    MenuRequested(PathBuf, Point<Pixels>),
}

impl CommitDetailsFiles {
    /// Creates it without a commit, for the repository that `service` shows.
    pub(crate) fn new(service: &Entity<GitService>, context: &mut Context<'_, Self>) -> Self {
        let tree = context.new(|tree_context| {
            let theme = ActiveTheme::of(tree_context);
            let (metrics, colors) = (&theme.metrics, &theme.colors);
            TreeView::new()
                .with_name("git-commit-files")
                .without_status_slot()
                .with_row_geometry(metrics.git_changes_tree_row_height, metrics.git_changes_tree_indent)
                .with_row_colors(colors.git_tree_file_text, colors.git_tree_dim_text, colors.git_tree_row_hover_fill)
        });
        let subscription = context.subscribe(&tree, |this, _, event, event_context| this.follow_tree(event, event_context));
        Self {
            service: service.downgrade(),
            commit: None,
            files: Vec::new(),
            reading: None,
            collapsed: BTreeSet::new(),
            rows: Arc::default(),
            tree,
            chosen: None,
            checking: None,
            comparison: DetailsComparison::new(),
            _subscription: subscription,
        }
    }

    /// Returns the commit.
    pub(crate) fn commit(&self) -> Option<&str> {
        self.commit.as_deref()
    }

    /// Returns the files of the commit, as far as they were read.
    pub(crate) fn files(&self) -> &[CommitFile] {
        &self.files
    }

    /// Returns whether the files are being read.
    pub(crate) const fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Returns the tree of the files.
    pub(crate) const fn tree(&self) -> &Entity<TreeView> {
        &self.tree
    }

    /// Reads the files of `commit`, unless it is shown already, and chooses the topmost. Until then the comparison before stays. Without a commit nothing is
    /// shown.
    pub(crate) fn show(&mut self, commit: Option<&str>, context: &mut Context<'_, Self>) {
        if self.commit.as_deref() == commit {
            return;
        }
        self.commit = commit.map(str::to_owned);
        self.files.clear();
        self.collapsed.clear();
        self.chosen = None;
        self.reading = None;
        self.checking = None;
        // The tree goes on drawing the rows before until the new ones are there. Nothing can be done with them.
        self.rows = Arc::default();
        context.notify();
        let Some(id) = self.commit.clone() else {
            self.arrange(context);
            self.compare_chosen(context);
            return;
        };
        let known = self.service.upgrade().and_then(|service| {
            let git = service.read(context);
            Some((git.state().snapshot()?.top_folder.clone(), git.repository_reader()))
        });
        let Some((top_folder, reader)) = known else { return };
        let reading = context.background_spawn(async move { reader.read_commit_files(&top_folder, &id) });
        self.reading = Some(context.spawn(async move |details: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let files = reading.await;
            let taken = details.update(task_context, |this, update_context| this.take(files, update_context));
            tracing::trace!(is_there = taken.is_ok(), "the files of a commit were read");
        }));
        context.emit(CommitDetailsFilesEvent::Began);
    }

    /// Takes over the files that were read, or none when they could not be read.
    fn take(&mut self, files: Result<Vec<CommitFile>, GitMessage>, context: &mut Context<'_, Self>) {
        self.reading = None;
        match files {
            Ok(read) => {
                self.files = read;
                context.emit(CommitDetailsFilesEvent::Arrived);
            }
            Err(message) => tracing::warn!(reason = message.reason(), "the files of a commit could not be read"),
        }
        self.chosen = self.files.first().map(|file| file.path.clone());
        self.arrange(context);
        self.compare_chosen(context);
        context.notify();
    }

    /// Shows the comparison of the file at `path`, once it is read, on behalf of whoever runs the command (COMPARE-072).
    ///
    /// # Errors
    ///
    /// Returns why not: an agent may not use the file, or the commit does not change it.
    pub(crate) fn choose(&mut self, path: &RepositoryPath, context: &mut Context<'_, Self>) -> Result<(), String> {
        let access = FileAccess::now(context);
        let service = self.service.upgrade().ok_or_else(|| "The Git feature has ended.".to_owned())?;
        let top_folder = service.read(context).state().usable_snapshot()?.top_folder.clone();
        let named = |place: &RepositoryPath| match absolute_os_path(&top_folder, place) {
            Some(on_disk) => access.check(&on_disk, None).map(|()| Some(on_disk)),
            None if access.is_unrestricted() => Ok(None),
            None => Err(NO_SUCH_NAME.to_owned()),
        };
        // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
        named(path)?;
        let file = self.files.iter().find(|file| file.path == *path);
        let file = file.ok_or_else(|| format!("{} is not one of the files of this commit.", path.to_shown_text()))?;
        let paths: Vec<PathBuf> =
            [file.old_path.as_ref(), Some(&file.path)].into_iter().flatten().map(named).collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect();
        self.checking = None;
        if access.is_unrestricted() {
            self.select(path, context);
            return Ok(());
        }
        // Only the disk knows where the paths lead. What is shown stays until then.
        let wanted = path.clone();
        self.checking = Some(follow_then(paths, access, context, move |this, checked, update_context| {
            this.checking = None;
            if checked.is_ok() {
                this.select(&wanted, update_context);
            }
        }));
        Ok(())
    }

    /// Chooses the file at `path` and shows its comparison.
    fn select(&mut self, path: &RepositoryPath, context: &mut Context<'_, Self>) {
        self.chosen = Some(path.clone());
        let row = self.chosen_row();
        self.tree.update(context, |tree, tree_context| {
            tree.set_selected(row, tree_context);
            if let Some(index) = row {
                tree.scroll_to_row(index);
            }
        });
        self.compare_chosen(context);
        context.notify();
    }

    /// Returns the row of the chosen file, unless it is in a collapsed folder.
    fn chosen_row(&self) -> Option<usize> {
        let chosen = self.chosen.as_ref()?;
        self.rows.iter().position(|row| row.path.as_ref() == Some(chosen))
    }

    /// Gives the tree its rows.
    fn arrange(&mut self, context: &mut Context<'_, Self>) {
        self.rows = CommitFileTree::build(&self.files, &self.collapsed).rows.into();
        let (rows, chosen) = (Arc::clone(&self.rows), self.chosen_row());
        self.tree.update(context, |tree, tree_context| {
            let source = move |range: Range<usize>, _: &App| range.filter_map(|index| rows.get(index)).map(commit_file_tree_row).collect();
            tree.set_row_source(self.rows.len(), source, chosen, tree_context);
        });
    }

    /// Handles what the pointer and the keys do in the tree.
    fn follow_tree(&mut self, event: &TreeViewEvent, context: &mut Context<'_, Self>) {
        match event {
            TreeViewEvent::Selected(index) => {
                let Some(row) = self.rows.get(*index) else { return };
                if let Some(path) = &row.path {
                    run_later(CHOOSE_COMMIT_FILE, CommandArguments::default().with("path", path.to_text()), context);
                } else {
                    // A folder is only a place on the way to the next file.
                    let selected = Some(*index);
                    self.tree.update(context, |tree, tree_context| tree.set_selected(selected, tree_context));
                }
            }
            TreeViewEvent::Toggled(index) => {
                if let Some(folder) = self.rows.get(*index).filter(|row| row.is_folder) {
                    let key = folder.tooltip.clone();
                    if !self.collapsed.remove(&key) {
                        self.collapsed.insert(key);
                    }
                    self.arrange(context);
                    context.notify();
                }
            }
            TreeViewEvent::Activated(index) => {
                if let Some((path, commit)) = self.path_of_row(*index, context).zip(self.commit.clone()) {
                    let arguments = CommandArguments::default().with("path", path.to_string_lossy().into_owned()).with("commit", commit);
                    run_later(COMPARE_WITH_PREVIOUS, arguments, context);
                }
            }
            TreeViewEvent::ContextMenuRequested { index, position } => {
                if let Some(path) = self.path_of_row(*index, context) {
                    context.emit(CommitDetailsFilesEvent::MenuRequested(path, *position));
                }
            }
            TreeViewEvent::ButtonPressed { .. } | TreeViewEvent::HeadingClicked(_) => {}
        }
    }

    /// Returns the path on this computer of the file in the row at `index`, if it is one.
    fn path_of_row(&self, index: usize, app: &App) -> Option<PathBuf> {
        let service = self.service.upgrade()?;
        let top_folder: &Path = &service.read(app).state().snapshot()?.top_folder;
        absolute_os_path(top_folder, self.rows.get(index)?.path.as_ref()?)
    }

    /// Shows the comparison of the chosen file.
    fn compare_chosen(&mut self, context: &mut Context<'_, Self>) {
        let wanted = self.commit.clone().zip(self.chosen.clone());
        let Some(service) = self.service.upgrade() else { return };
        self.follow_chosen_file(wanted, &service, context);
    }
}

impl EventEmitter<CommitDetailsFilesEvent> for CommitDetailsFiles {}

/// Returns the files of the details that the active tab shows: those of a commit's own tab, or those in the Git Repository window.
fn active_files(app: &App) -> Option<Entity<CommitDetailsFiles>> {
    let view = active_document(app)?.view().clone();
    let files = match view.downcast::<CommitDetailsTab>() {
        Ok(tab) => tab.read(app).files().clone(),
        Err(other) => other.downcast::<GitRepositoryWindow>().ok()?.read(app).details_files().clone(),
    };
    files.read(app).commit.is_some().then_some(files)
}

/// Registers the command that chooses a file in the details of a commit.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_commit_files(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(CHOOSE_COMMIT_FILE, "Compare File of Commit").with_parameters(PATH).with_agent_access(AgentAccess::Harmless);
    let run = Rc::new(|arguments: &CommandArguments, run_app: &mut App| {
        let files = active_files(run_app).ok_or_else(|| "The active tab shows no details of a commit.".to_owned())?;
        let place = arguments.get("path").and_then(RepositoryPath::from_text).ok_or_else(|| "The path is missing or is none.".to_owned())?;
        files.update(run_app, |shown, context| shown.choose(&place, context))
    });
    CommandDispatcher::register(app, command, Some(run))?;
    CommandDispatcher::set_enablement(app, CHOOSE_COMMIT_FILE, Rc::new(|enabled_app| active_files(enabled_app).is_some()));
    Ok(())
}

/// Runs `command` with `arguments` once the event at hand is over.
fn run_later(command: CommandId, arguments: CommandArguments, context: &mut Context<'_, CommitDetailsFiles>) {
    context.defer(move |app| {
        let outcome = CommandDispatcher::run(command, &arguments, app);
        tracing::debug!(%command, ?outcome, "a command of the files of a commit");
    });
}
