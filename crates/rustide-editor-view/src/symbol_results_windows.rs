//! The [`SymbolResultsWindows`] type: the Find Symbol Results windows, of which there are several while the user keeps some (GODEF-004, FINDREF-018).

use std::{
    collections::VecDeque,
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    slice,
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task, WeakEntity};
use parking_lot::Mutex;
use rustide_commands::{CommandId, CommandOrigin, Guarded, ReadingNeeds};
use rustide_user_interface::{
    CommandDispatcher, DefaultPlace, DockingEvent, DockingService, DocumentEdits, DocumentEditsEvent, GroupPlace, ListUsedLast, RegistrationError,
    SettingsRegistry, SolutionService, StatePart, StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId, ToolWindowInUse, add_tool_window,
    show_tool_window, tool_window,
};
use rustide_workspace::EditLog;
use serde_json::{Value, json};

use crate::{
    EditorView, grouped_results::GroupedResults, reference_list::register_reference_list_state, symbol_result_places::SymbolResultPlaces,
    symbol_results::SymbolResults, symbol_results_commands::COPY, symbol_results_window::SymbolResultsWindow,
};

/// What the results are called among the lists whose places F8 goes through (FINDREF-015).
pub(crate) const RESULTS_LIST: &str = "symbol-results";

/// How many windows can keep their results at the same time (FINDREF-018).
const MOST_KEPT_WINDOWS: usize = 5;

/// The tool windows with results, in the order of their numbers: one more than can keep their results, so that there is always one for the next search.
const TOOL_WINDOWS: [ToolWindowId; 6] = [
    ToolWindowId::new("find-symbol-results"),
    ToolWindowId::new("find-symbol-results-2"),
    ToolWindowId::new("find-symbol-results-3"),
    ToolWindowId::new("find-symbol-results-4"),
    ToolWindowId::new("find-symbol-results-5"),
    ToolWindowId::new("find-symbol-results-6"),
];

/// Where the tabs of the results stand below the documents: after the Error List and before the Output window (MAINWIN-031).
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(200));

/// The rows of the Edit menu that act on the results while their window is in use (MENUBAR-030).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[(CommandId::new("edit.copy"), COPY)];

/// The state of the window with results that was used last (GODEF-014, FINDREF-022).
const WINDOW_STATE: &str = "symbol-results.window";

/// The state of all windows with results (FINDREF-018).
const WINDOWS_STATE: &str = "symbol-results.windows";

/// The application's windows with results.
struct MainSymbolResults(Entity<SymbolResultsWindows>);

impl Global for MainSymbolResults {}

/// A window with results.
#[derive(Debug)]
struct AddedWindow {
    /// The tool window.
    tool_window: ToolWindowId,
    /// The results.
    set: Entity<SymbolResults>,
    /// What is in the window.
    view: Entity<SymbolResultsWindow>,
    /// The texts of its tab and its title bar, once it has had results, and what an agent needs to read them.
    titles: Option<(String, String, ReadingNeeds)>,
    /// Follows the results for the titles.
    _subscription: Subscription,
}

/// The list of references in the box of a hint, with the editor that shows it (REFHINT-059).
type BoxedList = (WeakEntity<SymbolResults>, WeakEntity<EditorView>);

/// The windows with results. The first tool window is there from the start, closed until something is found, and the others are added when a search needs them.
#[derive(Debug)]
pub(crate) struct SymbolResultsWindows {
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The windows that were added, in the order of their numbers.
    windows: Vec<AddedWindow>,
    /// The windows by their positions in [`Self::windows`], in the order in which they were used last.
    used: Vec<usize>,
    /// The list in the box of a reference hint, while that is open. It is no window, but its places follow the edits as the others do, and the commands act on
    /// it (REFHINT-061).
    boxed: Option<BoxedList>,
    /// The tool window that the user worked in when that changed last.
    in_use: Option<ToolWindowId>,
    /// The edits of the open documents, which the places follow (FINDREF-016).
    edits: Arc<Mutex<EditLog>>,
    /// The files whose edits can be forgotten once the places in them have moved for good.
    files_to_settle: VecDeque<PathBuf>,
    /// The work that moves them.
    settling: Option<Task<()>>,
    /// The solution that was open last, and what follows it.
    solution: (Option<PathBuf>, Option<Subscription>),
    /// The subscriptions to the closing of tool windows, to where the user works, and to the settings.
    _subscriptions: [Subscription; 3],
}

/// Adds the Find Symbol Results window to `app`: the tool window in `docking`, closed until something is found, and the states `symbol-results.window` and
/// `symbol-results.windows`.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when one of the states is registered already.
pub fn register_symbol_results_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let windows = app.new(|context| SymbolResultsWindows::new(docking, context));
    let (shown, listed) = (windows.clone(), windows.clone());
    StateRegistry::register_long(
        app,
        WINDOW_STATE,
        "The Find Symbol Results window that was used last: the text of its title bar and the text of its tab, what was searched (references or implementations) and the symbol the results are for, whether it is shown, whether a search still runs, whether there are more places than it told and, when it did not finish, the problem, the scope, the grouping and the text by which the places are filtered, the definitions of references with their numbers, its groups with their ids, levels and counts, whether each is collapsed and whether its heading is selected, a part of all places in the order in which they were found with their code as text and in its colored parts, for a reference its definition, its kind and where in the code the found name begins and ends, whether each is selected and whether the scope and the search text leave it in the list, how many places there are in all and the position of the first one given, whether results are being grouped, which show only once they are ready, the columns in the order shown, their widths in pixels (columnWidths, null for the one that takes the rest), the rows on the screen, its toolbar, its context menu and the place that was selected last, which symbol-results.open opens when it is given no row. The state shell.docking says where the window is. Its list is `locations`.",
        Rc::new(move |reader_app, part| shown.read(reader_app).used_last_state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    StateRegistry::register(
        app,
        WINDOWS_STATE,
        "The Find Symbol Results windows, in the order of their numbers: each with its number, its tool window, its title, whether its results are kept when something else is searched for, and whether it was used last. The commands of the results act on that one, and the state symbol-results.window shows it. The command symbol-results.show-window shows one by its number.",
        Rc::new(move |reader_app| listed.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    register_reference_list_state(app)?;
    let followed = windows.clone();
    DocumentEdits::follow(app, Rc::new(move |event, follower_app| followed.update(follower_app, |this, context| this.follow_edits(event, context))));
    app.set_global(MainSymbolResults(windows));
    Ok(())
}

impl SymbolResultsWindows {
    /// Creates the windows in `docking`: the first one, and the others as they are needed.
    fn new(docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.subscribe(docking, |this, _, event: &DockingEvent, docking_context| match event {
                DockingEvent::Closed(id) => this.give_up(*id, docking_context),
                DockingEvent::FocusRequested(_)
                | DockingEvent::PositionMenuRequested(_)
                | DockingEvent::WorkGoesOnInMainWindow
                | DockingEvent::FloatingWindowMoved(_) => {}
            }),
            context.observe_global::<ToolWindowInUse>(Self::follow_use),
            context.observe_global::<SettingsRegistry>(|this, settings_context| {
                for window in &this.windows {
                    window.set.update(settings_context, SymbolResults::follow_settings);
                }
            }),
        ];
        let mut windows = Self {
            docking: docking.clone(),
            windows: Vec::new(),
            used: Vec::new(),
            boxed: None,
            in_use: ToolWindowInUse::current(context),
            edits: Arc::default(),
            files_to_settle: VecDeque::new(),
            settling: None,
            solution: (None, None),
            _subscriptions: subscriptions,
        };
        windows.add_window(context);
        windows
    }

    /// Returns the windows of `app`.
    pub(crate) fn global(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainSymbolResults>().map(|main| main.0.clone())
    }

    /// Adds the next tool window and returns its results, or `None` when all are there.
    fn add_window(&mut self, context: &mut Context<'_, Self>) -> Option<Entity<SymbolResults>> {
        let index = self.windows.len();
        let id = *TOOL_WINDOWS.get(index)?;
        let edits = Arc::clone(&self.edits);
        let set = context.new(|_| SymbolResults::following(edits));
        let windows = context.weak_entity();
        let view = context.new(|view_context| SymbolResultsWindow::new(&windows, &set, (&self.docking, id), view_context));
        let entry = ToolWindowEntry::new("Find Symbol Results", &view, context);
        add_tool_window(context, &self.docking, id, tool_window(entry, PLACE).with_edit_commands(EDIT_COMMANDS).closed_at_first());
        let subscription = context.observe(&set, |this, changed, observer_context| this.follow_titles(&changed, observer_context));
        self.windows.push(AddedWindow { tool_window: id, set: set.clone(), view, titles: None, _subscription: subscription });
        self.used.insert(0, index);
        Some(set)
    }

    /// Returns the position of the window with the results `set`.
    fn index_of(&self, set: &Entity<SymbolResults>) -> Option<usize> {
        self.windows.iter().position(|window| window.set == *set)
    }

    /// Returns the window that was used last.
    fn used_last_window(&self) -> Option<&AddedWindow> {
        self.windows.get(*self.used.last()?)
    }

    /// Returns the results in the window that was used last.
    pub(crate) fn used_last(&self) -> Option<&Entity<SymbolResults>> {
        self.used_last_window().map(|window| &window.set)
    }

    /// Returns the results in `id`, or those that the commands act on when that is `None` or shows something else.
    pub(crate) fn results_in(&self, id: Option<ToolWindowId>) -> Option<Entity<SymbolResults>> {
        let window = self.windows.iter().find(|window| Some(window.tool_window) == id);
        window.map(|found| found.set.clone()).or_else(|| self.acted_on())
    }

    /// Returns the results that the commands act on: the list in the box of a hint while that is open, or those in the window that was used last (REFHINT-061).
    pub(crate) fn acted_on(&self) -> Option<Entity<SymbolResults>> {
        self.boxed().map(|(set, _)| set).or_else(|| self.used_last().cloned())
    }

    /// Returns the list in the box of a hint with the editor that shows it, while the box is open.
    pub(crate) fn boxed(&self) -> Option<(Entity<SymbolResults>, Entity<EditorView>)> {
        let (set, editor) = self.boxed.as_ref()?;
        Some((set.upgrade()?, editor.upgrade()?))
    }

    /// Creates the empty list for the box that `editor` opens, on which the commands act from now on. The editor keeps it.
    pub(crate) fn open_box(&mut self, editor: &Entity<EditorView>, context: &mut Context<'_, Self>) -> Entity<SymbolResults> {
        self.watch_solution(context);
        let edits = Arc::clone(&self.edits);
        let set = context.new(|_| {
            let mut results = SymbolResults::following(edits);
            results.is_open = true;
            results
        });
        self.boxed = Some((set.downgrade(), editor.downgrade()));
        context.notify();
        set
    }

    /// Lets the commands act on the windows again, because the box has closed.
    pub(crate) fn close_box(&mut self, context: &mut Context<'_, Self>) {
        self.boxed = None;
        context.notify();
    }

    /// Returns all results: those of the windows and the list in the box of a hint.
    fn sets(&self) -> impl Iterator<Item = Entity<SymbolResults>> + '_ {
        let boxed = self.boxed.as_ref().and_then(|(set, _)| set.upgrade());
        self.windows.iter().map(|window| window.set.clone()).chain(boxed)
    }

    /// Returns the results of a window for a list that moves there and is kept (REFHINT-052): those of one that is closed, of a new one, or of an open one
    /// whose results are not kept.
    ///
    /// # Errors
    ///
    /// Returns that too many results are kept already.
    pub(crate) fn for_kept_list(&mut self, context: &mut Context<'_, Self>) -> Result<Entity<SymbolResults>, String> {
        if self.kept_count(context) >= MOST_KEPT_WINDOWS {
            return Err(too_many_kept());
        }
        let closed = self.windows.iter().map(|window| &window.set).find(|set| !set.read(context).is_open).cloned();
        closed.or_else(|| self.add_window(context)).or_else(|| self.for_next_search(context)).ok_or_else(not_available)
    }

    /// Returns how many windows keep their results.
    fn kept_count(&self, app: &App) -> usize {
        self.windows.iter().filter(|window| window.set.read(app).is_kept).count()
    }

    /// Returns the results for the next search: those that were used last and are not kept, or those of a window that is added (FINDREF-018).
    pub(crate) fn for_next_search(&mut self, context: &mut Context<'_, Self>) -> Option<Entity<SymbolResults>> {
        self.watch_solution(context);
        let by_use = self.used.iter().rev().filter_map(|index| self.windows.get(*index)).map(|window| &window.set);
        let free = |is_open: bool| by_use.clone().find(|set| !set.read(context).is_kept && set.read(context).is_open == is_open).cloned();
        match free(true).or_else(|| free(false)) {
            Some(set) => Some(set),
            None => self.add_window(context),
        }
    }

    /// Makes the commands act on the window with `set`, because it gets new results or the user does something in it.
    pub(crate) fn use_window(&mut self, set: &Entity<SymbolResults>, context: &mut Context<'_, Self>) {
        let Some(index) = self.index_of(set) else { return };
        if !set.read(context).is_open {
            set.update(context, |shown, set_context| {
                shown.is_open = true;
                set_context.notify();
            });
        }
        ListUsedLast::use_list(context, RESULTS_LIST);
        if self.used.last() != Some(&index) {
            self.used.retain(|used| *used != index);
            self.used.push(index);
            context.notify();
        }
    }

    /// Makes the commands act on the window that the user went to.
    fn follow_use(&mut self, context: &mut Context<'_, Self>) {
        let in_use = ToolWindowInUse::current(context);
        if mem::replace(&mut self.in_use, in_use) == in_use {
            return;
        }
        if let Some(set) = self.windows.iter().find(|window| Some(window.tool_window) == in_use).map(|window| window.set.clone()) {
            self.use_window(&set, context);
        }
    }

    /// Ends the search in the tool window `id` and does not keep its results any more, because it was closed (FINDREF-005).
    fn give_up(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) {
        let Some(index) = self.windows.iter().position(|window| window.tool_window == id) else { return };
        let Some(set) = self.windows.get(index).map(|window| window.set.clone()) else { return };
        set.update(context, |closed, set_context| {
            closed.stop_search(set_context);
            closed.is_open = false;
            closed.is_kept = false;
            set_context.notify();
        });
        let is_open = |shown: &usize| self.windows.get(*shown).is_some_and(|window| window.set.read(context).is_open);
        if let Some(other) = self.used.iter().rev().copied().find(is_open) {
            self.used.retain(|used| *used != other);
            self.used.push(other);
        } else {
            ListUsedLast::leave(context, RESULTS_LIST);
        }
        context.notify();
    }

    /// Returns whether Keep Results can be switched for `set`: there is a window left for the next search.
    pub(crate) fn can_toggle_kept(&self, set: &SymbolResults, app: &App) -> bool {
        set.is_open && (set.is_kept || self.kept_count(app) < MOST_KEPT_WINDOWS)
    }

    /// Keeps the results of the window that was used last, or does not keep them any more (FINDREF-018).
    ///
    /// # Errors
    ///
    /// Returns that there are no results, or that too many are kept already.
    pub(crate) fn toggle_kept(&self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let set = self.used_last().filter(|set| set.read(context).is_open).ok_or_else(|| "There are no results to keep.".to_owned())?;
        if !self.can_toggle_kept(set.read(context), context) {
            return Err(too_many_kept());
        }
        set.update(context, |shown, set_context| {
            shown.is_kept = !shown.is_kept;
            set_context.notify();
        });
        Ok(())
    }

    /// Gives the window of `set` the names of its results, once it has some (FINDREF-003).
    fn follow_titles(&mut self, set: &Entity<SymbolResults>, context: &mut Context<'_, Self>) {
        let results = set.read(context);
        let titles = (results.tab_title(), results.title(), results.symbol_needs().clone());
        let has_results = results.generation() > 0;
        let Some(window) = self.windows.iter_mut().find(|window| window.set == *set).filter(|_| has_results) else { return };
        if window.titles.as_ref() == Some(&titles) {
            return;
        }
        window.titles = Some(titles.clone());
        let id = window.tool_window;
        let (tab_title, title, needs) = titles;
        let named = self.docking.update(context, |service, docking_context| {
            service.set_guarded_tab_title(id, Guarded::new(tab_title.into(), &needs), docking_context)?;
            service.set_guarded_title(id, Guarded::new(title.into(), &needs), docking_context)
        });
        if let Err(error) = named {
            tracing::warn!(?error, "the results window has no titles to set");
        }
    }

    /// Cancels the searches when the solution is closed or another one is opened (FINDREF-005).
    fn watch_solution(&mut self, context: &mut Context<'_, Self>) {
        if self.solution.1.is_some() {
            return;
        }
        if let Some(service) = SolutionService::main(context) {
            let path_of = |solution: &Entity<SolutionService>, app: &App| solution.read(app).session().map(|session| session.solution().path().to_path_buf());
            let subscription = context.observe(&service, move |this, solution, observer_context| {
                let open = path_of(&solution, observer_context);
                if mem::replace(&mut this.solution.0, open.clone()) != open {
                    for set in this.sets() {
                        set.update(observer_context, SymbolResults::stop_search);
                    }
                }
            });
            self.solution = (path_of(&service, context), Some(subscription));
        }
    }

    /// Lets the places follow `event` (FINDREF-016).
    fn follow_edits(&mut self, event: DocumentEditsEvent<'_>, context: &mut Context<'_, Self>) {
        let (path, is_edit) = match event {
            DocumentEditsEvent::Edited { path, edit, .. } => {
                self.edits.lock().record(path, slice::from_ref(edit));
                (path, true)
            }
            DocumentEditsEvent::Saved { path, unsaved_count } => {
                self.edits.lock().mark_saved(path, unsaved_count);
                (path, false)
            }
            DocumentEditsEvent::Discarded { path } => {
                self.edits.lock().take_back_unsaved(path);
                (path, false)
            }
        };
        let with_places: Vec<_> = self.sets().filter(|set| set.read(context).file(path).is_some()).collect();
        for set in &with_places {
            set.update(context, |_, set_context| set_context.notify());
        }
        if is_edit {
            return;
        }
        if with_places.is_empty() {
            self.forget_edits(path, u64::MAX);
        } else {
            self.files_to_settle.push_back(path.to_path_buf());
            self.settle_places(context);
        }
    }

    /// Forgets the edits of the file at `path` before the one with the number `end` that are in the file or were taken back.
    fn forget_edits(&self, path: &Path, end: u64) {
        self.edits.lock().forget_saved_in(path, end);
    }

    /// Moves the places of the next file whose document was saved or closed to where they are in the file, in the background, and forgets the edits that they
    /// followed until then. So the edits do not pile up.
    fn settle_places(&mut self, context: &mut Context<'_, Self>) {
        if self.settling.is_some() {
            return;
        }
        let Some(path) = self.files_to_settle.pop_front() else { return };
        let edits = self.edits.lock().clone();
        let end = edits.first_unsaved(&path);
        let mut sets = Vec::new();
        let mut to_move = Vec::new();
        for set in self.sets() {
            let results = set.read(context);
            if let Some(file) = results.file(&path) {
                sets.push((set.clone(), results.generation()));
                to_move.push((results.places().clone(), file));
            }
        }
        let work = context.background_spawn(async move {
            let moved: Vec<SymbolResultPlaces> = to_move.iter().map(|(places, file)| places.moved_to(end, file, &edits)).collect();
            (moved, edits)
        });
        self.settling = Some(context.spawn(async move |windows, task_context| {
            let (moved, followed) = work.await;
            let taken = windows.update(task_context, |this, update_context| {
                this.settling = None;
                for ((set, generation), places) in sets.iter().zip(&moved) {
                    set.update(update_context, |results, _| results.take_moved(places, *generation, (end, &path, &followed)));
                }
                this.forget_edits(&path, end);
                this.settle_places(update_context);
            });
            if let Err(error) = taken {
                tracing::debug!(%error, "the results windows are gone");
            }
        }));
    }

    /// Returns the results of the window whose number is written as `text`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such window.
    fn open_set_named(&self, text: &str, app: &App) -> Result<Entity<SymbolResults>, String> {
        let index = text.parse::<usize>().ok().and_then(|number| number.checked_sub(1));
        let window = index.and_then(|position| self.windows.get(position)).filter(|window| window.set.read(app).is_open);
        window.map(|found| found.set.clone()).ok_or_else(|| format!("There is no window with results that has the number \"{text}\"."))
    }

    /// Returns what a person sees of the window that was used last, with the places of `part` (GODEF-014).
    fn used_last_state(&self, part: StatePart, app: &App) -> Value {
        self.used_last_window().map_or(Value::Null, |window| window.view.read(app).state(part, app))
    }

    /// Returns the windows that are there (FINDREF-018).
    fn state(&self, app: &App) -> Value {
        let used_last = self.used.last().copied();
        let docking = self.docking.read(app);
        let of_window = |(index, window): (usize, &AddedWindow)| {
            let set = window.set.read(app);
            let titled = docking.tool_window(window.tool_window).filter(|_| window.titles.is_some());
            set.is_open.then(|| {
                json!({
                    "window": index.saturating_add(1),
                    "toolWindow": window.tool_window.as_str(),
                    "title": titled.map(|registered| registered.entry.told_title().as_ref()),
                    "isKept": set.is_kept,
                    "isUsedLast": used_last == Some(index),
                })
            })
        };
        json!({ "windows": self.windows.iter().enumerate().filter_map(of_window).collect::<Vec<_>>() })
    }
}

/// Shows the window with `set`, on which the commands act from now on. For an agent it comes forward without the focus when `is_quiet_for_agents`.
///
/// # Errors
///
/// Returns why the window could not be shown.
pub(crate) fn show_window(app: &mut App, set: &Entity<SymbolResults>, is_quiet_for_agents: bool) -> Result<(), String> {
    let windows = SymbolResultsWindows::global(app).ok_or_else(not_available)?;
    let shown = windows.update(app, |this, context| {
        this.use_window(set, context);
        this.follow_titles(set, context);
        this.index_of(set).and_then(|index| this.windows.get(index)).map(|window| (this.docking.clone(), window.tool_window))
    });
    let (docking, id) = shown.ok_or_else(not_available)?;
    if is_quiet_for_agents && matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
        return docking.update(app, |service, context| service.bring_forward(id, context)).map_err(|error| error.to_string());
    }
    show_tool_window(&docking, id, app)
}

/// Shows the window with the number `number`, as it is written in the state [`WINDOWS_STATE`] (FINDREF-018).
///
/// # Errors
///
/// Returns that there is no such window, or why it could not be shown.
pub(crate) fn show_window_with_number(app: &mut App, number: &str) -> Result<(), String> {
    let windows = SymbolResultsWindows::global(app).ok_or_else(not_available)?;
    let set = windows.read(app).open_set_named(number, app)?;
    show_window(app, &set, true)
}

/// Returns the results for the next search ([`SymbolResultsWindows::for_next_search`]), or `None` when there is no window for them.
pub(crate) fn results_for_next_search(app: &mut App) -> Option<Entity<SymbolResults>> {
    SymbolResultsWindows::global(app)?.update(app, SymbolResultsWindows::for_next_search)
}

/// Shows `found` in the Find Symbol Results window whose results are `results`, or says in the status bar why it could not (GODEF-004).
pub(crate) fn show_results(app: &mut App, results: &Entity<SymbolResults>, found: GroupedResults) {
    // The user can have kept the results while these were being grouped.
    let is_kept = results.read(app).is_kept;
    let shown_in = (!is_kept).then(|| results.clone()).or_else(|| results_for_next_search(app));
    let outcome = shown_in.ok_or_else(not_available).and_then(|set| {
        set.update(app, |this, context| this.set_results(found, context));
        show_window(app, &set, false)
    });
    if let Err(message) = outcome {
        StatusMessage::set(app, message);
    }
}

/// Returns why no more results can be kept.
fn too_many_kept() -> String {
    format!("The results of {MOST_KEPT_WINDOWS} windows are kept already. Close one of them, or give its results free.")
}

/// Returns the message for an application without a window for results.
pub(crate) fn not_available() -> String {
    "The Find Symbol Results window is not available.".to_owned()
}
