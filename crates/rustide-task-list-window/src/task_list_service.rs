//! The [`TaskListService`] type: the tasks of the session, kept up to date in the background, and what the window shows of them (TASKLIST-020 to
//! TASKLIST-024, TASKLIST-060, TASKLIST-064).

use std::{
    collections::HashSet,
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Weak, atomic::AtomicU64},
    time::Duration,
};

use gpui::{App, AppContext as _, ClipboardItem, Context, Entity, Subscription, Task as BackgroundTask};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_editor_view::StructureProviders;
use rustide_text::TextVersion;
use rustide_user_interface::{
    AgentFolders, ClosedFolders, ColumnSorting, CommandDispatcher, DocumentEdits, DocumentEditsEvent, DocumentEntry, DocumentWell, FileAccess, ListRows as _,
    ListSelection, SelectionChange, SettingsRegistry, SolutionService, StatePart, drop_in_background,
};
use rustide_workspace::SolutionTree;
use serde_json::{Value, json};

use crate::{
    task_column::{COLUMNS_SETTING, TaskColumn},
    task_file::FileKey,
    task_list::{Task, TaskList, TaskPlace},
    task_rows::{Arrangement, KeptEdits, PendingEdits, TaskRow, TaskRowKey, TaskRows},
    task_scan::{FileRecords, OpenDocument, ScannedFiles, TaskScan, TaskSource},
    task_token::TOKENS_SETTING,
    task_view::{ChosenView, GROUPING_SETTING, GroupColumn, ScopeDocument, TaskScope},
    token_finder::TokenFinder,
};

/// How long the list waits after an edit before it looks through the document again, so that it does so a short while after the last key (TASKLIST-021).
const PAUSE: Duration = Duration::from_millis(250);

/// How many edits of one document wait for the list at most before it looks through the document without waiting for the last key, so that somebody who
/// goes on typing does not make them ever more.
const MOST_WAITING_EDITS: usize = 256;

/// For whom the list is (TASKLIST-064).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Readers {
    /// Nobody has asked for it, so nothing is read (TASKLIST-020).
    Nobody,
    /// Only agents have, with these connections. A file is read when each of them may use it.
    Agents(Vec<Option<AgentConnectionId>>),
    /// A person has: every file is read, and what a person sees an agent can read.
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

/// What a round of work in the background came to.
#[derive(Debug)]
struct RoundResult {
    /// What is known of the files now, when files were looked through.
    records: Option<FileRecords>,
    /// Every task.
    list: Arc<TaskList>,
    /// The rows of the window.
    arrangement: Arrangement,
    /// Whether every file was looked through.
    was_everything: bool,
}

/// The tasks of the session and what the window shows of them. It exists without a window, so the commands and the states work headless.
///
/// Reading files, finding comments and working out the rows happen in rounds on a background thread, one at a time (TASKLIST-020). What is wanted while a
/// round runs is done by the next one.
#[derive(Debug)]
pub(crate) struct TaskListService {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// For whom the list is.
    readers: Readers,
    /// What is known of every file that was looked through.
    records: Arc<FileRecords>,
    /// The rows of the window, with every task.
    rows: TaskRows,
    /// The edits of open documents since their tasks were found.
    edits: Arc<PendingEdits>,
    /// The rows that are selected (TASKLIST-040).
    selection: ListSelection<TaskRows>,
    /// What finds the tasks in a text, with the tokens of now.
    finder: Arc<TokenFinder>,
    /// The id of the next new task.
    ids: Arc<AtomicU64>,
    /// The scope (TASKLIST-035). It is the entire solution each time Rustide starts.
    scope: TaskScope,
    /// The text of the search box (TASKLIST-036).
    search: String,
    /// The column that the tasks are sorted by, kept while Rustide runs (TASKLIST-031).
    sorting: Option<ColumnSorting>,
    /// The groups that are collapsed, by their keys, kept while Rustide runs.
    collapsed: Arc<HashSet<u64>>,
    /// The columns shown and the column of the groups when the rows were worked out last.
    arranged_for: (Vec<TaskColumn>, Option<GroupColumn>),
    /// The open documents when they were looked at last.
    open: Vec<OpenState>,
    /// The tree of the solution when it was looked at last, to see whether it is another one now.
    tree_seen: Option<Weak<SolutionTree>>,
    /// What the next round does.
    wanted: Wanted,
    /// What a round does once the pause is over.
    wanted_later: Wanted,
    /// The round that runs.
    round: Option<BackgroundTask<()>>,
    /// Whether the round that runs looks through files.
    is_scanning: bool,
    /// The pause after an edit.
    pause: Option<BackgroundTask<()>>,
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

impl RoundResult {
    /// Does the work of a round: looks through the files of `scan`, if there is one, and works out the rows for `view` of the tasks then, which are those
    /// of `list` when no file was looked through.
    fn of(scan: Option<TaskScan>, view: ChosenView, list: Arc<TaskList>) -> Self {
        let was_everything = scan.as_ref().is_some_and(|looked| matches!(looked.files, ScannedFiles::Everything(_)));
        let records = scan.map(TaskScan::run);
        let tasks = records.as_ref().map_or(list, |known| Arc::new(known.list()));
        let arrangement = Arrangement::new(&tasks, &view.resolve());
        Self { records, list: tasks, arrangement, was_everything }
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
            context.observe_global::<AgentFolders>(Self::follow_folders),
            context.observe_global::<ClosedFolders>(Self::follow_folders),
        ];
        Self {
            solution: solution.clone(),
            documents: documents.clone(),
            readers: Readers::Nobody,
            records: Arc::default(),
            rows: TaskRows::default(),
            edits: Arc::default(),
            selection: ListSelection::default(),
            finder: Arc::new(TokenFinder::new(&SettingsRegistry::get(context, &TOKENS_SETTING), 0)),
            ids: Arc::new(AtomicU64::new(1)),
            scope: TaskScope::default(),
            search: String::new(),
            sorting: None,
            collapsed: Arc::default(),
            arranged_for: (Vec::new(), None),
            open: Vec::new(),
            tree_seen: None,
            wanted: Wanted::default(),
            wanted_later: Wanted::default(),
            round: None,
            is_scanning: false,
            pause: None,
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

    /// Returns the rows of the window, with every task.
    pub(crate) const fn rows(&self) -> &TaskRows {
        &self.rows
    }

    /// Returns which rows are selected.
    pub(crate) const fn selection(&self) -> &ListSelection<TaskRows> {
        &self.selection
    }

    /// Returns the scope.
    pub(crate) const fn scope(&self) -> TaskScope {
        self.scope
    }

    /// Returns the text of the search box.
    pub(crate) fn search(&self) -> &str {
        &self.search
    }

    /// Returns the column that the tasks are sorted by.
    pub(crate) const fn sorting(&self) -> Option<ColumnSorting> {
        self.sorting
    }

    /// Returns whether a person has asked for the list, so that every file is read.
    pub(crate) fn is_the_users(&self) -> bool {
        self.readers == Readers::Person
    }

    /// Returns whether Clear All Filters has something to clear, which is a scope that is not the entire solution (TASKLIST-037).
    pub(crate) fn has_filters_to_clear(&self) -> bool {
        self.scope != TaskScope::EntireSolution
    }

    /// Returns whether files are looked through now, or will be in a moment.
    pub(crate) fn is_looking(&self) -> bool {
        self.is_scanning || self.wanted.has_scan() || self.wanted_later.has_scan()
    }

    /// Returns the text that stands in place of the tasks while none is shown (TASKLIST-005), or `None` for a list that is blank.
    pub(crate) fn message(&self, app: &App) -> Option<&'static str> {
        let has_something_open = self.solution.read(app).session().is_some() || !self.open.is_empty();
        if self.rows.row_count() > 0 || self.readers == Readers::Nobody || !has_something_open {
            return None;
        }
        Some(match (self.rows.list().tasks().is_empty(), self.has_looked) {
            (false, _) => "No task matches the filters.",
            (true, false) => "Looking for task comments...",
            (true, true) => "No task comments.",
        })
    }

    /// Takes note that the list is asked for on behalf of `origin`, and looks for tasks when the list is for more readers than before, so also when it is
    /// the first to ask (TASKLIST-020). The list of agents becomes the user's once a person asks, and never an agent's again (TASKLIST-064).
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

    /// Takes note that the list is for `origin` too, and returns whether it is for more readers than before.
    fn add_reader(&mut self, origin: CommandOrigin, context: &Context<'_, Self>) -> bool {
        if self.readers == Readers::Nobody {
            // What happened while nobody had asked was not followed.
            self.open = open_states(&self.documents, context);
            self.tree_seen = self.solution.read(context).tree().as_ref().map(Arc::downgrade);
            let tokens = SettingsRegistry::get(context, &TOKENS_SETTING);
            if tokens != *self.finder.tokens() {
                self.finder = Arc::new(TokenFinder::new(&tokens, self.finder.generation().saturating_add(1)));
            }
        }
        match origin {
            // Rustide itself may use every file, as a person may.
            CommandOrigin::User | CommandOrigin::Rustide => mem::replace(&mut self.readers, Readers::Person) != Readers::Person,
            CommandOrigin::Agent(connection) => match &mut self.readers {
                Readers::Person => false,
                Readers::Agents(known) if known.contains(&connection) => false,
                Readers::Agents(known) => {
                    known.push(connection);
                    true
                }
                Readers::Nobody => {
                    self.readers = Readers::Agents(vec![connection]);
                    true
                }
            },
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

    /// Collapses the group that commands call `identity` if it is expanded, and expands it if it is collapsed (TASKLIST-038).
    ///
    /// # Errors
    ///
    /// Returns that there is no such group.
    pub(crate) fn toggle_group(&mut self, identity: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = self.rows.group(identity).ok_or_else(|| no_group(identity))?.key;
        let collapsed = Arc::make_mut(&mut self.collapsed);
        if !collapsed.remove(&key) {
            collapsed.insert(key);
        }
        self.arrange_again(context);
        Ok(())
    }

    /// Selects the task `id` in the way `change` says (TASKLIST-040).
    ///
    /// # Errors
    ///
    /// Returns why nothing was selected: no task has that id, or the window does not show the task.
    pub(crate) fn select_task(&mut self, id: u64, change: SelectionChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.rows.list().task(id).ok_or_else(|| no_task(id))?;
        if self.rows.position(TaskRowKey::Task(id)).is_none() {
            return Err(format!("The Task List does not show the task {id}: the scope, the search or a collapsed group hides it."));
        }
        self.select(TaskRowKey::Task(id), change, context);
        Ok(())
    }

    /// Selects the row of the group that commands call `identity` in the way `change` says.
    ///
    /// # Errors
    ///
    /// Returns that there is no such group.
    pub(crate) fn select_group(&mut self, identity: &str, change: SelectionChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = self.rows.group(identity).ok_or_else(|| no_group(identity))?.key;
        self.select(TaskRowKey::Group(key), change, context);
        Ok(())
    }

    /// Selects the task `id` alone if the window shows it, as going to a task does (TASKLIST-041).
    pub(crate) fn select_if_shown(&mut self, id: u64, context: &mut Context<'_, Self>) {
        if self.rows.position(TaskRowKey::Task(id)).is_some() {
            self.select(TaskRowKey::Task(id), SelectionChange::Only, context);
        }
    }

    /// Returns the file of the task `id` and where its token stands now.
    ///
    /// # Errors
    ///
    /// Returns that no task has that id.
    pub(crate) fn place_of(&self, id: u64) -> Result<(PathBuf, TaskPlace), String> {
        let task = self.rows.list().task(id).ok_or_else(|| no_task(id))?;
        Ok((task.file.path.clone(), self.rows.place_of(task)))
    }

    /// Returns the position of the row that Next Task and Previous Task go on from: the one selected last, if it is shown (TASKLIST-042).
    pub(crate) fn current_position(&self) -> Option<usize> {
        self.selection.current(&self.rows).and_then(|key| self.rows.position(key))
    }

    /// Returns whether a task that is shown is selected, so that Copy has something to write (TASKLIST-043).
    pub(crate) fn has_selected_task(&self) -> bool {
        self.selected_positions().next().is_some()
    }

    /// Puts a line for each selected task on the clipboard, in the order shown: the cells of the columns shown with tabs between them, the priority as its
    /// word (TASKLIST-043).
    ///
    /// # Errors
    ///
    /// Returns that no task is selected.
    pub(crate) fn copy_selected(&self, app: &App) -> Result<(), String> {
        let mut positions: Vec<usize> = self.selected_positions().collect();
        positions.sort_unstable();
        let columns = TaskColumn::shown(&SettingsRegistry::get(app, &COLUMNS_SETTING));
        let line = |position: usize| match self.rows.row(position)? {
            TaskRow::Task { task, place, .. } => Some(columns.iter().map(|column| task.text(*column, place)).collect::<Vec<_>>().join("\t")),
            TaskRow::Group(_) => None,
        };
        let lines: Vec<String> = positions.into_iter().filter_map(line).collect();
        if lines.is_empty() {
            return Err("No task is selected.".to_owned());
        }
        app.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
        Ok(())
    }

    /// Returns the tasks in `part` of all that were found, whatever the window shows of them, and how far looking is (TASKLIST-060). The work for it
    /// depends on the number of those tasks only (LONGSTATE-030).
    pub(crate) fn entries_state(&self, part: StatePart) -> Value {
        let list = self.rows.list();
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

    /// Returns what automation shows of `task`.
    fn entry_state(&self, task: &Task) -> Value {
        let place = self.rows.place_of(task);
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

    /// Returns the positions of the selected tasks that are shown, in no particular order.
    fn selected_positions(&self) -> impl Iterator<Item = usize> {
        let tasks = self.selection.keys().filter(|key| matches!(key, TaskRowKey::Task(_)));
        tasks.filter_map(|key| self.rows.position(key))
    }

    /// Selects the row `key` in the way `change` says.
    fn select(&mut self, key: TaskRowKey, change: SelectionChange, context: &mut Context<'_, Self>) {
        let replaced = self.selection.select(&self.rows, key, change);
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
            Arc::make_mut(&mut self.edits).forget(&FileKey::of(&closed.document.path));
            now.files.push(closed.document.path.clone());
        }
        if !later.is_nothing() {
            let waiting = later.files.iter().map(|path| self.edits.count_of(&FileKey::of(path))).max().unwrap_or(0);
            self.do_later(later, waiting < MOST_WAITING_EDITS, context);
        }
        if !now.is_nothing() {
            self.wanted.add(now);
            self.start_round(context);
        }
        context.notify();
    }

    /// Takes note of an edit of a document whose tasks are listed, so that they stay on their lines (TASKLIST-021). The document is not read here: it
    /// is being updated.
    fn follow_edit(&mut self, event: DocumentEditsEvent<'_>, context: &mut Context<'_, Self>) {
        match event {
            DocumentEditsEvent::Edited { path, edit, after } => {
                let file = FileKey::of(path);
                if self.records.files.contains_key(&file) {
                    Arc::make_mut(&mut self.edits).add(file, after.version(), edit.clone());
                    self.rows = self.rows.with_edits(Arc::clone(&self.edits));
                    context.notify();
                }
            }
            DocumentEditsEvent::Discarded { path } => {
                Arc::make_mut(&mut self.edits).forget(&FileKey::of(path));
                self.rows = self.rows.with_edits(Arc::clone(&self.edits));
                context.notify();
            }
            // The document stays open, and the list has its text.
            DocumentEditsEvent::Saved { .. } => {}
        }
    }

    /// Looks through every file again when the tokens have changed (TASKLIST-013), and works out the rows again when the columns or the grouping have.
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        if self.readers == Readers::Nobody {
            return;
        }
        let tokens = SettingsRegistry::get(context, &TOKENS_SETTING);
        if tokens != *self.finder.tokens() {
            self.finder = Arc::new(TokenFinder::new(&tokens, self.finder.generation().saturating_add(1)));
            self.look_again(context);
            context.notify();
        }
        if shown_now(context) != self.arranged_for {
            self.arrange_again(context);
        }
    }

    /// Looks through every file again when the folders that agents may use have changed, while the list is for agents (TASKLIST-064).
    fn follow_folders(&mut self, context: &mut Context<'_, Self>) {
        if matches!(self.readers, Readers::Agents(_)) {
            self.look_again(context);
        }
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

    /// Starts a round in the background that does what is wanted, unless one runs: that one starts the next when it ends.
    fn start_round(&mut self, context: &mut Context<'_, Self>) {
        if self.round.is_some() || self.wanted.is_nothing() || self.readers == Readers::Nobody {
            return;
        }
        let wanted = mem::take(&mut self.wanted);
        let scan = wanted.has_scan().then(|| self.scan(wanted, context));
        let view = self.chosen_view(context);
        self.arranged_for = (view.shown_columns.clone(), view.grouping);
        let list = Arc::clone(self.rows.list());
        self.is_scanning = scan.is_some();
        self.round = Some(context.spawn(async move |service, task_context| {
            let done = task_context.background_spawn(async move { RoundResult::of(scan, view, list) }).await;
            let applied = service.update(task_context, |this, update_context| this.finish_round(done, update_context));
            if applied.is_err() {
                tracing::debug!("the Task List was gone before it had looked through the files");
            }
        }));
        context.notify();
    }

    /// Takes what a round came to, and starts the next one when something is wanted since.
    fn finish_round(&mut self, done: RoundResult, context: &mut Context<'_, Self>) {
        self.round = None;
        self.is_scanning = false;
        self.has_looked |= done.was_everything;
        if let Some(records) = done.records {
            Arc::make_mut(&mut self.edits).keep(|file| match records.files.get(file).map(|record| record.source) {
                Some(TaskSource::Document(version)) => KeptEdits::After(version),
                Some(TaskSource::Disk(_)) => KeptEdits::All,
                None => KeptEdits::None,
            });
            drop_in_background(mem::replace(&mut self.records, Arc::new(records)), context);
        }
        let rows = TaskRows::new(done.list, Arc::new(done.arrangement), Arc::clone(&self.edits));
        drop_in_background(mem::replace(&mut self.rows, rows), context);
        self.start_round(context);
        context.notify();
    }

    /// Returns the look through the files that `wanted` names, with what it needs from the user interface thread.
    fn scan(&self, wanted: Wanted, context: &mut Context<'_, Self>) -> TaskScan {
        let files = if wanted.everything { ScannedFiles::Everything(self.solution.read(context).tree()) } else { ScannedFiles::Files(wanted.files) };
        let entries = self.documents.read(context).documents();
        let documents = entries.into_iter().map(|entry| OpenDocument { path: entry.path().to_path_buf(), text: entry.text_snapshot(context) }).collect();
        let connections = match &self.readers {
            Readers::Agents(connections) => connections.clone(),
            Readers::Nobody | Readers::Person => Vec::new(),
        };
        // Each of them may use what it may use now, not what it could when it asked.
        let access_of = |connection: Option<AgentConnectionId>, app: &mut App| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(connection), |agent_app| FileAccess::now(agent_app))
        };
        TaskScan {
            files,
            documents,
            known: Arc::clone(&self.records),
            finder: Arc::clone(&self.finder),
            providers: StructureProviders::now(context),
            agents: connections.into_iter().map(|connection| access_of(connection, context)).collect(),
            ids: Arc::clone(&self.ids),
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

/// Returns the columns that the settings show and the column that they group by.
fn shown_now(app: &App) -> (Vec<TaskColumn>, Option<GroupColumn>) {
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
