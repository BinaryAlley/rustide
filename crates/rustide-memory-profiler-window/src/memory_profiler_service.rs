//! The [`MemoryProfilerService`] type and the registration of the feature (specs/debugger/memory-profiler.md).

use std::{
    cell::LazyCell,
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, SystemTime},
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Task, WeakEntity};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_process_diagnostics::SessionClock;
use rustide_user_interface::{
    AgentConnections, AgentPermissions, CommandDispatcher, DebugService, DebuggedProgramEvent, DocumentEntry, DocumentWell, DocumentWellEvent, ExitWork,
    FileAccess, READ_PROGRAM_MEMORY, READ_PROGRAM_OUTPUT, RegistrationError, SettingsRegistry, SolutionService, StatePart, StateRegistry, StatusMessage,
    open_at_name, register_exit_work, tool_window_tabs_state,
};
use rustide_workspace::{MemoryProfiler, MemorySessionError, ProfiledProgram, StoredSnapshot, shown_program_name};
use serde_json::{Value, json};

use crate::{
    allocation_commands::register_allocation_commands,
    condition_commands::register_condition_commands,
    following_setting::register_following_setting,
    graph_commands::register_graph_commands,
    memory_analysis::{MemoryAnalysis, TakeSnapshot},
    object_state::values_state,
    profiled_session::{SessionOrigin, sentence},
    profiler_columns::register_profiler_columns,
    profiler_commands::{NOT_OPEN, register_commands},
    profiler_document::{ProfilerDocument, view_tabs},
    recording_setting::register_recording_setting,
    shown_table::ShownTable,
    snapshot_commands::register_snapshot_commands,
    snapshot_files::{kept_name, register_snapshot_files},
    source_search::{FoundDeclaration, RunningSearch, SourceSearch, WantedType},
    storage_settings::{apply_storage, register_storage_settings},
};

/// The state of the document that the commands act on (MEMPROF-141).
const PROFILER_STATE: &str = "debug.memory-profiler";
/// The state with the rows of its table (MEMPROF-141).
const ROWS_STATE: &str = "memory-profiler.rows";
/// The state with the texts and values of the open object (MEMPROF-084, MEMPROF-144).
const VALUES_STATE: &str = "memory-profiler.values";

/// The state with the graph of the memory over the time (MEMPROF-141).
const GRAPH_STATE: &str = "memory-profiler.graph";

/// The state with the allocations of the session (MEMPROF-141).
const ALLOCATIONS_STATE: &str = "memory-profiler.allocations";

/// Why there is no snapshot of the debugged program: there is none.
const NOT_DEBUGGED: &str = "No program is being debugged.";

/// Why there is no snapshot of the debugged program: the debugger has not told its process.
const NOT_STARTED: &str = "The program that is debugged does not run yet. A snapshot can be taken as soon as it does.";

/// How long it takes until the documents show again how far the work on a snapshot is.
const PROGRESS_PAUSE: Duration = Duration::from_millis(100);

/// How long Rustide waits for a canceled snapshot when it exits. It takes the runtime and the operating system a moment to let go of the file (MEMPROF-100).
const EXIT_PATIENCE: Duration = Duration::from_secs(2);

/// Starts the profiler.
type StartProfiler = Box<dyn FnOnce() -> MemoryProfiler>;

/// The open documents of the Memory Profiler, and the one among them that the commands act on: the one that was in front last.
pub struct MemoryProfilerService {
    /// The profiler, which starts when it is needed first.
    profiler: LazyCell<MemoryProfiler, StartProfiler>,
    /// The solution in which the declarations of types are looked for.
    solution: Entity<SolutionService>,
    /// The documents of the main window.
    documents: Entity<DocumentWell>,
    /// What the open documents show, the one that was in front last at the end.
    analyses: Vec<Entity<MemoryAnalysis>>,
    /// The number of the document opened last.
    last_number: u64,
    /// The program that is debugged.
    debugged: Option<DebuggedProgram>,
    /// The task that shows again and again how far the work on a snapshot is, while there is any.
    following: Option<Task<()>>,
    /// The look for the declaration of a type that is under way.
    source_search: Option<RunningSearch>,
}

/// The program of the debugging session (MEMPROF-010).
#[derive(Debug)]
struct DebuggedProgram {
    /// The time that it runs, which stands still while it is paused.
    clock: SessionClock,
    /// The number of its process, once the debugger has told it.
    process_id: Option<u32>,
    /// What the document shows that is about it, as long as one is open.
    analysis: Option<Entity<MemoryAnalysis>>,
}

/// Adds the Memory Profiler to `app`: its commands with the row in the Debug menu, and its states. Its documents open in `documents`, and it goes to the types
/// that `solution` declares. `start` starts the profiler when it is needed first, or when [`MemoryProfilerService::start`] is called.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_memory_profiler(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
    start: impl FnOnce() -> MemoryProfiler + 'static,
) -> Result<Entity<MemoryProfilerService>, RegistrationError> {
    let service = app.new(|context| MemoryProfilerService::new(solution.clone(), documents.clone(), Box::new(start), context));
    register_commands(app, &service)?;
    register_snapshot_commands(app, &service)?;
    register_graph_commands(app, &service)?;
    register_allocation_commands(app, &service)?;
    register_condition_commands(app, &service)?;
    register_profiler_columns(app)?;
    register_storage_settings(app)?;
    register_following_setting(app)?;
    register_recording_setting(app)?;
    register_snapshot_files(app, &service)?;
    AgentPermissions::need_for_reading(app, &READ_PROGRAM_OUTPUT);
    AgentPermissions::need_for_reading(app, &READ_PROGRAM_MEMORY);
    let read = service.clone();
    StateRegistry::register(
        app,
        PROFILER_STATE,
        "The Memory Profiler, as its document that was in front last shows it: the identifier of the document, or null when none is open; the message in place of a session; the list of running programs while there is no session, whose rows are in memory-profiler.rows, and the snapshots kept from earlier sessions, each with the name by which memory-profiler.open-kept opens it and when it was taken, in seconds since 1970; the session with its program and whether that can still be asked; whether a snapshot can be taken now and why not; the snapshots with their sizes, how far the work on each is, why one has failed, and whether it is kept in a file and why that has failed; the two chosen snapshots with their bars, whose pieces are what survived, is new and is dead, or all objects with a line that says why that is not known; the comparison, with whether it is one object by object and why not, and then how many bytes have survived, are new and are dead; the trail of what was opened from what, with the number by which the commands know each block, its size, and which is the present one, none of them while the page of the session is shown; which view is shown, of what, and which others there are; whether objects are being looked for that will be opened then, and why none were; the open menu; in the overview what is largest, what waits for a finalizer and how full each part of the heap is; which path to a root is shown and how many there are; its table with the filter, whether that is a regular expression and looks through the texts of strings, both null where that is not possible, the columns in the order shown and how wide each is in pixels, with null for the one that takes the rest, what it is sorted by and the text in place of rows; and, while that is the view, what holds an object: whether that is known, the stretch that all paths share and the ways to the roots with the numbers of their objects and of those that the drawing leaves out, and the selected object.",
        Rc::new(move |reader_app| read.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let listed = service.clone();
    StateRegistry::register_long(
        app,
        ROWS_STATE,
        "The rows of the table that the Memory Profiler shows, in the order and with the filter that the user chose: programs, types, objects, comparison, generations, refers-to, referred-to-by, paths or merged-paths. In a tree a row has its level and whether it is open, or null when nothing is below it. Each row has the name by which the commands call it and a value for each column; a number that is not known yet is null. In a snapshot with contents a string has the beginning of its text too. An agent that may not read texts is told so in the field texts, and in place of the rows when their filter has looked through texts. In the view what-holds-it the rows are the paths that hold the object: first the stretch shared by all, from the object itself on, each held by the next; then each way from the end of that stretch, with its root in the last row.",
        Rc::new(move |reader_app, part| listed.read(reader_app).rows_state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let drawn = service.clone();
    StateRegistry::register_long(
        app,
        GRAPH_STATE,
        "The memory of the profiled program over the time, as the page of the session shows it, or null without a session. Times are in milliseconds since the session began and sizes in bytes. It has the message in place of the graph or about what is missing in it, why the last request to the program failed, whether the program can be asked to collect its garbage and be ended and why not, the condition on which snapshots are taken with how many it has taken, the dialog for one while it is open, the stretch in view, the last time of which anything is known, whether more is to come, whether the graph follows that or shows the whole time, whether unmanaged memory is shown, the present sizes and those at the pointer, how many collections there were and those in view with when each began and how many milliseconds it took, what stands out with its stretch, and the snapshots in view. The rows are the points of the graph as it is drawn, so no more than twice as many as it has columns of pixels, each with the size of every area.",
        Rc::new(move |reader_app, part| drawn.read(reader_app).graph_state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    register_values_state(app, &service)?;
    register_allocations_state(app, &service)?;
    let ending = service.clone();
    let finish = Rc::new(move |exiting_app: &mut App| ending.update(exiting_app, MemoryProfilerService::finish_work));
    register_exit_work(app, ExitWork { name: "Memory Profiler", limit: EXIT_PATIENCE, finish })?;
    Ok(service)
}

impl MemoryProfilerService {
    /// Creates the service, whose documents open in `documents` beside those of `solution` and whose profiler is started by `start`.
    fn new(solution: Entity<SolutionService>, documents: Entity<DocumentWell>, start: StartProfiler, context: &mut Context<'_, Self>) -> Self {
        context.subscribe(&documents, |this, _, event: &DocumentWellEvent, event_context| this.follow(event, event_context)).detach();
        let debugger = DebugService::global(context);
        context.subscribe(&debugger, |this, _, event: &DebuggedProgramEvent, event_context| this.follow_debugger(event, event_context)).detach();
        Self { profiler: LazyCell::new(start), solution, documents, analyses: Vec::new(), last_number: 0, debugged: None, following: None, source_search: None }
    }

    /// Starts the profiler if it was not needed yet. That deletes what a Rustide that crashed has left (MEMPROF-100), and kept snapshots that are too old or
    /// too many (MEMPROF-101).
    pub fn start(&self, context: &mut Context<'_, Self>) {
        let profiler = LazyCell::force(&self.profiler).clone();
        // The limits of the user are in the settings file. Going by the defaults could delete what the user wants to keep.
        let loaded = SettingsRegistry::loaded(context);
        context
            .spawn(async move |_, task_context| {
                loaded.await;
                let cleaned = profiler.clone();
                task_context.update(|app| apply_storage(&profiler, app));
                task_context.background_executor().spawn(async move { cleaned.clean_storage() }).await;
            })
            .detach();
    }

    /// Cancels the work on every snapshot because Rustide exits, and returns what is ready once its file is gone (MEMPROF-100, EXITING-010).
    fn finish_work(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        // Only a document takes snapshots, so without any the profiler does not have to start for this.
        if self.last_number == 0 || !self.profiler.is_busy() {
            return Task::ready(Ok(()));
        }
        for analysis in &self.analyses {
            analysis.update(context, MemoryAnalysis::cancel_work);
        }
        let profiler = self.profiler.clone();
        context.background_spawn(async move {
            // It waits here and not for a timer, because timers may not go on any more when the operating system ends Rustide.
            if profiler.wait_until_idle(EXIT_PATIENCE) { Ok(()) } else { Err("a heap snapshot was not canceled in time".to_owned()) }
        })
    }

    /// Shows the Memory Profiler (MEMPROF-004, MEMPROF-010): the document of the program that is debugged. When there is none, or it is in front already, that
    /// is the document without a session, in which the user chooses a program. Its list is made anew.
    pub(crate) fn show(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let front = self.documents.read(context).active().map(|entry| entry.path().to_path_buf());
        if let Some(debugged) = self.debugged_analysis(context).filter(|analysis| front.as_deref() != Some(analysis.read(context).path())) {
            return self.bring_to_front(&debugged, context);
        }
        let Some(analysis) = self.without_session(context) else {
            self.open_document(context);
            return Ok(());
        };
        analysis.update(context, MemoryAnalysis::list_programs);
        self.bring_to_front(&analysis, context)
    }

    /// Returns what the document of the debugged program shows, which is opened if it is not yet, or `None` while no process is debugged.
    fn debugged_analysis(&mut self, context: &mut Context<'_, Self>) -> Option<Entity<MemoryAnalysis>> {
        let debugged = self.debugged.as_ref()?;
        let process_id = debugged.process_id?;
        if let Some(open) = &debugged.analysis {
            return Some(open.clone());
        }
        let name = DebugService::global(context).read(context).program_name().map(shown_program_name);
        // The debugger holds the process, so its number cannot go to another one.
        let program = ProfiledProgram { process_id, name: name.unwrap_or_else(|| format!("Process {process_id}")), start: None };
        let analysis = self.without_session(context).unwrap_or_else(|| self.open_document(context));
        self.debug_in(&analysis, program, context);
        Some(analysis)
    }

    /// Takes a snapshot of the program that is debugged by `work` and puts its document in front, which is opened if it is not yet (DIAGTOOLS-081,
    /// MEMPROF-004).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible now. No document opens then.
    pub(crate) fn take_snapshot_of_debugged(&mut self, work: TakeSnapshot, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_take_of_debugged(context)?;
        let analysis = self.debugged_analysis(context).ok_or(NOT_DEBUGGED)?;
        analysis.update(context, work)?;
        self.bring_to_front(&analysis, context)
    }

    /// Checks that a snapshot of the program that is debugged can be taken now, whether its document is open or not.
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_can_take_of_debugged(&self, app: &App) -> Result<(), String> {
        let debugged = self.debugged.as_ref().ok_or(NOT_DEBUGGED)?;
        if debugged.process_id.is_none() {
            return Err(NOT_STARTED.to_owned());
        }
        if let Some(open) = &debugged.analysis {
            return open.read(app).check_can_take();
        }
        if !debugged.clock.is_running() {
            return Err(sentence(&MemorySessionError::ProgramPaused));
        }
        if self.profiler.is_busy() { Err(sentence(&MemorySessionError::Busy)) } else { Ok(()) }
    }

    /// Begins the session of the debugged `program` in `analysis`.
    fn debug_in(&mut self, analysis: &Entity<MemoryAnalysis>, program: ProfiledProgram, context: &mut Context<'_, Self>) {
        let Some(debugged) = &mut self.debugged else { return };
        debugged.analysis = Some(analysis.clone());
        let clock = debugged.clock.clone();
        analysis.update(context, |this, analysis_context| this.begin_session(program, SessionOrigin::Debugged, &clock, analysis_context));
    }

    /// Begins a session with the listed program of the process `process_id`, or with the selected one, in the document that lists it (MEMPROF-011). The program
    /// that is debugged has one document, which is put in front when it is open already (MEMPROF-010).
    ///
    /// # Errors
    ///
    /// Returns why there is no such program.
    pub(crate) fn attach(&mut self, process_id: Option<u32>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let analysis = self.without_session(context).ok_or("The list of the running programs is not open.")?;
        let program = analysis.read(context).chosen_program(process_id)?;
        if let Some(debugged) = self.debugged.as_ref().filter(|debugged| debugged.process_id == Some(program.process_id)) {
            if let Some(open) = debugged.analysis.clone() {
                return self.bring_to_front(&open, context);
            }
            self.debug_in(&analysis, program, context);
        } else {
            analysis.update(context, |this, analysis_context| this.begin_session(program, SessionOrigin::Attached, &SessionClock::start(), analysis_context));
        }
        self.bring_to_front(&analysis, context)
    }

    /// Returns what the commands act on, if a document is open.
    pub(crate) fn current(&self) -> Option<&Entity<MemoryAnalysis>> {
        self.analyses.last()
    }

    /// Returns what the document without a session shows that was in front last, if there is one.
    fn without_session(&self, app: &App) -> Option<Entity<MemoryAnalysis>> {
        self.analyses.iter().rev().find(|analysis| analysis.read(app).programs().is_some()).cloned()
    }

    /// Opens a document without a session.
    fn open_document(&mut self, context: &mut Context<'_, Self>) -> Entity<MemoryAnalysis> {
        let path = PathBuf::from(format!("memory-profiler:{}", self.last_number.saturating_add(1)));
        let (analysis, entry) = self.create_document(path, context);
        self.show_document(entry, context);
        analysis
    }

    /// Opens `entry` in the main window.
    pub(crate) fn show_document(&self, entry: DocumentEntry, context: &mut Context<'_, Self>) {
        self.documents.update(context, |well, well_context| well.open(entry, well_context));
    }

    /// Creates the document for the snapshot in the file at `path`, which `access` has to allow, and begins to read it (MEMPROF-102).
    pub(crate) fn file_document(
        &mut self,
        path: PathBuf,
        access: Option<FileAccess>,
        context: &mut Context<'_, Self>,
    ) -> (Entity<MemoryAnalysis>, DocumentEntry) {
        let (analysis, entry) = self.create_document(path.clone(), context);
        analysis.update(context, |this, analysis_context| this.read_file(path, access, analysis_context));
        (analysis, entry)
    }

    /// Returns what the open document `path` shows, if it is one of the Memory Profiler.
    pub(crate) fn analysis_at(&self, path: &Path, app: &App) -> Option<Entity<MemoryAnalysis>> {
        self.analyses.get(self.place_of(path, app)?).cloned()
    }

    /// Creates the document `path` without a session.
    fn create_document(&mut self, path: PathBuf, context: &mut Context<'_, Self>) -> (Entity<MemoryAnalysis>, DocumentEntry) {
        self.last_number = self.last_number.saturating_add(1);
        let profiler = LazyCell::force(&self.profiler).clone();
        apply_storage(&profiler, context);
        let analysis = context.new(|analysis_context| MemoryAnalysis::new(path, profiler, analysis_context));
        context.observe(&analysis, |this, _, observer_context| this.follow_work(observer_context)).detach();
        self.analyses.push(analysis.clone());
        let view = context.new(|view_context| ProfilerDocument::new(&analysis, view_context));
        let entry = DocumentEntry::new(&view, context);
        (analysis, entry)
    }

    /// Puts the document that shows `analysis` in front.
    pub(crate) fn bring_to_front(&self, analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let path = analysis.read(context).path().to_path_buf();
        self.documents.update(context, |well, well_context| well.activate(&path, well_context)).map_err(|error| error.to_string())
    }

    /// Returns whether the selected row is a type or a method for whose declaration can be looked now.
    pub(crate) fn can_go_to_source(&self, app: &App) -> bool {
        self.solution.read(app).tree().is_some() && self.current().is_some_and(|analysis| analysis.read(app).source_in_row(None, app).is_ok())
    }

    /// Looks in the background for the declaration of the type or the method in the row `row` or in the selected one, and opens it on behalf of whoever is
    /// behind this now (MEMPROF-052, MEMPROF-093). What comes of it is said in the status bar, unless it is just the declaration.
    ///
    /// # Errors
    ///
    /// Returns at once that there is no type there, or that no solution is open.
    pub(crate) fn go_to_source(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let wanted = self.current().ok_or(NOT_OPEN)?.read(context).source_in_row(row, context)?;
        let tree = self.solution.read(context).tree().ok_or("No solution is open, so there is no source code to go to.")?;
        let search = SourceSearch::new(WantedType::of(&wanted.kind), tree, &self.documents, context).for_member(wanted.member);
        let (canceling, origin, documents) = (search.canceling(), CommandDispatcher::origin(context), self.documents.clone());
        let searching = context.background_spawn(async move { search.run() });
        let task = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let found = searching.await;
            task_context.update(|app| {
                show_declaration(&wanted.shown, &found, origin, &documents, app);
                // This ends the task, which has nothing left to do.
                if service.update(app, |this, _| this.source_search = None).is_err() {
                    tracing::debug!("the Memory Profiler is gone");
                }
            });
        });
        self.source_search = Some(RunningSearch::new(canceling, task));
        Ok(())
    }

    /// Lets the documents show how far the work on a snapshot is, from its beginning until it has ended, and whether another can be taken, which depends on
    /// the work in all of them (MEMPROF-034, MEMPROF-039). The profiler tells of its results, but not of each step on the way.
    fn follow_work(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        if self.following.is_some() || !self.profiler.is_busy() {
            return;
        }
        self.following = Some(context.spawn(async move |service, task_context| {
            loop {
                task_context.background_executor().timer(PROGRESS_PAUSE).await;
                let is_busy = service.update(task_context, |this, step_context| {
                    let is_busy = this.profiler.is_busy();
                    if !is_busy {
                        this.following = None;
                    }
                    for analysis in &this.analyses {
                        analysis.update(step_context, |_, analysis_context| analysis_context.notify());
                    }
                    is_busy
                });
                if !is_busy.unwrap_or_default() {
                    break;
                }
            }
        }));
    }

    /// Follows what the debugger does with its program.
    fn follow_debugger(&mut self, event: &DebuggedProgramEvent, context: &mut Context<'_, Self>) {
        match event {
            DebuggedProgramEvent::SessionBegan => {
                let clock = SessionClock::start();
                clock.pause();
                self.debugged = Some(DebuggedProgram { clock, process_id: None, analysis: None });
            }
            DebuggedProgramEvent::ProcessKnown { process_id } => {
                if let Some(debugged) = &mut self.debugged {
                    debugged.process_id = Some(*process_id);
                }
            }
            DebuggedProgramEvent::Ran { .. } => {
                if let Some(debugged) = &self.debugged {
                    debugged.clock.resume();
                }
            }
            DebuggedProgramEvent::Paused { .. } => {
                if let Some(debugged) = &self.debugged {
                    debugged.clock.pause();
                }
            }
            DebuggedProgramEvent::Wrote { .. } => return,
            DebuggedProgramEvent::SessionEnded => {
                if let Some(analysis) = self.debugged.take().and_then(|debugged| debugged.analysis) {
                    analysis.update(context, MemoryAnalysis::end_program);
                }
            }
        }
        if let Some(analysis) = self.debugged.as_ref().and_then(|debugged| debugged.analysis.as_ref()) {
            analysis.update(context, |_, analysis_context| analysis_context.notify());
        }
    }

    /// Follows which document is in front, and forgets what a closed one has shown.
    fn follow(&mut self, event: &DocumentWellEvent, context: &mut Context<'_, Self>) {
        match event {
            DocumentWellEvent::Activated(path) => {
                if let Some(place) = self.place_of(path, context) {
                    let analysis = self.analyses.remove(place);
                    self.analyses.push(analysis);
                    context.notify();
                }
            }
            DocumentWellEvent::Closed(path) => {
                if let Some(place) = self.place_of(path, context) {
                    let closed = self.analyses.remove(place);
                    if let Some(debugged) = self.debugged.as_mut().filter(|debugged| debugged.analysis.as_ref() == Some(&closed)) {
                        debugged.analysis = None;
                    }
                    self.source_search = None;
                    context.notify();
                }
            }
            // A document of the Memory Profiler has no text, so it never becomes that of a file.
            DocumentWellEvent::ChangesDiscarded(_) | DocumentWellEvent::ChangedOnDisk(_) | DocumentWellEvent::PathChanged { .. } => {}
        }
    }

    /// Returns the place of what the document `path` shows, if it is one of the Memory Profiler.
    fn place_of(&self, path: &Path, app: &App) -> Option<usize> {
        self.analyses.iter().position(|analysis| analysis.read(app).path() == path)
    }

    /// Returns what a person sees of the Memory Profiler (MEMPROF-141). An agent that may not read it gets the same whatever there is (MEMPROF-143).
    fn state(&self, app: &App) -> Value {
        if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
            return json!({ "withheld": withheld });
        }
        let Some(analysis) = self.current() else { return json!({ "document": null }) };
        let analysis = analysis.read(app);
        let mut state = analysis.state();
        if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_MEMORY) {
            // What was found in the texts and values has some of them in it (MEMPROF-144).
            if let Some(contents) = state.pointer_mut("/overview/contents") {
                *contents = json!({ "withheld": withheld });
            }
            // Whether a filter has found anything in the texts tells of them too.
            let is_telling = analysis.table().is_some_and(ShownTable::tells_texts);
            if let Some(message) = state.pointer_mut("/table/message").filter(|_| is_telling) {
                *message = withheld.into();
            }
        }
        let well = self.documents.read(app);
        let view =
            well.documents().iter().find(|entry| entry.path() == analysis.path()).and_then(|entry| entry.view().clone().downcast::<ProfilerDocument>().ok());
        if let (Some(Value::Object(table)), Some(document)) = (state.get_mut("table"), view) {
            table.extend(document.read(app).columns_state(app));
        }
        if let Value::Object(fields) = &mut state {
            fields.insert("views".to_owned(), tool_window_tabs_state(&view_tabs(analysis), app));
            if analysis.programs().is_some() {
                fields.insert("kept".to_owned(), analysis.kept.iter().map(kept_state).collect());
            }
            if let Some(text) = &analysis.file_text {
                fields.insert("message".to_owned(), text.as_str().into());
            }
        }
        state
    }

    /// Returns `part` of the rows of its table (MEMPROF-141), or for an agent that may not read them what [`Self::state`] returns then.
    fn rows_state(&self, part: StatePart, app: &App) -> Value {
        if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
            return json!({ "withheld": withheld });
        }
        let withheld = AgentPermissions::check_reading(app, &READ_PROGRAM_MEMORY).err();
        self.current().map_or(Value::Null, |analysis| analysis.read(app).rows_state(part, withheld.as_deref()))
    }

    /// Returns the graph with `part` of its points (MEMPROF-141), or for an agent that may not read it what [`Self::state`] returns then.
    fn graph_state(&self, part: StatePart, app: &App) -> Value {
        if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
            return json!({ "withheld": withheld });
        }
        self.current().map_or(Value::Null, |analysis| analysis.read(app).graph_state(part))
    }

    /// Returns the allocations with `part` of their rows (MEMPROF-141), or for an agent that may not read them what [`Self::state`] returns then.
    fn allocations_state(&self, part: StatePart, app: &App) -> Value {
        if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
            return json!({ "withheld": withheld });
        }
        self.current().map_or(Value::Null, |analysis| analysis.read(app).allocations_state(part))
    }

    /// Returns `part` of the texts and values of the open object. An agent needs both permissions, because they tell the types too (MEMPROF-143, MEMPROF-144),
    /// and without them gets the same whatever is open.
    fn values_state(&self, part: StatePart, app: &App) -> Value {
        let checked = [&READ_PROGRAM_OUTPUT, &READ_PROGRAM_MEMORY].into_iter().try_for_each(|permission| AgentPermissions::check_reading(app, permission));
        if let Err(withheld) = checked {
            return json!({ "withheld": withheld });
        }
        let object = self.current().and_then(|analysis| analysis.read(app).object());
        object.map_or(Value::Null, |shown| values_state(shown, part))
    }
}

/// Registers the state with the texts and values of the open object, which acts on `service`.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when it is registered already.
fn register_values_state(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), RegistrationError> {
    let read = service.clone();
    StateRegistry::register_long(
        app,
        VALUES_STATE,
        "The texts and values of the object that the Memory Profiler has open, as they were at the moment of the snapshot, or null when no object is open: its address; whether the snapshot has values, which only one with contents has; whether they are the fields of an object, the elements of an array or the text of a string; how many fields, elements or characters there are, and from which on they are told. A field has its name, what its value is, and the value; a reference has the address and the type of its object, with the first 1,000 characters when that is a string. A start and a count choose the fields, the elements or the characters.",
        Rc::new(move |reader_app, part| read.read(reader_app).values_state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Registers the state with the allocations, which acts on `service`.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when it is registered already.
fn register_allocations_state(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), RegistrationError> {
    let read = service.clone();
    StateRegistry::register_long(
        app,
        ALLOCATIONS_STATE,
        "What the profiled program has allocated, from samples, or null without a session. Times are in milliseconds since the session began. It has whether the allocations are recorded, in which stretches they were, how many samples there are, how many events are missing at least, the limit that was reached and why recording or naming methods has ended; whether recording can be started and stopped now and why not; and the question of memory-profiler.show-allocations and memory-profiler.show-allocations-by, or null: its stretch and how much of that was recorded, the view, what it is about, the parts that were taken out, whether the answer is working, finished or failed, how far it is, and the total. Every number of bytes is an estimate with the number of its samples, and rough when these are fewer than 10. The rows are those of the answer, the largest first: row is the name by which the commands call it. In a view of calls a row has the total and its own bytes, and firstBelow and countBelow say which rows are directly below it, counted from 0; the rows without one above them come first.",
        Rc::new(move |reader_app, part| read.read(reader_app).allocations_state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Returns the kept snapshot `stored` as state (MEMPROF-101).
fn kept_state(stored: &StoredSnapshot) -> Value {
    let seconds = stored.taken_at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
    json!({ "kept": kept_name(stored), "name": stored.name, "program": stored.program, "takenAt": seconds, "bytes": stored.bytes })
}

/// Opens the first of the declarations `found` of the type or method `name` in `documents` on behalf of `origin`, and says in the status bar when there are
/// more or none. That names a type of the program, so it is kept from agents as the snapshot is (MEMPROF-143).
fn show_declaration(name: &str, found: &[FoundDeclaration], origin: CommandOrigin, documents: &Entity<DocumentWell>, app: &mut App) {
    let say = |text: String, status_app: &mut App| StatusMessage::set_guarded(status_app, Guarded::new(text, Some(&READ_PROGRAM_OUTPUT)));
    if AgentConnections::has_ended(app, origin) {
        return;
    }
    let Some(first) = found.first() else {
        say(format!("The open solution has no declaration of {name}."), app);
        return;
    };
    let opened = CommandDispatcher::run_for(app, origin, |origin_app| {
        let place = first.place_now(documents, origin_app).ok_or("The declaration went away while it was looked up.")?;
        open_at_name(documents, &first.path, place, origin_app)
    });
    match opened {
        Ok(()) if found.len() > 1 => say(format!("{name} has {} declarations. This is the first.", found.len()), app),
        Ok(()) => {}
        Err(message) => say(message, app),
    }
}

impl fmt::Debug for MemoryProfilerService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("MemoryProfilerService").field("analyses", &self.analyses.len()).finish_non_exhaustive()
    }
}
