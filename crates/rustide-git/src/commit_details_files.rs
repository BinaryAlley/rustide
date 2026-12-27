//! The [`CommitDetailsFiles`] type: the files of a commit with the comparison of the chosen one (GITHISTORY-050, COMPARE-072).

use std::{
    collections::BTreeSet,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _, IntoElement as _, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Styled as _, Subscription, Task, WeakEntity, Window, div,
};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, MenuItem, ParameterKind};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, AgentConnections, CommandDispatcher, FileAccess, StatusMessage, TreeView, TreeViewEvent, active_document, to_color, to_pixels,
};

use crate::{
    ChangeKind, CommitFile, GitRepositoryWindow, GitService, RepositoryPath,
    agent_paths::{check_named, follow_then, path_argument},
    changes_commands::COMPARE_WITH_PREVIOUS,
    changes_rows::absolute_os_path,
    commit_file_tree::{CommitFileTree, CommitTreeRow},
    commit_files_state::unreadable_files,
    compared_commits_commands::FOLDER,
    history_commands::{FileOfDetails, commit_file_context_menu},
    history_comparison::DetailsComparison,
    history_details_tab::CommitDetailsTab,
    history_window::commit_file_tree_row,
    previous_version::CommitRepository,
    repository_snapshot::named_place_in,
};

/// Shows the comparison of one of the files of the commit whose details are shown.
pub(crate) const CHOOSE_COMMIT_FILE: CommandId = CommandId::new("git.choose-commit-file");

/// Collapses or expands a folder of the files of the commit whose details are shown.
pub(crate) const TOGGLE_COMMIT_FOLDER: CommandId = CommandId::new("git.toggle-commit-folder");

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
    /// The repository that the commit was shown from, to which its files belong whichever one is shown later, unless there was none that could be used.
    repository: Option<CommitRepository>,
    /// The files that it changes, once they were read.
    files: Vec<CommitFile>,
    /// Why the files could not be read, if so.
    problem: Option<String>,
    /// The read of the files that is under way, which ends when it is dropped.
    reading: Option<Task<()>>,
    /// The folders that are collapsed.
    collapsed: BTreeSet<String>,
    /// The rows of the tree.
    rows: Arc<[CommitTreeRow]>,
    /// The tree.
    tree: Entity<TreeView>,
    /// The focus of the tree, with which it takes the keys.
    tree_focus: FocusHandle,
    /// The chosen file.
    chosen: Option<RepositoryPath>,
    /// The file that is to be chosen instead of the topmost once the files are there, and who wants that.
    wanted: Option<(RepositoryPath, CommandOrigin)>,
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
    /// The files of the commit were read, or could not be read.
    Arrived,
    /// The context menu of the file at the path was asked for, at a place of the window.
    MenuRequested(PathBuf, Point<Pixels>),
}

impl CommitDetailsFiles {
    /// Creates it without a commit, for the repository that `service` shows.
    pub(crate) fn new(service: &Entity<GitService>, context: &mut Context<'_, Self>) -> Self {
        let tree_focus = context.focus_handle();
        let focus = tree_focus.clone();
        let tree = context.new(|tree_context| {
            let theme = ActiveTheme::of(tree_context);
            let (metrics, colors) = (&theme.metrics, &theme.colors);
            TreeView::new()
                .with_name("git-commit-files")
                .with_focus_handle(focus)
                .without_status_slot()
                .with_row_geometry(metrics.git_changes_tree_row_height, metrics.git_changes_tree_indent)
                .with_row_colors(colors.git_tree_file_text, colors.git_tree_dim_text, colors.git_tree_row_hover_fill)
        });
        let subscription = context.subscribe(&tree, |this, _, event, event_context| this.follow_tree(event, event_context));
        Self {
            service: service.downgrade(),
            commit: None,
            repository: None,
            files: Vec::new(),
            problem: None,
            reading: None,
            collapsed: BTreeSet::new(),
            rows: Arc::default(),
            tree,
            tree_focus,
            chosen: None,
            wanted: None,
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

    /// Returns the repository of the commit.
    ///
    /// # Errors
    ///
    /// Returns that there was none that could be used, in a sentence.
    pub(crate) fn repository(&self) -> Result<&CommitRepository, String> {
        self.repository.as_ref().ok_or_else(|| "The repository of this commit is not known.".to_owned())
    }

    /// Returns the context menu of the file at `path` on this computer, or no rows without a commit (GITHISTORY-050).
    pub(crate) fn context_menu(&self, path: &Path, app: &App) -> Vec<MenuItem> {
        let (Some(commit), Ok(CommitRepository { top_folder, .. })) = (&self.commit, self.repository()) else { return Vec::new() };
        let is_this = |file: &CommitFile| absolute_os_path(top_folder, &file.path).is_some_and(|named| named == path);
        let begins = self.files.iter().any(|file| file.kind == ChangeKind::Added && is_this(file));
        let shown = self.service.upgrade();
        let is_shown_here = shown.is_some_and(|service| service.read(app).state().snapshot().is_some_and(|snapshot| snapshot.top_folder == *top_folder));
        let file = match (begins, is_shown_here) {
            (false, true) => FileOfDetails::Changed,
            (true, true) => FileOfDetails::Begun,
            (false, false) => FileOfDetails::ChangedElsewhere,
            (true, false) => FileOfDetails::BegunElsewhere,
        };
        commit_file_context_menu(&path.to_string_lossy(), commit, file)
    }

    /// Returns why the files could not be read, if so.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Returns the heading above the files. Their number is not known when they could not be read.
    pub(crate) fn heading(&self) -> String {
        if self.problem.is_some() { "Changes".to_owned() } else { format!("Changes ({})", self.files.len()) }
    }

    /// Draws why the files could not be read, which stands in the place of the tree, if so (GITHISTORY-050).
    pub(crate) fn render_problem(&self, theme: &Theme) -> Option<AnyElement> {
        let problem = self.problem.clone()?;
        let line = div().debug_selector(|| "git-details-problem".to_owned()).whitespace_normal().p(to_pixels(theme.metrics.git_history_gap_medium));
        Some(line.text_color(to_color(theme.colors.text_secondary)).child(problem).into_any_element())
    }

    /// Returns whether the files are being read.
    pub(crate) const fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Draws the tree of the files of `details`. A press in it gives it the focus, with which it takes the keys (GITHISTORY-050).
    pub(crate) fn render_tree(details: &Entity<Self>, app: &App) -> AnyElement {
        let shown = details.read(app);
        let focus_on_press = |focus: FocusHandle| move |_: &MouseDownEvent, window: &mut Window, press_app: &mut App| window.focus(&focus, press_app);
        let tree = shown.tree.clone();
        let key_down = move |event: &KeyDownEvent, _: &mut Window, key_app: &mut App| {
            if tree.update(key_app, |view, tree_context| view.key_down(event, tree_context)) {
                key_app.stop_propagation();
            }
        };
        div()
            .size_full()
            .track_focus(&shown.tree_focus)
            .on_mouse_down(MouseButton::Left, focus_on_press(shown.tree_focus.clone()))
            .on_mouse_down(MouseButton::Right, focus_on_press(shown.tree_focus.clone()))
            .on_key_down(key_down)
            .child(shown.tree.clone())
            .into_any_element()
    }

    /// Reads the files of `commit`, unless it is shown already, and chooses the topmost. Until then the comparison before stays. Without a commit nothing is
    /// shown.
    pub(crate) fn show(&mut self, commit: Option<&str>, context: &mut Context<'_, Self>) {
        if self.commit.as_deref() == commit {
            return;
        }
        self.commit = commit.map(str::to_owned);
        self.repository = None;
        self.files.clear();
        self.problem = None;
        self.collapsed.clear();
        self.chosen = None;
        self.reading = None;
        self.wanted = None;
        self.checking = None;
        // The tree goes on drawing the rows before until the new ones are there. Nothing can be done with them.
        self.rows = Arc::default();
        context.notify();
        let Some(id) = self.commit.clone() else {
            self.arrange(context);
            self.compare_chosen(context);
            return;
        };
        let known = self.service.upgrade().ok_or_else(|| "The Git feature has ended.".to_owned()).and_then(|service| {
            let git = service.read(context);
            Ok((CommitRepository::shown(git.state().usable_snapshot()?, &id), git.repository_reader()))
        });
        let (repository, reader) = match known {
            Ok(both) => both,
            Err(reason) => return self.take(Err(unreadable_files(&reason)), context),
        };
        let top_folder = repository.top_folder.clone();
        self.repository = Some(repository);
        let reading = context.background_spawn(async move { reader.read_commit_files(&top_folder, &id) });
        self.reading = Some(context.spawn(async move |details: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let files = reading.await;
            let taken =
                details.update(task_context, |this, update_context| this.take(files.map_err(|message| unreadable_files(message.reason())), update_context));
            tracing::trace!(is_there = taken.is_ok(), "the files of a commit were read");
            task_context.update(|app| Self::choose_wanted(&details, app));
        }));
        context.emit(CommitDetailsFilesEvent::Began);
    }

    /// Takes over the files that were read, or why they could not be read.
    fn take(&mut self, files: Result<Vec<CommitFile>, String>, context: &mut Context<'_, Self>) {
        self.reading = None;
        match files {
            Ok(read) => self.files = read,
            Err(problem) => {
                tracing::warn!(problem, "the files of a commit could not be read");
                self.problem = Some(problem);
                self.wanted = None;
            }
        }
        context.emit(CommitDetailsFilesEvent::Arrived);
        self.arrange(context);
        // Git names the files in another order than the tree has them.
        let topmost = self.rows.iter().find_map(|row| row.path.clone());
        // What a person wants is shown at once. For an agent it is first looked up where the file leads.
        let known = &self.files;
        let is_ready =
            |(path, origin): &mut (RepositoryPath, CommandOrigin)| !matches!(origin, CommandOrigin::Agent(_)) && known.iter().any(|file| file.path == *path);
        match self.wanted.take_if(is_ready).map(|(path, _)| path).or(topmost) {
            Some(first) => self.select(&first, context),
            None => self.compare_chosen(context),
        }
        context.notify();
    }

    /// Shows the comparison of the file at `path` as [`Self::choose`] does, once the files are there. When they could not be read, the details say so already
    /// (GITHISTORY-050).
    ///
    /// # Errors
    ///
    /// Returns why not, when that is known now. Otherwise the status bar says it later.
    pub(crate) fn choose_when_read(&mut self, path: RepositoryPath, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.reading.is_some() {
            self.wanted = Some((path, CommandDispatcher::origin(context)));
            return Ok(());
        }
        if self.problem.is_some() { Ok(()) } else { self.choose(&path, context) }
    }

    /// Chooses the file that was wanted before the files of `details` were there, on behalf of the one who wants it.
    fn choose_wanted(details: &WeakEntity<Self>, app: &mut App) {
        let Ok(Some((path, origin))) = details.update(app, |this, _| this.wanted.take()) else { return };
        if AgentConnections::has_ended(app, origin) {
            return;
        }
        CommandDispatcher::run_for(app, origin, |origin_app| {
            if let Ok(Err(problem)) = details.update(origin_app, |this, context| this.choose(&path, context)) {
                StatusMessage::set(origin_app, problem);
            }
        });
    }

    /// Shows the comparison of the file at `path`, once it is read, on behalf of whoever runs the command (COMPARE-072). An agent is told whether the commit
    /// changes the file only once it is known that the path leads where it may use files (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why not: an agent may not use the file by its name, or the commit does not change it.
    pub(crate) fn choose(&mut self, path: &RepositoryPath, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (access, top_folder) = (FileAccess::now(context), self.repository()?.top_folder.clone());
        let named = |place: &RepositoryPath| check_named(&top_folder, place, &access);
        // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
        named(path)?;
        let known = self.files.iter().find(|file| file.path == *path);
        // The path that a file had before is told as one by the state with the files, so nothing has to be looked up to say that it is not chosen by it.
        let is_former_path = || self.files.iter().any(|file| file.old_path.as_ref() == Some(path));
        if known.is_none() && (access.is_unrestricted() || is_former_path()) {
            return Err(not_in_commit(path));
        }
        let before = known.and_then(|file| file.old_path.as_ref());
        let paths: Vec<PathBuf> = [before, Some(path)].into_iter().flatten().map(named).collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect();
        self.checking = None;
        if access.is_unrestricted() {
            self.select(path, context);
            return Ok(());
        }
        // Only the disk knows where the paths lead. What is shown stays until then.
        let wanted = path.clone();
        self.checking = Some(follow_then(paths, access, context, move |this, checked, update_context| {
            this.checking = None;
            if checked.is_err() {
                return;
            }
            if this.files.iter().any(|file| file.path == wanted) {
                this.select(&wanted, update_context);
            } else {
                StatusMessage::set(update_context, not_in_commit(&wanted));
            }
        }));
        Ok(())
    }

    /// Collapses or expands the folder at `path`, on behalf of whoever runs the command (GITHISTORY-050). An agent is told whether the commit changes something
    /// in it only once it is known that the path leads where it may use files (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why not: an agent may not use the folder by its name, or the commit changes nothing in it.
    pub(crate) fn toggle_folder(&mut self, path: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let access = FileAccess::now(context);
        // First, so that nothing else is said about a folder outside (MCPOPTIONS-062).
        let named = check_named(&self.repository()?.top_folder, &RepositoryPath::from_bytes(path.as_bytes().to_vec()), &access)?;
        if access.is_unrestricted() {
            return self.toggle_shown_folder(path, context);
        }
        let (folder, commit) = (path.to_owned(), self.commit.clone());
        let checking = follow_then(named.into_iter().collect(), access, context, move |this, checked, update_context| {
            if checked.is_ok()
                && this.commit == commit
                && let Err(problem) = this.toggle_shown_folder(&folder, update_context)
            {
                StatusMessage::set(update_context, problem);
            }
        });
        // Each such command counts, so a later one does not take the place of this one.
        checking.detach();
        Ok(())
    }

    /// Collapses or expands the folder at `path`, which may be used.
    ///
    /// # Errors
    ///
    /// Returns that the commit changes nothing in it.
    fn toggle_shown_folder(&mut self, path: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !CommitFileTree::has_folder(&self.files, path) {
            return Err("There is no such folder among the files of this commit.".to_owned());
        }
        if !self.collapsed.remove(path) {
            self.collapsed.insert(path.to_owned());
        }
        self.arrange(context);
        context.notify();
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

    /// Gives the tree its rows. A folder that was selected stays so, for the next key, and otherwise it is the chosen file.
    fn arrange(&mut self, context: &mut Context<'_, Self>) {
        let selected = self.tree.read(context).selected_index().and_then(|index| self.rows.get(index));
        let folder = selected.filter(|row| row.is_folder).map(|row| row.tooltip.clone());
        self.rows = CommitFileTree::build(&self.files, &self.collapsed).rows.into();
        let folder_row = folder.and_then(|path| self.rows.iter().position(|row| row.is_folder && row.tooltip == path));
        let (rows, marked) = (Arc::clone(&self.rows), folder_row.or_else(|| self.chosen_row()));
        self.tree.update(context, |tree, tree_context| {
            let source = move |range: Range<usize>, _: &App| range.filter_map(|index| rows.get(index)).map(commit_file_tree_row).collect();
            tree.set_row_source(self.rows.len(), source, marked, tree_context);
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
            TreeViewEvent::Toggled(index) => self.toggle_row(*index, context),
            TreeViewEvent::Activated(index) => {
                self.toggle_row(*index, context);
                if let Some((path, commit)) = self.path_of_row(*index).zip(self.commit.clone()) {
                    let arguments = CommandArguments::default().with("path", path.to_string_lossy().into_owned()).with("commit", commit);
                    run_later(COMPARE_WITH_PREVIOUS, arguments, context);
                }
            }
            TreeViewEvent::ContextMenuRequested { index, position } => {
                if let Some(path) = self.path_of_row(*index) {
                    context.emit(CommitDetailsFilesEvent::MenuRequested(path, *position));
                }
            }
            TreeViewEvent::ButtonPressed { .. } | TreeViewEvent::HeadingClicked(_) => {}
        }
    }

    /// Collapses or expands the folder in the row at `index`, if it is one, with the command.
    fn toggle_row(&self, index: usize, context: &mut Context<'_, Self>) {
        if let Some(folder) = self.rows.get(index).filter(|row| row.is_folder) {
            run_later(TOGGLE_COMMIT_FOLDER, CommandArguments::default().with("path", folder.tooltip.clone()), context);
        }
    }

    /// Returns the path on this computer of the file in the row at `index`, if it is one.
    fn path_of_row(&self, index: usize) -> Option<PathBuf> {
        absolute_os_path(&self.repository.as_ref()?.top_folder, self.rows.get(index)?.path.as_ref()?)
    }

    /// Shows the comparison of the chosen file.
    fn compare_chosen(&mut self, context: &mut Context<'_, Self>) {
        let wanted = self.commit.clone().zip(self.chosen.clone());
        let Some(service) = self.service.upgrade() else { return };
        self.follow_chosen_file(wanted, &service, context);
    }
}

impl EventEmitter<CommitDetailsFilesEvent> for CommitDetailsFiles {}

/// Returns what is said of the file at `path`, which the commit does not change.
fn not_in_commit(path: &RepositoryPath) -> String {
    format!("{} is not one of the files of this commit.", path.to_shown_text())
}

/// Returns the files of the details that the active tab shows: those of a commit's own tab, or those in the Git Repository window.
fn active_files(app: &App) -> Option<Entity<CommitDetailsFiles>> {
    let view = active_document(app)?.view().clone();
    let files = match view.downcast::<CommitDetailsTab>() {
        Ok(tab) => tab.read(app).files().clone(),
        Err(other) => other.downcast::<GitRepositoryWindow>().ok()?.read(app).details_files().clone(),
    };
    files.read(app).commit.is_some().then_some(files)
}

/// Returns the repository of the details that the active tab shows, when they are those of `commit` and `path` names a file in it. So a file that is compared
/// from them is that of the commit, also when another repository is shown by then (COMPARE-072).
pub(crate) fn repository_of_shown_details(path: &str, commit: &str, app: &App) -> Option<CommitRepository> {
    let files = active_files(app)?;
    let shown = files.read(app);
    let repository = shown.repository.as_ref().filter(|known| shown.commit() == Some(commit) && named_place_in(&known.top_folder, path).is_ok())?;
    Some(repository.clone())
}

/// Registers the commands that choose a file and collapse a folder in the details of a commit.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_commit_files(app: &mut App) -> Result<(), CommandError> {
    register_in_details(app, (CHOOSE_COMMIT_FILE, "Compare File of Commit"), PATH, |shown, arguments, context| {
        shown.choose(&path_argument(arguments)?, context)
    })?;
    register_in_details(app, (TOGGLE_COMMIT_FOLDER, "Expand or Collapse Folder"), FOLDER, |shown, arguments, context| {
        shown.toggle_folder(arguments.get("path").unwrap_or_default(), context)
    })
}

/// Registers the command `id` with `label` and `parameters`, which runs `run` with the files of the details that the active tab shows, and is enabled while it
/// shows some whose files are not unreadable.
fn register_in_details(
    app: &mut App,
    (id, label): (CommandId, &'static str),
    parameters: &'static [CommandParameter],
    run: impl Fn(&mut CommitDetailsFiles, &CommandArguments, &mut Context<'_, CommitDetailsFiles>) -> Result<(), String> + 'static,
) -> Result<(), CommandError> {
    let command = Command::new(id, label).with_parameters(parameters).with_agent_access(AgentAccess::Harmless);
    let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let files = active_files(run_app).ok_or_else(|| "The active tab shows no details of a commit.".to_owned())?;
        files.update(run_app, |shown, context| run(shown, arguments, context))
    });
    CommandDispatcher::register(app, command, Some(handler))?;
    let is_enabled = |enabled_app: &App| active_files(enabled_app).is_some_and(|files| files.read(enabled_app).problem.is_none());
    CommandDispatcher::set_enablement(app, id, Rc::new(is_enabled));
    Ok(())
}

/// Runs `command` with `arguments` once the event at hand is over.
fn run_later(command: CommandId, arguments: CommandArguments, context: &mut Context<'_, CommitDetailsFiles>) {
    context.defer(move |app| {
        let outcome = CommandDispatcher::run(command, &arguments, app);
        tracing::debug!(%command, ?outcome, "a command of the files of a commit");
    });
}
