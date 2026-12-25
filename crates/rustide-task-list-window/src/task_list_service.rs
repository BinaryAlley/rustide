//! The [`TaskListService`] type: the tasks of the session, kept up to date in the background, and what the window shows of them (TASKLIST-020 to
//! TASKLIST-024, TASKLIST-060, TASKLIST-064).

use std::{
    collections::HashSet,
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    slice,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{App, AppContext as _, ClipboardItem, Context, Entity, Subscription, Task as BackgroundTask};
use rustide_commands::CommandOrigin;
use rustide_editor_view::StructureProviders;
use rustide_text::{EncodingDetection, TextVersion};
use rustide_user_interface::{
    AgentFolders, ClosedFolders, ColumnSorting, DocumentEdits, DocumentEditsEvent, DocumentEntry, DocumentWell, FileAccess, ListRows as _, ListSelection,
    SelectionChange, SettingsRegistry, SolutionService, StatePart, SystemEncoding, drop_in_background,
};
use rustide_workspace::{EditLog, SolutionTree};
use serde_json::{Value, json};

use crate::{
    task_column::{COLUMNS_SETTING, TaskColumn},
    task_file::FileKey,
    task_grouping::{GROUPING_SETTING, TaskGrouping},
    task_list::{Task, TaskList, TaskLists, TaskPlace},
    task_rows::{Arrangement, TaskRow, TaskRowKey, TaskRows},
    task_scan::{FileRecords, FinishedFiles, OpenDocument, ScannedFiles, TaskIds, TaskScan},
    task_token::TOKENS_SETTING,
    task_view::{ChosenView, ScopeDocument, TaskScope, WINDOW_TITLE},
    token_finder::TokenFinder,
};

/// How long the list waits after an edit before it looks through the document again, so that it does so a short while after the last key (TASKLIST-021).
const PAUSE: Duration = Duration::from_millis(250);

/// How many edits of one document wait for the list at most before it looks through the document without waiting for the last key, so that somebody who
/// goes on typing does not make them ever more.
const MOST_WAITING_EDITS: usize = 256;

/// Who has asked for the list, which decides what is read (TASKLIST-064).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Readers {
    /// Nobody has, so nothing is read (TASKLIST-020).
    Nobody,
    /// Only agents have, and no window has shown the list: the files that are not open to agents are not read.
    Agents,
    /// A person has, by a command or by a window that shows the list: every file is read.
    Person,
}

/// What the list has to do next.
#[derive(Debug, Default)]
struct Wanted {
    /// Looking through every file.
    everything: bool,
    /// Looking through these files, which are documents that were opened, edited or closed.
    files: Vec<PathBuf>,
    /// Working out the rows of the window again.
    arrangement: bool,
}

/// What is known of an open document, to see what became of it since.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenState {
    /// The document, as far as a scope asks.
    document: ScopeDocument,
    /// The version of its text, or `None` while it has none.
    version: Option<TextVersion>,
}

/// A round of work in the background, which dropping this stops: nothing of what it finds is taken then (TASKLIST-025).
#[derive(Debug)]
struct RunningRound {
    /// Whether it looks through files.
    is_scanning: bool,
    /// Tells it to stop before the next file.
    is_stopped: Arc<AtomicBool>,
    /// Takes what it comes to.
    _task: BackgroundTask<()>,
}

/// What a round of work in the background came to.
#[derive(Debug)]
struct RoundResult {
    /// What is known of the files now, when files were looked through.
    records: Option<FileRecords>,
    /// The tasks.
    lists: TaskLists,
    /// The rows of a person's window.
    arrangement: Arc<Arrangement>,
    /// The rows that automation gives, when its tasks are not all those of the window (TASKLIST-064).
    given_arrangement: Option<Arc<Arrangement>>,
    /// The title of the window with these rows (TASKLIST-006).
    title: String,
    /// Whether every file was looked through.
    was_everything: bool,
    /// How often the folders of the agents had changed when the round began.
    folder_changes: u64,
}

/// The tasks of the session and what the window shows of them. It exists without a window, so the commands and the states work headless.
///
/// Reading files, finding comments and working out the rows happen in rounds on a background thread, one at a time (TASKLIST-020). What is wanted while a
/// round runs is done by the next one, which stops the one that runs when both look through files and it goes through all of them (TASKLIST-025).
#[derive(Debug)]
pub(crate) struct TaskListService {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// Who has asked for the list.
    readers: Readers,
    /// What is known of every file that was looked through.
    records: Arc<FileRecords>,
    /// The rows of a person's window, with every task.
    rows: TaskRows,
    /// The rows that automation gives, with the tasks of the files open to agents (TASKLIST-064). They are those of the window while every file is open
    /// to agents, and none while the folders of the agents have changed since every file was checked.
    given_rows: TaskRows,
    /// The folder of the open solution and where its name leads, as they were when the folders of the agents changed last.
    solution_folder: Option<(PathBuf, Option<PathBuf>)>,
    /// How often the folders of the agents have changed.
    folder_changes: u64,
    /// How often they had changed when the last round began that looked through every file and is done.
    folder_changes_checked: u64,
    /// The edits of documents, by the keys of their files, that are not in the texts in which their tasks were found, or will be by the round that runs.
    edits: Arc<EditLog>,
    /// The rows that are selected (TASKLIST-040).
    selection: ListSelection<TaskRows>,
    /// The row among those that automation gives which was selected or turned around last (TASKLIST-065). A row that is not given leaves it as it
    /// is, so that what automation reads does not tell what a person does with those rows.
    given_current: Option<TaskRowKey>,
    /// What finds the tasks in a text, with the tokens of now.
    finder: Arc<TokenFinder>,
    /// How the encodings of the files on the disk are found, as `finder` goes with.
    detection: EncodingDetection,
    /// What gives the new tasks their ids.
    ids: Arc<TaskIds>,
    /// The files that looks have finished since the last one that came to its end (TASKLIST-025).
    finished: Arc<FinishedFiles>,
    /// The scope (TASKLIST-035). It is the entire solution each time Rustide starts.
    scope: TaskScope,
    /// The text of the search box (TASKLIST-036).
    search: String,
    /// The column that the tasks are sorted by, kept while Rustide runs (TASKLIST-031).
    sorting: Option<ColumnSorting>,
    /// The groups that are collapsed, by their keys, kept while Rustide runs.
    collapsed: Arc<HashSet<u64>>,
    /// The columns shown and those of the groups when the rows were worked out last.
    arranged_for: (Vec<TaskColumn>, TaskGrouping),
    /// The title of the window with the rows that there are (TASKLIST-006).
    title: String,
    /// The open documents when they were looked at last.
    open: Vec<OpenState>,
    /// The tree of the solution when it was looked at last, to see whether it is another one now.
    tree_seen: Option<Weak<SolutionTree>>,
    /// What the next round does.
    wanted: Wanted,
    /// What a round does once the pause is over.
    wanted_later: Wanted,
    /// The round that runs.
    round: Option<RunningRound>,
    /// The pause after an edit.
    pause: Option<BackgroundTask<()>>,
    /// What the last command of an agent that goes to a task still does, after those before it (TASKLIST-076).
    agent_step: Option<BackgroundTask<()>>,
    /// Whether every file was looked through once.
    has_looked: bool,
    /// The subscriptions to the solution, the documents, the settings and the folders of the agents.
    _subscriptions: [Subscription; 5],
}

impl Wanted {
    /// Returns whether files are to be looked through.
    fn has_scan(&self) -> bool {
        self.everything || !self.files.is_empty()
    }

    /// Returns whether there is nothing to do.
    fn is_nothing(&self) -> bool {
        !self.has_scan() && !self.arrangement
    }

    /// Adds what `other` wants.
    fn add(&mut self, other: Self) {
        self.everything |= other.everything;
        self.files.extend(other.files);
        self.arrangement |= other.arrangement;
    }
}

impl Drop for RunningRound {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

impl RoundResult {
    /// Does the work of a round: looks through the files of `scan`, if there is one, and works out the rows for `view` of the tasks then. `shown` are the
    /// rows of a person's window until now and those that automation gives. Their tasks stay when no file was looked through or when those of the files that
    /// were are the same, and the rows stay with them if `is_view_same` says that `view` is the one they were worked out for (TASKLIST-024).
    /// `folder_changes` says how often the folders of the agents had changed when the round began. Returns `None` when the look was stopped.
    fn of(scan: Option<TaskScan>, view: ChosenView, shown: (TaskRows, TaskRows), (is_view_same, folder_changes): (bool, u64)) -> Option<Self> {
        let was_everything = scan.as_ref().is_some_and(|looked| matches!(looked.files, ScannedFiles::Everything(_)));
        let (rows, given_rows) = shown;
        let (records, new_lists) = match scan {
            Some(look) => {
                let before = Arc::clone(&look.known);
                let paths = if let ScannedFiles::Files(paths) = &look.files { Some(paths.clone()) } else { None };
                let records = look.run()?;
                let is_same = paths.is_some_and(|looked| records.lists_as(&before, &looked));
                let lists = (!is_same).then(|| records.lists());
                (Some(records), lists)
            }
            None => (None, None),
        };
        let title = view.title();
        let are_rows_same = is_view_same && new_lists.is_none();
        let tasks = new_lists.unwrap_or_else(|| TaskLists { everything: Arc::clone(rows.list()), given: Arc::clone(given_rows.list()) });
        let has_other_given = !Arc::ptr_eq(&tasks.everything, &tasks.given);
        let (arrangement, given_arrangement) = if are_rows_same {
            (Arc::clone(rows.arrangement()), has_other_given.then(|| Arc::clone(given_rows.arrangement())))
        } else {
            let resolved = view.resolve();
            let arranged = |list: &TaskList| Arc::new(Arrangement::new(list, &resolved));
            (arranged(&tasks.everything), has_other_given.then(|| arranged(&tasks.given)))
        };
        Some(Self { records, lists: tasks, arrangement, given_arrangement, title, was_everything, folder_changes })
    }
}

impl TaskListService {
    /// Creates the service for the files of `solution` and the documents of `documents`. It reads nothing until somebody asks for the list
    /// ([`Self::ask`]).
    pub(crate) fn new(solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.observe(solution, |this, _, observer_context| this.follow_solution(observer_context)),
            context.observe(documents, |this, _, observer_context| this.follow_documents(observer_context)),
            context.observe_global::<SettingsRegistry>(Self::follow_settings),
            context.observe_global::<AgentFolders>(Self::follow_usable_folders),
            context.observe_global::<ClosedFolders>(Self::follow_folders),
        ];
        let solution_folder = solution_folder(solution, context);
        Self {
            solution: solution.clone(),
            documents: documents.clone(),
            readers: Readers::Nobody,
            records: Arc::default(),
            rows: TaskRows::default(),
            given_rows: TaskRows::default(),
            solution_folder,
            folder_changes: 0,
            folder_changes_checked: 0,
            edits: Arc::default(),
            selection: ListSelection::default(),
            given_current: None,
            finder: Arc::new(TokenFinder::new(&SettingsRegistry::get(context, &TOKENS_SETTING), 0)),
            detection: SystemEncoding::detection(context),
            ids: Arc::default(),
            finished: Arc::default(),
            scope: TaskScope::default(),
            search: String::new(),
            sorting: None,
            collapsed: Arc::default(),
            arranged_for: (Vec::new(), TaskGrouping::NONE),
            title: WINDOW_TITLE.to_owned(),
            open: Vec::new(),
            tree_seen: None,
            wanted: Wanted::default(),
            wanted_later: Wanted::default(),
            round: None,
            pause: None,
            agent_step: None,
            has_looked: false,
            _subscriptions: subscriptions,
        }
    }

    /// Makes `service` take note of the edits of documents, so that its tasks stay on their lines until the document is looked through again
    /// (TASKLIST-021).
    pub(crate) fn follow_edits(service: &Entity<Self>, app: &mut App) {
        let following = service.downgrade();
        DocumentEdits::follow(
            app,
            Rc::new(move |event, follower_app| {
                if let Some(followed) = following.upgrade() {
                    followed.update(follower_app, |this, context| this.follow_edit(event, context));
                }
            }),
        );
    }

    /// Returns the rows of a person's window, with every task.
    pub(crate) const fn rows(&self) -> &TaskRows {
        &self.rows
    }

    /// Returns the rows that automation gives, which have no task of a file that is not open to agents (TASKLIST-064). The states are made of these,
    /// because a state does not know who reads it.
    pub(crate) const fn given_rows(&self) -> &TaskRows {
        &self.given_rows
    }

    /// Returns the rows that a command acts on which runs on behalf of `origin`: those that automation gives for an agent, and those of the window for a
    /// person and for Rustide itself (TASKLIST-065).
    pub(crate) const fn rows_of(&self, origin: CommandOrigin) -> &TaskRows {
        match origin {
            CommandOrigin::Agent(_) => &self.given_rows,
            CommandOrigin::User | CommandOrigin::Rustide => &self.rows,
        }
    }

    /// Returns which rows are selected.
    pub(crate) const fn selection(&self) -> &ListSelection<TaskRows> {
        &self.selection
    }

    /// Returns the scope.
    pub(crate) const fn scope(&self) -> TaskScope {
        self.scope
    }

    /// Returns the title of the window, which names the scope of the rows that there are now (TASKLIST-006).
    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    /// Returns the text of the search box.
    pub(crate) fn search(&self) -> &str {
        &self.search
    }

    /// Returns the column that the tasks are sorted by.
    pub(crate) const fn sorting(&self) -> Option<ColumnSorting> {
        self.sorting
    }

    /// Returns whether every file is read, because a person has asked for the list.
    pub(crate) fn reads_everything(&self) -> bool {
        self.readers == Readers::Person
    }

    /// Returns whether Clear All Filters has something to clear, which is a scope that is not the entire solution (TASKLIST-037).
    pub(crate) fn has_filters_to_clear(&self) -> bool {
        self.scope != TaskScope::EntireSolution
    }

    /// Returns whether files are looked through now, or will be in a moment.
    pub(crate) fn is_looking(&self) -> bool {
        self.is_scanning() || self.wanted.has_scan() || self.wanted_later.has_scan()
    }

    /// Returns the text that stands in a person's window in place of the tasks while none is shown (TASKLIST-005), or `None` for a list that is blank.
    pub(crate) fn message(&self, app: &App) -> Option<&'static str> {
        self.message_of(&self.rows, self.has_looked, app)
    }

    /// Returns the text in place of the tasks as automation gives it, which goes by the tasks that it gives (TASKLIST-064).
    pub(crate) fn given_message(&self, app: &App) -> Option<&'static str> {
        self.message_of(&self.given_rows, self.has_looked && self.are_folders_checked(), app)
    }

    /// Returns the text that stands in place of `rows` while they are none. `has_looked` says whether every file was looked through for them.
    fn message_of(&self, rows: &TaskRows, has_looked: bool, app: &App) -> Option<&'static str> {
        let has_something_open = self.solution.read(app).session().is_some() || !self.open.is_empty();
        if rows.row_count() > 0 || self.readers == Readers::Nobody || !has_something_open {
            return None;
        }
        Some(match (rows.list().tasks().is_empty(), has_looked) {
            (false, _) => "No task matches the filters.",
            (true, false) => "Looking for task comments...",
            (true, true) => "No task comments.",
        })
    }

    /// Returns whether a round runs that looks through files.
    fn is_scanning(&self) -> bool {
        self.round.as_ref().is_some_and(|round| round.is_scanning)
    }

    /// Returns whether every file was checked since the folders of the agents changed last, so that it is known which files are open to agents.
    const fn are_folders_checked(&self) -> bool {
        self.folder_changes_checked == self.folder_changes
    }

    /// Takes note that the list is asked for on behalf of `origin`, and looks for tasks when more is to be read than before, so also when it is the
    /// first to ask (TASKLIST-020). Once a person has asked, every file is read from then on (TASKLIST-064).
    pub(crate) fn ask(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        if self.add_reader(origin, context) {
            self.look_again(context);
        }
    }

    /// Takes note that the list is asked for on behalf of `origin`, as [`Self::ask`] does, and looks through every file again in any case, as showing
    /// the window does (TASKLIST-022).
    pub(crate) fn ask_afresh(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        self.add_reader(origin, context);
        self.look_again(context);
    }

    /// Takes note that `origin` asks for the list too, and returns whether more is to be read than before.
    fn add_reader(&mut self, origin: CommandOrigin, context: &Context<'_, Self>) -> bool {
        if self.readers == Readers::Nobody {
            // What happened while nobody had asked was not followed.
            self.open = open_states(&self.documents, context);
            self.tree_seen = self.solution.read(context).tree().as_ref().map(Arc::downgrade);
            self.take_settings(context);
        }
        match origin {
            // Rustide itself may use every file, as a person may.
            CommandOrigin::User | CommandOrigin::Rustide => mem::replace(&mut self.readers, Readers::Person) != Readers::Person,
            CommandOrigin::Agent(_) => self.readers == Readers::Nobody && mem::replace(&mut self.readers, Readers::Agents) == Readers::Nobody,
        }
    }

    /// Looks through every file again, where only those are read that changed on the disk (TASKLIST-022).
    pub(crate) fn look_again(&mut self, context: &mut Context<'_, Self>) {
        self.wanted.everything = true;
        self.start_round(context);
    }

    /// Chooses `scope` (TASKLIST-035).
    pub(crate) fn set_scope(&mut self, scope: TaskScope, context: &mut Context<'_, Self>) {
        if self.scope != scope {
            self.scope = scope;
            self.arrange_again(context);
        }
    }

    /// Shows only the tasks with `text` in a column shown (TASKLIST-036).
    pub(crate) fn set_search(&mut self, text: &str, context: &mut Context<'_, Self>) {
        if self.search != text {
            text.clone_into(&mut self.search);
            self.arrange_again(context);
        }
    }

    /// Sets the scope back to the entire solution and empties the search box (TASKLIST-037).
    pub(crate) fn clear_filters(&mut self, context: &mut Context<'_, Self>) {
        self.set_scope(TaskScope::EntireSolution, context);
        self.set_search("", context);
    }

    /// Sorts the tasks by `sorting`, or puts the order of the list back with `None` (TASKLIST-031).
    pub(crate) fn sort(&mut self, sorting: Option<ColumnSorting>, context: &mut Context<'_, Self>) {
        if self.sorting != sorting {
            self.sorting = sorting;
            self.arrange_again(context);
        }
    }

    /// Collapses the group that commands call `identity` if it is expanded, and expands it if it is collapsed (TASKLIST-038), on behalf of `origin`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such group, which is so for an agent when automation gives no task of the group (TASKLIST-065).
    pub(crate) fn toggle_group(&mut self, identity: &str, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = self.rows_of(origin).group(identity).ok_or_else(|| no_group(identity))?.key;
        let collapsed = Arc::make_mut(&mut self.collapsed);
        if !collapsed.remove(&key) {
            collapsed.insert(key);
        }
        self.arrange_again(context);
        Ok(())
    }

    /// Selects the task `id` in the way `change` says (TASKLIST-040), on behalf of `origin`.
    ///
    /// # Errors
    ///
    /// Returns why nothing was selected: no task has that id, which is so for an agent when automation does not give the task (TASKLIST-065), or the
    /// window does not show the task.
    pub(crate) fn select_task(&mut self, id: u64, change: (SelectionChange, CommandOrigin), context: &mut Context<'_, Self>) -> Result<(), String> {
        let rows = self.rows_of(change.1);
        rows.list().task(id).ok_or_else(|| no_task(id))?;
        if rows.position(TaskRowKey::Task(id)).is_none() {
            return Err(format!("The Task List does not show the task {id}: the scope, the search or a collapsed group hides it."));
        }
        self.select(TaskRowKey::Task(id), change, context);
        Ok(())
    }

    /// Selects the row of the group that commands call `identity` in the way `change` says, on behalf of `origin`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such group, which is so for an agent when automation gives no task of the group (TASKLIST-065).
    pub(crate) fn select_group(&mut self, identity: &str, change: (SelectionChange, CommandOrigin), context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = self.rows_of(change.1).group(identity).ok_or_else(|| no_group(identity))?.key;
        self.select(TaskRowKey::Group(key), change, context);
        Ok(())
    }

    /// Selects the task `id` alone if the rows of `origin` show it, as going to a task does (TASKLIST-041).
    pub(crate) fn select_if_shown(&mut self, id: u64, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        if self.rows_of(origin).position(TaskRowKey::Task(id)).is_some() {
            self.select(TaskRowKey::Task(id), (SelectionChange::Only, origin), context);
        }
    }

    /// Returns the file of the task `id` and where its token stands now, for a command that runs on behalf of `origin`.
    ///
    /// # Errors
    ///
    /// Returns that no task has that id, which is so for an agent when automation does not give the task (TASKLIST-065).
    pub(crate) fn place_of(&self, id: u64, origin: CommandOrigin) -> Result<(PathBuf, TaskPlace), String> {
        let rows = self.rows_of(origin);
        let task = rows.list().task(id).ok_or_else(|| no_task(id))?;
        Ok((task.file.path.clone(), rows.place_of(task)))
    }

    /// Starts the next step of the commands of agents that go to a task. `start` is given the step before it, to wait for, and returns the new one, so
    /// that these commands take effect one after the other, in the order in which they ran (TASKLIST-076).
    pub(crate) fn chain_agent_step(&mut self, start: impl FnOnce(Option<BackgroundTask<()>>) -> BackgroundTask<()>) {
        self.agent_step = Some(start(self.agent_step.take()));
    }

    /// Returns the position, among the rows of `origin`, of the row that Next Task and Previous Task go on from: the one selected last, if it is shown
    /// there (TASKLIST-042). For an agent it is the row given that was selected last, whatever happened to the other rows since (TASKLIST-065).
    pub(crate) fn current_position(&self, origin: CommandOrigin) -> Option<usize> {
        match origin {
            CommandOrigin::Agent(_) => self.given_current().and_then(|key| self.given_rows.position(key)),
            CommandOrigin::User | CommandOrigin::Rustide => self.selection.current(&self.rows).and_then(|key| self.rows.position(key)),
        }
    }

    /// Returns whether a task that the rows of `origin` show is selected, so that Copy has something to write (TASKLIST-043).
    pub(crate) fn has_selected_task(&self, origin: CommandOrigin) -> bool {
        self.selected_positions(self.rows_of(origin)).next().is_some()
    }

    /// Returns the task that a place of the window in the navigation history is recorded with: the task given that was selected last, while it is
    /// selected (TASKLIST-074). Automation reads the history, so it holds no other task, and nothing of what happens to the other tasks.
    pub(crate) fn given_task_selected_last(&self) -> Option<u64> {
        match self.given_current().filter(|key| self.selection.contains(*key))? {
            TaskRowKey::Task(id) => Some(id),
            TaskRowKey::Group(_) => None,
        }
    }

    /// Returns whether automation gives every task that a person's window has: every file was checked since the folders of the agents changed last, and
    /// none is left out. Only then may the status bar, which automation reads, say what the person's window shows (TASKLIST-075).
    pub(crate) fn gives_every_task(&self) -> bool {
        self.are_folders_checked() && self.given_rows.list().files_left_out == 0
    }

    /// Puts a line for each selected task on the clipboard, in the order shown: the cells of the columns shown with tabs between them, the priority as its
    /// word (TASKLIST-043). On behalf of an agent these are the selected tasks that automation gives (TASKLIST-064).
    ///
    /// # Errors
    ///
    /// Returns that no task is selected.
    pub(crate) fn copy_selected(&self, origin: CommandOrigin, app: &App) -> Result<(), String> {
        let rows = self.rows_of(origin);
        let mut positions: Vec<usize> = self.selected_positions(rows).collect();
        positions.sort_unstable();
        let columns = TaskColumn::shown(&SettingsRegistry::get(app, &COLUMNS_SETTING));
        let line = |position: usize| match rows.row(position)? {
            TaskRow::Task { task, place } => Some(columns.iter().map(|column| task.text(*column, place)).collect::<Vec<_>>().join("\t")),
            TaskRow::Group(_) => None,
        };
        let lines: Vec<String> = positions.into_iter().filter_map(line).collect();
        if lines.is_empty() {
            return Err("No task is selected.".to_owned());
        }
        app.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
        Ok(())
    }

    /// Returns the tasks in `part` of all that automation gives, whatever the window shows of them, and how far looking is (TASKLIST-060,
    /// TASKLIST-064). The work for it depends on the number of those tasks only (LONGSTATE-030).
    pub(crate) fn entries_state(&self, part: StatePart) -> Value {
        let list = self.given_rows.list();
        let tasks = list.tasks().iter().skip(part.start()).take(part.count());
        let tokens = self.finder.tokens().tokens().iter().map(|token| json!({ "name": token.name, "priority": token.priority.name() }));
        json!({
            "entries": tasks.map(|task| self.entry_state(task)).collect::<Vec<Value>>(),
            "entryCount": list.tasks().len(),
            "firstEntry": part.start(),
            "hasBegun": self.readers != Readers::Nobody,
            "isLooking": self.is_looking(),
            "unreadFiles": list.unread_files,
            "filesLeftOut": list.files_left_out,
            "isCutOff": list.is_cut_off,
            "tokens": tokens.collect::<Vec<Value>>(),
        })
    }

    /// Returns what automation shows of `task`, which is one that it gives.
    fn entry_state(&self, task: &Task) -> Value {
        let place = self.given_rows.place_of(task);
        let key = TaskRowKey::Task(task.id);
        json!({
            "id": task.id,
            "priority": task.found.priority.name(),
            "token": &*task.found.token,
            "description": &*task.found.description,
            "project": task.file.project.as_ref().map(|project| &project.name),
            "file": task.file.path.display().to_string(),
            "line": place.line,
            "column": place.column,
            "isSelected": self.is_selected(key),
        })
    }

    /// Returns whether the row `key` is shown and selected.
    pub(crate) fn is_selected(&self, key: TaskRowKey) -> bool {
        self.selection.contains(key) && self.rows.position(key).is_some()
    }

    /// Returns the row that the commands of agents go on from: the row given that was selected or turned around last, while a row given is selected
    /// (TASKLIST-065). It goes by the rows given alone, as if the others were not there.
    fn given_current(&self) -> Option<TaskRowKey> {
        let key = self.given_current.filter(|key| self.given_rows.position(*key).is_some())?;
        // Most often the row itself is still selected, and then the others need not be gone through.
        let is_given_row_selected = self.selection.contains(key) || self.selection.keys().any(|selected| self.given_rows.position(selected).is_some());
        is_given_row_selected.then_some(key)
    }

    /// Returns the positions in `rows` of the selected tasks that these show, in no particular order.
    fn selected_positions(&self, rows: &TaskRows) -> impl Iterator<Item = usize> {
        let tasks = self.selection.keys().filter(|key| matches!(key, TaskRowKey::Task(_)));
        tasks.filter_map(|key| rows.position(key))
    }

    /// Selects the row `key` in the way `change` says, among the rows of the one on whose behalf this happens, which `change` names too. So a range that
    /// an agent selects holds only tasks that automation gives (TASKLIST-065).
    fn select(&mut self, key: TaskRowKey, (change, origin): (SelectionChange, CommandOrigin), context: &mut Context<'_, Self>) {
        let rows = self.rows_of(origin).clone();
        if self.given_rows.position(key).is_some() {
            self.given_current = Some(key);
        }
        let replaced = self.selection.select(&rows, key, change);
        drop_in_background(replaced, context);
        context.notify();
    }

    /// Works out the rows again, because what the user chose to see has changed.
    fn arrange_again(&mut self, context: &mut Context<'_, Self>) {
        self.wanted.arrangement = true;
        self.start_round(context);
        context.notify();
    }

    /// Looks through the files of the solution again a moment after its tree has changed (TASKLIST-022, TASKLIST-023).
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let seen = self.solution.read(context).tree().as_ref().map(Arc::downgrade);
        let is_same = match (&self.tree_seen, &seen) {
            (None, None) => true,
            (Some(before), Some(now)) => Weak::ptr_eq(before, now),
            (Some(_), None) | (None, Some(_)) => false,
        };
        self.tree_seen = seen;
        if !is_same && self.readers != Readers::Nobody {
            self.do_later(Wanted { everything: true, ..Wanted::default() }, true, context);
        }
    }

    /// Looks through the documents that were opened, changed or closed, and shows other tasks when the scope means other documents now (TASKLIST-021,
    /// TASKLIST-022, TASKLIST-035).
    fn follow_documents(&mut self, context: &mut Context<'_, Self>) {
        let open = open_states(&self.documents, context);
        if open == self.open {
            return;
        }
        let before = mem::replace(&mut self.open, open);
        if self.readers == Readers::Nobody {
            return;
        }
        let version_before = |path: &Path| before.iter().find(|known| known.document.path == path).map(|known| known.version);
        let mut now = Wanted { arrangement: self.scope != TaskScope::EntireSolution, ..Wanted::default() };
        let mut later = Wanted::default();
        for state in &self.open {
            let path = &state.document.path;
            match version_before(path) {
                Some(version) if version == state.version => {}
                // Its text was changed, by an edit or by its file on the disk.
                Some(Some(_)) => later.files.push(path.clone()),
                // It was opened, or the text of its file is there now.
                Some(None) | None => now.files.push(path.clone()),
            }
        }
        for closed in before.iter().filter(|known| !self.open.iter().any(|state| state.document.path == known.document.path)) {
            now.files.push(closed.document.path.clone());
        }
        if !later.is_nothing() {
            let edit_count = |path: &PathBuf| self.edits.steps(FileKey::of(path).as_path(), 0..self.edits.next_number()).count();
            let waiting = later.files.iter().map(edit_count).max().unwrap_or(0);
            self.do_later(later, waiting < MOST_WAITING_EDITS, context);
        }
        if !now.is_nothing() {
            self.wanted.add(now);
            self.start_round(context);
        }
        context.notify();
    }

    /// Takes note of an edit of a document, so that its tasks stay on their lines (TASKLIST-021), also when the document is being looked through for the
    /// first time. The document is not read here: it is being updated.
    fn follow_edit(&mut self, event: DocumentEditsEvent<'_>, context: &mut Context<'_, Self>) {
        if self.readers == Readers::Nobody {
            // Whoever asks first gets the texts as they are then.
            return;
        }
        let edits = Arc::make_mut(&mut self.edits);
        let file = match event {
            DocumentEditsEvent::Edited { path, edit, .. } => {
                let file = FileKey::of(path);
                edits.record(file.as_path(), slice::from_ref(edit));
                file
            }
            DocumentEditsEvent::Saved { path, unsaved_count } => {
                // No task moves: the document stays as it is.
                edits.mark_saved(FileKey::of(path).as_path(), unsaved_count);
                return;
            }
            DocumentEditsEvent::Discarded { path } => {
                let file = FileKey::of(path);
                edits.take_back_unsaved(file.as_path());
                file
            }
        };
        if self.records.files.contains_key(&file) {
            self.move_tasks(context);
        }
    }

    /// Shows the tasks where the edits have moved them to.
    fn move_tasks(&mut self, context: &mut Context<'_, Self>) {
        self.rows = self.rows.with_edits(Arc::clone(&self.edits));
        self.given_rows = self.given_rows.with_edits(Arc::clone(&self.edits));
        context.notify();
    }

    /// Takes the tokens and the way to find encodings as they are now, and returns whether that makes what was found so far count no more (TASKLIST-013,
    /// ENCODING-020).
    fn take_settings(&mut self, app: &App) -> bool {
        let tokens = SettingsRegistry::get(app, &TOKENS_SETTING);
        let detection = SystemEncoding::detection(app);
        let is_change = tokens != *self.finder.tokens() || detection != self.detection;
        if is_change {
            self.finder = Arc::new(TokenFinder::new(&tokens, self.finder.generation().saturating_add(1)));
            self.detection = detection;
        }
        is_change
    }

    /// Looks through every file again when the tokens or the way to find encodings have changed ([`Self::take_settings`]), and works out the rows again when
    /// the columns or the grouping have.
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        if self.readers == Readers::Nobody {
            return;
        }
        if self.take_settings(context) {
            self.look_again(context);
            context.notify();
        }
        if shown_now(context) != self.arranged_for {
            self.arrange_again(context);
        }
    }

    /// Checks every file again when the folder of the solution is another one, which is what every agent may use (TASKLIST-064). The folders that one
    /// agent was given change nothing here: automation gives the same to all.
    fn follow_usable_folders(&mut self, context: &mut Context<'_, Self>) {
        let now = solution_folder(&self.solution, context);
        if now != self.solution_folder {
            self.solution_folder = now;
            self.follow_folders(context);
        }
    }

    /// Takes back what automation gives when the folders that agents may use have changed, until every file was checked again, which begins here
    /// (TASKLIST-064). A person's window keeps its tasks.
    fn follow_folders(&mut self, context: &mut Context<'_, Self>) {
        self.folder_changes = self.folder_changes.saturating_add(1);
        if self.readers == Readers::Nobody {
            // Nothing was read yet, and whoever asks first makes every file be checked.
            return;
        }
        drop_in_background(mem::take(&mut self.given_rows), context);
        self.look_again(context);
        context.notify();
    }

    /// Does `work` once [`PAUSE`] is over. A pause that runs begins again if `restarts` says so, so that the work waits for the last of several changes.
    fn do_later(&mut self, work: Wanted, restarts: bool, context: &mut Context<'_, Self>) {
        self.wanted_later.add(work);
        if self.pause.is_some() && !restarts {
            return;
        }
        self.pause = Some(context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(PAUSE).await;
            let started = service.update(task_context, |this, update_context| {
                this.pause = None;
                let waited = mem::take(&mut this.wanted_later);
                this.wanted.add(waited);
                this.start_round(update_context);
                update_context.notify();
            });
            if started.is_err() {
                tracing::debug!("the Task List was gone before its pause was over");
            }
        }));
        context.notify();
    }

    /// Starts a round in the background that does what is wanted, unless one runs: that one starts the next when it ends. One that looks through files does not
    /// go on when every file is to be looked through, since the new round does all that it did (TASKLIST-025). Closing the solution wants that too, because
    /// the folders of the agents change with it.
    fn start_round(&mut self, context: &mut Context<'_, Self>) {
        if self.wanted.everything && self.is_scanning() {
            self.round = None;
        }
        if self.round.is_some() || self.wanted.is_nothing() || self.readers == Readers::Nobody {
            return;
        }
        let wanted = mem::take(&mut self.wanted);
        // Whatever changes what the user chose to see asks for the rows to be worked out again.
        let is_view_same = !wanted.arrangement;
        let is_stopped = Arc::<AtomicBool>::default();
        let scan = wanted.has_scan().then(|| self.scan(wanted, &is_stopped, context));
        let view = self.chosen_view(context);
        self.arranged_for = (view.shown_columns.clone(), view.grouping);
        let shown = (self.rows.clone(), self.given_rows.clone());
        let folder_changes = self.folder_changes;
        let is_scanning = scan.is_some();
        let task = context.spawn(async move |service, task_context| {
            let working = task_context.background_spawn(async move { RoundResult::of(scan, view, shown, (is_view_same, folder_changes)) });
            // A round that was stopped has nobody who waits for it.
            let Some(done) = working.await else { return };
            let applied = service.update(task_context, |this, update_context| this.finish_round(done, update_context));
            if applied.is_err() {
                tracing::debug!("the Task List was gone before it had looked through the files");
            }
        });
        self.round = Some(RunningRound { is_scanning, is_stopped, _task: task });
        context.notify();
    }

    /// Takes what a round came to, and starts the next one when something is wanted since.
    fn finish_round(&mut self, done: RoundResult, context: &mut Context<'_, Self>) {
        self.round = None;
        self.has_looked |= done.was_everything;
        if done.was_everything {
            self.folder_changes_checked = done.folder_changes;
        }
        if let Some(records) = done.records {
            // A file that has no record is looked through later, with the text that it has then.
            Arc::make_mut(&mut self.edits).keep_from(|key| records.files.get(key.to_str()?).map(|record| record.first_edit));
            drop_in_background(mem::replace(&mut self.records, Arc::new(records)), context);
            // The records have all of it now.
            drop_in_background(mem::take(&mut self.finished), context);
        }
        let rows = TaskRows::new(done.lists.everything, done.arrangement, Arc::clone(&self.edits));
        let given_rows = match done.given_arrangement {
            // Which files are open to agents is not known while their folders have changed since every file was checked.
            _ if !self.are_folders_checked() => TaskRows::default(),
            Some(arrangement) => TaskRows::new(done.lists.given, arrangement, Arc::clone(&self.edits)),
            None => rows.clone(),
        };
        drop_in_background(mem::replace(&mut self.rows, rows), context);
        drop_in_background(mem::replace(&mut self.given_rows, given_rows), context);
        self.title = done.title;
        self.start_round(context);
        context.notify();
    }

    /// Returns the look through the files that `wanted` names, with what it needs from the user interface thread. It stops once `is_stopped` is set.
    fn scan(&self, wanted: Wanted, is_stopped: &Arc<AtomicBool>, context: &mut Context<'_, Self>) -> TaskScan {
        let files = if wanted.everything { ScannedFiles::Everything(self.solution.read(context).tree()) } else { ScannedFiles::Files(wanted.files) };
        let entries = self.documents.read(context).documents();
        let documents = entries.into_iter().map(|entry| OpenDocument { path: entry.path().to_path_buf(), text: entry.text_snapshot(context) }).collect();
        // What every agent may use is what one may use that was given no folders of its own, as it is now.
        let agents = FileAccess::of(context, CommandOrigin::Agent(None));
        TaskScan {
            files,
            documents,
            first_edit: self.edits.next_number(),
            known: Arc::clone(&self.records),
            finder: Arc::clone(&self.finder),
            detection: self.detection,
            providers: StructureProviders::now(context),
            agents,
            reads_everything: self.reads_everything(),
            ids: Arc::clone(&self.ids),
            is_stopped: Arc::clone(is_stopped),
            finished: Arc::clone(&self.finished),
        }
    }

    /// Returns what the user chose to see, as it is now.
    fn chosen_view(&self, context: &Context<'_, Self>) -> ChosenView {
        let (shown_columns, grouping) = shown_now(context);
        ChosenView {
            scope: self.scope,
            documents: self.open.iter().map(|state| state.document.clone()).collect(),
            tree: self.solution.read(context).tree(),
            search: self.search.clone(),
            shown_columns,
            sorting: self.sorting,
            grouping,
            collapsed: Arc::clone(&self.collapsed),
        }
    }
}

/// Returns the folder of the solution that is open in `solution`, and where its name leads if that is known.
fn solution_folder(solution: &Entity<SolutionService>, app: &App) -> Option<(PathBuf, Option<PathBuf>)> {
    let file = solution.read(app).session()?.solution();
    Some((file.folder().to_path_buf(), file.followed_folder().map(Path::to_path_buf)))
}

/// Returns the columns that the settings show and those that they group by.
fn shown_now(app: &App) -> (Vec<TaskColumn>, TaskGrouping) {
    (TaskColumn::shown(&SettingsRegistry::get(app, &COLUMNS_SETTING)), SettingsRegistry::get(app, &GROUPING_SETTING))
}

/// Returns what is known of each open document of `documents`, in the order of their tabs.
fn open_states(documents: &Entity<DocumentWell>, app: &App) -> Vec<OpenState> {
    let well = documents.read(app);
    let active = well.active().map(DocumentEntry::path);
    let state = |entry: &DocumentEntry| OpenState {
        document: ScopeDocument { path: entry.path().to_path_buf(), is_active: active == Some(entry.path()), is_dirty: entry.is_dirty(app) },
        version: entry.text_snapshot(app).map(|text| text.version()),
    };
    well.documents().into_iter().map(state).collect()
}

/// Returns what a command is told that names a task that there is not.
fn no_task(id: u64) -> String {
    format!("The Task List has no task with the id {id}.")
}

/// Returns what a command is told that names a group that there is not.
fn no_group(identity: &str) -> String {
    format!("The Task List has no group called \"{identity}\".")
}

#[cfg(test)]
#[path = "../tests/unit/task_list_service.rs"]
mod tests;
