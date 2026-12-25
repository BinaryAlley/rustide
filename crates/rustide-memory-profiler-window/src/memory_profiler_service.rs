//! The [`MemoryProfilerService`] type and the registration of the feature (specs/debugger/memory-profiler.md).

use std::{
    cell::LazyCell,
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Context, Entity};
use rustide_user_interface::{DocumentEntry, DocumentWell, DocumentWellEvent, RegistrationError, StateRegistry};
use rustide_workspace::MemoryProfiler;
use serde_json::{Value, json};

use crate::{memory_analysis::MemoryAnalysis, profiler_commands::register_commands, profiler_document::ProfilerDocument};

/// The state of the document that the commands act on (MEMPROF-141).
const PROFILER_STATE: &str = "debug.memory-profiler";

/// Starts the profiler.
type StartProfiler = Box<dyn FnOnce() -> MemoryProfiler>;

/// The open documents of the Memory Profiler, and the one among them that the commands act on: the one that was in front last.
pub struct MemoryProfilerService {
    /// The profiler, which starts when it is needed first.
    profiler: LazyCell<MemoryProfiler, StartProfiler>,
    /// The documents of the main window.
    documents: Entity<DocumentWell>,
    /// What the open documents show, the one that was in front last at the end.
    analyses: Vec<Entity<MemoryAnalysis>>,
    /// The number of the document opened last.
    last_number: u64,
}

/// Adds the Memory Profiler to `app`: its commands with the row in the Debug menu, and its state. Its documents open in `documents`. `start` starts the
/// profiler when it is needed first, or when [`MemoryProfilerService::start`] is called.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_memory_profiler(
    app: &mut App,
    documents: &Entity<DocumentWell>,
    start: impl FnOnce() -> MemoryProfiler + 'static,
) -> Result<Entity<MemoryProfilerService>, RegistrationError> {
    let service = app.new(|context| MemoryProfilerService::new(documents.clone(), Box::new(start), context));
    register_commands(app, &service)?;
    let read = service.clone();
    StateRegistry::register(
        app,
        PROFILER_STATE,
        "The Memory Profiler, as its document that was in front last shows it: the identifier of the document, or null when none is open; the message in place of a session; the session; and the snapshots.",
        Rc::new(move |reader_app| read.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    Ok(service)
}

impl MemoryProfilerService {
    /// Creates the service, whose documents open in `documents` and whose profiler is started by `start`.
    fn new(documents: Entity<DocumentWell>, start: StartProfiler, context: &mut Context<'_, Self>) -> Self {
        context.subscribe(&documents, |this, _, event: &DocumentWellEvent, event_context| this.follow(event, event_context)).detach();
        Self { profiler: LazyCell::new(start), documents, analyses: Vec::new(), last_number: 0 }
    }

    /// Starts the profiler if it was not needed yet. That deletes what a Rustide that crashed has left (MEMPROF-100).
    pub fn start(&self) {
        LazyCell::force(&self.profiler);
    }

    /// Shows the Memory Profiler: the document that was in front last, or a new one when none is open.
    pub(crate) fn show(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let last = self.current().map(|analysis| analysis.read(context).path().to_path_buf());
        if let Some(path) = last {
            return self.documents.update(context, |well, well_context| well.activate(&path, well_context)).map_err(|error| error.to_string());
        }
        self.open_document(context);
        Ok(())
    }

    /// Returns what the commands act on, if a document is open.
    pub(crate) fn current(&self) -> Option<&Entity<MemoryAnalysis>> {
        self.analyses.last()
    }

    /// Opens a document without a session.
    fn open_document(&mut self, context: &mut Context<'_, Self>) {
        self.last_number = self.last_number.saturating_add(1);
        let path = PathBuf::from(format!("memory-profiler:{}", self.last_number));
        let analysis = context.new(|_| MemoryAnalysis::new(path));
        self.analyses.push(analysis.clone());
        let view = context.new(|view_context| ProfilerDocument::new(&analysis, view_context));
        let entry = DocumentEntry::new(&view, context);
        self.documents.update(context, |well, well_context| well.open(entry, well_context));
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
                    self.analyses.remove(place);
                    context.notify();
                }
            }
            DocumentWellEvent::ChangesDiscarded(_) => {}
        }
    }

    /// Returns the place of what the document `path` shows, if it is one of the Memory Profiler.
    fn place_of(&self, path: &Path, app: &App) -> Option<usize> {
        self.analyses.iter().position(|analysis| analysis.read(app).path() == path)
    }

    /// Returns what a person sees of the Memory Profiler (MEMPROF-141).
    fn state(&self, app: &App) -> Value {
        self.current().map_or_else(|| json!({ "document": null }), |analysis| analysis.read(app).state())
    }
}

impl fmt::Debug for MemoryProfilerService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("MemoryProfilerService").field("analyses", &self.analyses.len()).finish_non_exhaustive()
    }
}
