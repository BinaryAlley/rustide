//! The [`CommitDetailsFiles`] type: the files of a commit with the comparison of the chosen one (GITHISTORY-050, COMPARE-072).

use std::{
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _, IntoElement as _, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Styled as _, Subscription, Task, WeakEntity, Window, div,
};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, MenuItem, ParameterKind};
use rustide_editor_view::AGENT_OPERATION_NOTE;
use rustide_platform::is_same_path;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, AgentConnections, CommandDispatcher, FileAccess, SettingsRegistry, TreeView, TreeViewEvent, active_document, drop_in_background, to_color,
    to_pixels,
};

use crate::{
    ChangeKind, CommitFile, GitMessage, GitRepositoryWindow, GitService, RepositoryPath,
    agent_paths::{CHOSEN_OTHERWISE, check_named, follow_after_answer, follow_as_operation, path_argument, reason_naming_file},
    changes_commands::COMPARE_WITH_PREVIOUS,
    changes_rows::absolute_os_path,
    commit_file_tree::CommitFileTree,
    commit_files_state::{sorted_by_path, unreadable_files},
    compared_commits_commands::{FOLDER, SORT_COMPARED_FILES, ended},
    compared_files_layout::{ArrangedFiles, ComparedFilesLayout},
    files_section::list_columns,
    git_settings::CHANGES_LIST_VIEW,
    history_commands::{FileOfDetails, commit_file_context_menu},
    history_comparison::DetailsComparison,
    history_details_tab::CommitDetailsTab,
    repository_snapshot::named_place_in,
    tab_repository::TabRepository,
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
    repository: Option<TabRepository>,
    /// The files that it changes, sorted by path, once they were read.
    files: Arc<[CommitFile]>,
    /// Why the files could not be read, if so.
    problem: Option<String>,
    /// The read of the files that is under way, which ends when it is dropped.
    reading: Option<Task<()>>,
    /// How the files are wanted to be shown.
    layout: ComparedFilesLayout,
    /// The files as they are shown, which follow the layout once they were arranged in the background.
    arranged: Arc<ArrangedFiles>,
    /// The files as the tree draws them, which are those of the commit before while the files of another one are read.
    drawn: Arc<ArrangedFiles>,
    /// What arranges the files anew after the layout has changed.
    arranging: Option<Task<()>>,
    /// The tree.
    tree: Entity<TreeView>,
    /// The focus of the tree, with which it takes the keys.
    tree_focus: FocusHandle,
    /// The chosen file.
    chosen: Option<RepositoryPath>,
    /// The file that is to be chosen instead of the topmost once the files are there, and who wants that.
    wanted: Option<(RepositoryPath, CommandOrigin)>,
    /// The number of the choice of an agent, while it is looked up whether it may use the file. Until that is known, the one before stays chosen.
    choosing: Option<u64>,
    /// How many files agents have chosen so far.
    choice_count: u64,
    /// Why the file with which the details were opened is not chosen, when that turned out only after the command had answered, and who wanted it.
    not_chosen: Option<(CommandOrigin, String)>,
    /// The comparison of the chosen file.
    pub(crate) comparison: DetailsComparison,
    /// Follow the tree and the settings.
    _subscriptions: [Subscription; 2],
}

/// The files of a commit that were read, and as they are shown.
type ReadFiles = (Arc<[CommitFile]>, ArrangedFiles);

/// Where an agent reads how its choice of a file ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChoiceEnd {
    /// Under the number of an operation, with which the command answers.
    Operation,
    /// In the state of the details, because the command that opened them has answered "completed".
    State,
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
                .with_columns(list_columns(metrics))
        });
        let subscriptions = [
            context.subscribe(&tree, |this, _, event, event_context| this.follow_tree(event, event_context)),
            context.observe_global::<SettingsRegistry>(Self::follow_settings),
        ];
        Self {
            service: service.downgrade(),
            commit: None,
            repository: None,
            files: Arc::default(),
            problem: None,
            reading: None,
            layout: ComparedFilesLayout { is_list: SettingsRegistry::get(context, &CHANGES_LIST_VIEW), ..ComparedFilesLayout::default() },
            arranged: Arc::default(),
            drawn: Arc::default(),
            arranging: None,
            tree,
            tree_focus,
            chosen: None,
            wanted: None,
            choosing: None,
            choice_count: 0,
            not_chosen: None,
            comparison: DetailsComparison::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns the commit.
    pub(crate) fn commit(&self) -> Option<&str> {
        self.commit.as_deref()
    }

    /// Returns the files of the commit, sorted by path, as far as they were read.
    pub(crate) const fn files(&self) -> &Arc<[CommitFile]> {
        &self.files
    }

    /// Returns whether files are shown as a list with columns, which can be sorted.
    pub(crate) fn is_list(&self) -> bool {
        self.layout.is_list && !self.files.is_empty()
    }

    /// Returns the repository of the commit.
    ///
    /// # Errors
    ///
    /// Returns that there was none that could be used, in a sentence.
    pub(crate) fn repository(&self) -> Result<&TabRepository, String> {
        self.repository.as_ref().ok_or_else(|| "The repository of this commit is not known.".to_owned())
    }

    /// Returns the context menu of the file at `path` on this computer, or no rows without a commit (GITHISTORY-050).
    pub(crate) fn context_menu(&self, path: &Path, app: &App) -> Vec<MenuItem> {
        let (Some(commit), Ok(TabRepository { top_folder, .. })) = (&self.commit, self.repository()) else { return Vec::new() };
        let place = path.to_str().and_then(|text| named_place_in(top_folder, text).ok().flatten());
        let begins = place.and_then(|known| self.file(&known)).is_some_and(|file| file.kind == ChangeKind::Added);
        let is_shown_here = self.service.upgrade().is_some_and(|service| service.read(app).shows_repository(top_folder));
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

    /// Returns why the file with which the details were opened is not chosen, for whoever reads the state now. The sentence can name the file, so an agent
    /// reads only what became of its own command (COMPARE-105).
    pub(crate) fn told_not_chosen(&self, app: &App) -> Option<&str> {
        let reader = CommandDispatcher::origin(app);
        let (_, reason) = self.not_chosen.as_ref().filter(|(origin, _)| !matches!(reader, CommandOrigin::Agent(_)) || *origin == reader)?;
        Some(reason)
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

    /// Shows the files of `commit` as [`Self::show_in`] does, in the repository that is shown now.
    pub(crate) fn show(&mut self, commit: Option<&str>, context: &mut Context<'_, Self>) {
        let service = self.service.upgrade().ok_or_else(ended);
        let repository = service.and_then(|git| Ok(TabRepository::shown(git.read(context).state().usable_snapshot()?)));
        self.show_in(repository, commit, context);
    }

    /// Reads the files of `commit` in the repository `wanted`, or says why there is none, unless that commit of it is shown already, and chooses the topmost.
    /// Until then the comparison before stays. Without a commit nothing is shown.
    pub(crate) fn show_in(&mut self, wanted: Result<TabRepository, String>, commit: Option<&str>, context: &mut Context<'_, Self>) {
        // A copy of a repository has the same commits.
        let is_elsewhere = matches!((&self.repository, &wanted), (Some(shown), Ok(other)) if !is_same_path(&shown.top_folder, &other.top_folder));
        if self.commit.as_deref() == commit && (commit.is_none() || !is_elsewhere) {
            return;
        }
        self.commit = commit.map(str::to_owned);
        self.repository = None;
        drop_in_background(mem::take(&mut self.files), context);
        self.problem = None;
        self.layout.collapsed.clear();
        self.arranging = None;
        self.chosen = None;
        self.reading = None;
        self.wanted = None;
        self.choosing = None;
        self.not_chosen = None;
        // The tree goes on drawing the rows before until the new ones are there. Nothing can be done with them.
        self.arranged = Arc::default();
        context.notify();
        let Some(id) = self.commit.clone() else {
            self.show_files(ArrangedFiles::default(), context);
            self.compare_chosen(context);
            return;
        };
        let service = self.service.upgrade().ok_or_else(ended);
        let known = wanted.and_then(|of_commit| Ok((of_commit, service?.read(context).repository_reader())));
        let (repository, reader) = match known {
            Ok(both) => both,
            Err(reason) => return self.take(Err(unreadable_files(&reason)), context),
        };
        let top_folder = repository.top_folder.clone();
        self.repository = Some(repository);
        let layout = self.layout.clone();
        let reading = context.background_spawn(async move {
            let files = sorted_by_path(reader.read_commit_files(&top_folder, &id)?);
            let arranged = ArrangedFiles::new(&files, layout);
            Ok::<_, GitMessage>((files, arranged))
        });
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
    fn take(&mut self, files: Result<ReadFiles, String>, context: &mut Context<'_, Self>) {
        self.reading = None;
        let arranged = match files {
            Ok((read, arranged)) => {
                self.files = read;
                arranged
            }
            Err(problem) => {
                tracing::warn!(problem, "the files of a commit could not be read");
                self.problem = Some(problem);
                self.wanted = None;
                ArrangedFiles::default()
            }
        };
        context.emit(CommitDetailsFilesEvent::Arrived);
        let is_as_wanted = arranged.layout == self.layout;
        self.show_files(arranged, context);
        if !is_as_wanted {
            // It has changed while the files were read.
            self.arrange(context);
        }
        // Git names the files in another order than the tree has them.
        let topmost = self.arranged.rows.iter().find_map(|row| row.path.clone());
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
    /// Returns why not, when that is known now. Otherwise the status bar says it later, and [`Self::told_not_chosen`].
    pub(crate) fn choose_when_read(&mut self, path: RepositoryPath, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.not_chosen = None;
        if self.reading.is_some() {
            self.wanted = Some((path, CommandDispatcher::origin(context)));
            return Ok(());
        }
        if self.problem.is_some() { Ok(()) } else { self.choose_ending_in(ChoiceEnd::State, &path, context).map(drop) }
    }

    /// Chooses the file that was wanted before the files of `details` were there, on behalf of the one who wants it.
    fn choose_wanted(details: &WeakEntity<Self>, app: &mut App) {
        let Ok(Some((path, origin))) = details.update(app, |this, _| this.wanted.take()) else { return };
        if AgentConnections::has_ended(app, origin) {
            return;
        }
        CommandDispatcher::run_for(app, origin, |origin_app| {
            let chosen = details.update(origin_app, |this, context| {
                let begun = this.choose_ending_in(ChoiceEnd::State, &path, context);
                begun.inspect_err(|problem| this.keep_not_chosen(origin, problem.clone(), context))
            });
            if let Ok(Err(problem)) = chosen {
                CommandDispatcher::tell_reason(origin_app, problem);
            }
        });
    }

    /// Shows the comparison of the file at `path`, once it is read, on behalf of whoever runs the command (COMPARE-072). An agent is told whether the commit
    /// changes the file only once it is known that the path leads where it may use files, so the number of an operation is returned (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why not: an agent may not use the file by its name, or the commit does not change it.
    pub(crate) fn choose(&mut self, path: &RepositoryPath, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.choose_ending_in(ChoiceEnd::Operation, path, context)
    }

    /// Keeps for the state why the file with which `origin` has opened the details is not chosen.
    fn keep_not_chosen(&mut self, origin: CommandOrigin, reason: String, context: &mut Context<'_, Self>) {
        self.not_chosen = Some((origin, reason));
        context.notify();
    }

    /// Does what [`Self::choose`] does. An agent reads at `end` what comes of it, and a number is returned only for an operation.
    ///
    /// # Errors
    ///
    /// Returns why not, as [`Self::choose`] does.
    fn choose_ending_in(&mut self, end: ChoiceEnd, path: &RepositoryPath, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let (access, top_folder) = (FileAccess::now(context), self.repository()?.top_folder.clone());
        let named = |place: &RepositoryPath| check_named(&top_folder, place, &access);
        // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
        named(path)?;
        let known = self.file(path);
        // The path that a file had before is told as one by the state with the files, so nothing has to be looked up to say that it is not chosen by it.
        let is_former_path = || self.files.iter().any(|file| file.old_path.as_ref() == Some(path));
        if known.is_none() && (access.is_unrestricted() || is_former_path()) {
            return Err(reason_naming_file(not_in_commit(path), context));
        }
        let before = known.and_then(|file| file.old_path.as_ref());
        let paths: Vec<PathBuf> = [before, Some(path)].into_iter().flatten().map(named).collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect();
        self.choosing = None;
        if access.is_unrestricted() {
            self.select(path, context);
            return Ok(None);
        }
        // Only the disk knows where the paths lead. What is shown stays until then.
        self.choice_count = self.choice_count.saturating_add(1);
        let (wanted, choice) = (path.clone(), self.choice_count);
        self.choosing = Some(choice);
        let finish = move |this: &mut Self, checked: Result<(), String>, update_context: &mut Context<'_, Self>| {
            let is_wanted = this.choosing.take_if(|latest| *latest == choice).is_some();
            checked?;
            if !is_wanted {
                return Err(CHOSEN_OTHERWISE.to_owned());
            }
            if this.file(&wanted).is_none() {
                return Err(not_in_commit(&wanted));
            }
            this.select(&wanted, update_context);
            Ok(())
        };
        match end {
            ChoiceEnd::Operation => {
                Ok(Some(follow_as_operation(paths, access, context, move |this, _, checked, update_context| finish(this, checked, update_context))))
            }
            ChoiceEnd::State => {
                let origin = CommandDispatcher::origin(context);
                follow_after_answer(paths, access, context, move |this, checked, update_context| {
                    let chosen = finish(this, checked, update_context);
                    // What a later choice of an agent came to counts instead.
                    if this.choice_count == choice
                        && let Err(problem) = &chosen
                    {
                        this.keep_not_chosen(origin, problem.clone(), update_context);
                    }
                    chosen
                });
                Ok(None)
            }
        }
    }

    /// Collapses or expands the folder at `path`, on behalf of whoever runs the command (GITHISTORY-050). An agent is told whether the commit changes something
    /// in it only once it is known that the path leads where it may use files, so the number of an operation is returned (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why not: an agent may not use the folder by its name, or the commit changes nothing in it.
    pub(crate) fn toggle_folder(&mut self, path: &str, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let access = FileAccess::now(context);
        // First, so that nothing else is said about a folder outside (MCPOPTIONS-062).
        let named = check_named(&self.repository()?.top_folder, &RepositoryPath::from_bytes(path.as_bytes().to_vec()), &access)?;
        if access.is_unrestricted() {
            return self.toggle_shown_folder(path, context).map(|()| None);
        }
        let (folder, commit) = (path.to_owned(), self.commit.clone());
        Ok(Some(follow_as_operation(named.into_iter().collect(), access, context, move |this, _, checked, update_context| {
            checked?;
            if this.commit != commit {
                return Err("Another commit is shown now. Nothing was changed.".to_owned());
            }
            this.toggle_shown_folder(&folder, update_context)
        })))
    }

    /// Collapses or expands the folder at `path`, which may be used.
    ///
    /// # Errors
    ///
    /// Returns that the commit changes nothing in it.
    fn toggle_shown_folder(&mut self, path: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.layout.is_list {
            return Err("The files are shown as a list, which has no folders.".to_owned());
        }
        let folder = CommitFileTree::key_of_folder(&self.files, path);
        self.layout.toggle_folder(folder.ok_or_else(|| "There is no such folder among the files of this commit.".to_owned())?);
        self.arrange(context);
        Ok(())
    }

    /// Sorts the list by the column that `name` names, or turns its order around when it is sorted by that already (GITCHANGES-081).
    ///
    /// # Errors
    ///
    /// Returns that there is no such column.
    pub(crate) fn sort_by(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.layout.sort_by(name)?;
        self.arrange(context);
        Ok(())
    }

    /// Follows the setting for a tree or a list, which is that of the Git Changes window (GITCHANGES-080).
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let is_list = SettingsRegistry::get(context, &CHANGES_LIST_VIEW);
        if self.layout.is_list != is_list {
            self.layout.is_list = is_list;
            self.arrange(context);
        }
    }

    /// Returns the file at `path` among those of the commit.
    fn file(&self, path: &RepositoryPath) -> Option<&CommitFile> {
        self.files.binary_search_by(|file| file.path.cmp(path)).ok().and_then(|index| self.files.get(index))
    }

    /// Chooses the file at `path` and shows its comparison.
    fn select(&mut self, path: &RepositoryPath, context: &mut Context<'_, Self>) {
        self.chosen = Some(path.clone());
        self.not_chosen = None;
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
        self.arranged.row_of(self.chosen.as_ref()?)
    }

    /// Arranges the files in the background as the layout says now. What is shown stays until then. While the files are read, they are arranged afterwards.
    fn arrange(&mut self, context: &mut Context<'_, Self>) {
        if self.reading.is_some() {
            return;
        }
        let (files, layout) = (Arc::clone(&self.files), self.layout.clone());
        let building = context.background_spawn(async move { ArrangedFiles::new(&files, layout) });
        self.arranging = Some(context.spawn(async move |details: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let arranged = building.await;
            let taken = details.update(task_context, |this, update_context| {
                this.arranging = None;
                this.show_files(arranged, update_context);
            });
            tracing::trace!(is_there = taken.is_ok(), "the files of a commit were arranged");
        }));
    }

    /// Gives the tree the rows of `arranged`. A folder that was selected stays so, for the next key, and otherwise it is the chosen file.
    fn show_files(&mut self, arranged: ArrangedFiles, context: &mut Context<'_, Self>) {
        let selected = self.tree.read(context).selected_index().and_then(|index| self.arranged.rows.get(index));
        let folder = selected.filter(|row| row.is_folder).map(|row| row.tooltip.clone());
        self.arranged = Arc::new(arranged);
        let before = mem::replace(&mut self.drawn, Arc::clone(&self.arranged));
        let folder_row = folder.and_then(|path| self.arranged.rows.iter().position(|row| row.is_folder && row.tooltip == path));
        let top_folder = self.repository.as_ref().map_or_else(PathBuf::new, |repository| repository.top_folder.clone());
        self.arranged.show_in(&self.tree, top_folder, folder_row.or_else(|| self.chosen_row()), |_| false, context);
        // The tree has let go of the rows of before, and thousands of them take a while to free.
        drop_in_background(before, context);
        context.notify();
    }

    /// Handles what the pointer and the keys do in the tree.
    fn follow_tree(&mut self, event: &TreeViewEvent, context: &mut Context<'_, Self>) {
        match event {
            TreeViewEvent::Selected(index) => {
                let Some(row) = self.arranged.rows.get(*index) else { return };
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
            TreeViewEvent::HeadingClicked(column) => run_later(SORT_COMPARED_FILES, CommandArguments::default().with("column", *column), context),
            TreeViewEvent::ButtonPressed { .. } | TreeViewEvent::CheckClicked(_) | TreeViewEvent::SelectionChanged { .. } => {}
        }
    }

    /// Collapses or expands the folder in the row at `index`, if it is one, with the command.
    fn toggle_row(&self, index: usize, context: &mut Context<'_, Self>) {
        if let Some(folder) = self.arranged.rows.get(index).filter(|row| row.is_folder) {
            run_later(TOGGLE_COMMIT_FOLDER, CommandArguments::default().with("path", folder.tooltip.clone()), context);
        }
    }

    /// Returns the path on this computer of the file in the row at `index`, if it is one.
    fn path_of_row(&self, index: usize) -> Option<PathBuf> {
        absolute_os_path(&self.repository.as_ref()?.top_folder, self.arranged.rows.get(index)?.path.as_ref()?)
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
pub(crate) fn active_files(app: &App) -> Option<Entity<CommitDetailsFiles>> {
    let view = active_document(app)?.view().clone();
    let files = match view.downcast::<CommitDetailsTab>() {
        Ok(tab) => tab.read(app).files().clone(),
        Err(other) => other.downcast::<GitRepositoryWindow>().ok()?.read(app).details_files().clone(),
    };
    files.read(app).commit.is_some().then_some(files)
}

impl GitService {
    /// Returns the commit that a command for the file at `path` is about, with its repository, by what the active tab shows: `commit`, or without one the
    /// commit whose details it shows. It is `None` when the tab shows no such commit, or the file is not in its repository (COMPARE-072, GITBASE-104).
    pub(crate) fn commit_in_active_tab(&self, path: &str, commit: Option<&str>, app: &App) -> Option<(String, TabRepository)> {
        let is_there = |repository: &TabRepository| named_place_in(&repository.top_folder, path).is_ok();
        if let Some(files) = active_files(app) {
            let shown = files.read(app);
            let known = shown.commit().filter(|known| commit.is_none_or(|named| named == *known))?;
            return shown.repository.clone().filter(is_there).map(|repository| (known.to_owned(), repository));
        }
        let named = commit?;
        self.repository_of_noted_commit(named, app).filter(is_there).map(|repository| (named.to_owned(), repository))
    }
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
/// shows some whose files are not unreadable. For an agent it first looks where the path leads that it names, and answers with the operation that `run` returns
/// then (COMPARE-105).
fn register_in_details(
    app: &mut App,
    (id, label): (CommandId, &'static str),
    parameters: &'static [CommandParameter],
    run: impl Fn(&mut CommitDetailsFiles, &CommandArguments, &mut Context<'_, CommitDetailsFiles>) -> Result<Option<u64>, String> + 'static,
) -> Result<(), CommandError> {
    let command = Command::new(id, label).with_parameters(parameters).with_agent_access(AgentAccess::Harmless).with_result_note(AGENT_OPERATION_NOTE);
    let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let files = active_files(run_app).ok_or_else(|| "The active tab shows no details of a commit.".to_owned())?;
        files.update(run_app, |shown, context| run(shown, arguments, context))
    });
    CommandDispatcher::register_maybe_starting(app, command, handler)?;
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
