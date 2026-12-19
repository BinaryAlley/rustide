//! [`GitShell`]: a solution, documents and the Git service, without windows, for the tests of [`GitService`].

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render, SharedString, Task, TestAppContext, Window, div};
use rustide_commands::{CommandArguments, CommandError, CommandId, CommandOutcome};
use rustide_git::{
    GitService, GitServiceOptions, RepositoryReader, RepositoryReading, RepositorySnapshot,
    fixtures::{FakeRead, FakeRepositoryReader},
};
use rustide_platform::{FolderChangeReporter, FolderWatch, FolderWatchEvents};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, DocumentView, DocumentWell, SolutionService, StatePart, StateRegistry, StatusMessage};
use rustide_workspace::{HostLaunchOptions, SolutionFile, SolutionLoad, SolutionLoadEvent};
use serde_json::Value;

/// The pause after the last change until the state is read, and a little more (GITBASE-013).
pub(crate) const PAUSE: Duration = Duration::from_millis(600);

/// A part of the pause that is too short for a read to start, though two of them are not.
pub(crate) const PART_OF_PAUSE: Duration = Duration::from_millis(400);

/// A document whose dirty flag a test sets. It shows nothing.
pub(crate) struct FakeDocumentView {
    /// The document's file.
    path: PathBuf,
    /// Whether it has unsaved changes.
    is_dirty: bool,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl FakeDocumentView {
    /// Sets whether the document has unsaved changes and tells everyone who observes it, as typing and saving do.
    pub(crate) fn set_dirty(&mut self, is_dirty: bool, context: &mut Context<'_, Self>) {
        self.is_dirty = is_dirty;
        context.notify();
    }
}

impl Focusable for FakeDocumentView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FakeDocumentView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

impl DocumentView for FakeDocumentView {
    fn title(&self) -> SharedString {
        "document".into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        self.is_dirty
    }

    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        self.set_dirty(false, context);
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }
}

/// The parts of Rustide that the Git service works with. The reads are the test's to answer, unless it brings a reader of its own, and time passes only when
/// the test says so.
pub(crate) struct GitShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// The service. A test that takes it drops it.
    pub(crate) service: Option<Entity<GitService>>,
    /// The reads that were started.
    pub(crate) reader: FakeRepositoryReader,
    /// Reports changes as if they came from the operating system.
    pub(crate) changes: FolderChangeReporter,
}

impl GitShell {
    /// Creates the shell with no solution open.
    ///
    /// # Errors
    ///
    /// Returns why the service could not be created.
    pub(crate) fn new() -> Result<Self, CommandError> {
        let reader = FakeRepositoryReader::default();
        let (watch, events, changes) = FolderWatch::with_reporter();
        Self::with_options(Arc::new(reader.clone()), reader, (watch, events), changes)
    }

    /// Creates the shell with no solution open, whose service reads with `used_reader` and follows folders with `used_watch`.
    ///
    /// # Errors
    ///
    /// Returns why the service could not be created.
    pub(crate) fn with_reader_and_watch(used_reader: Arc<dyn RepositoryReader>, used_watch: (FolderWatch, FolderWatchEvents)) -> Result<Self, CommandError> {
        let (_, _, changes) = FolderWatch::with_reporter();
        Self::with_options(used_reader, FakeRepositoryReader::default(), used_watch, changes)
    }

    /// Creates the shell from its parts.
    fn with_options(
        used_reader: Arc<dyn RepositoryReader>,
        reader: FakeRepositoryReader,
        (watch, events): (FolderWatch, FolderWatchEvents),
        changes: FolderChangeReporter,
    ) -> Result<Self, CommandError> {
        let context = TestAppContext::single();
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, service) = context.update(|app| {
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(host));
            let documents = app.new(|_| DocumentWell::new());
            let options = GitServiceOptions::new(used_reader).with_folder_watch(watch, events);
            let service = GitService::create(options, &solution, &documents, app)?;
            Ok((solution, documents, service))
        })?;
        context.run_until_parked();
        Ok(Self { context, solution, documents, service: Some(service), reader, changes })
    }

    /// Creates the shell with the solution `Shop` open, whose repository was read once and is in the state `snapshot`.
    ///
    /// # Errors
    ///
    /// Returns why the service could not be created, or that it did not read.
    pub(crate) fn with_snapshot(snapshot: &RepositorySnapshot) -> Result<Self, String> {
        let mut shell = Self::new().map_err(|error| error.to_string())?;
        shell.open_solution(&snapshot.top_folder);
        shell.answer_next(RepositoryReading::Ready(Box::new(snapshot.clone())))?;
        Ok(shell)
    }

    /// Opens an empty solution named `Shop` in `folder`. Nothing is read from disk for it.
    pub(crate) fn open_solution(&mut self, folder: &Path) {
        let (sender, events) = async_channel::unbounded();
        let opened = SolutionFile::parse(&folder.join("Shop.slnx"), "<Solution />").map_or_else(SolutionLoadEvent::Failed, SolutionLoadEvent::SolutionRead);
        for event in [opened, SolutionLoadEvent::Finished] {
            let _is_sent = sender.try_send(event).is_ok();
        }
        self.solution.update(&mut self.context, |service, service_context| service.open_load(SolutionLoad::with_events(events), service_context));
        self.context.run_until_parked();
    }

    /// Closes the open solution.
    pub(crate) fn close_solution(&mut self) {
        self.solution.update(&mut self.context, SolutionService::close);
        self.context.run_until_parked();
    }

    /// Opens a document for `path` without unsaved changes.
    pub(crate) fn open_document(&mut self, path: &Path) -> Entity<FakeDocumentView> {
        let view = self.context.new(|view_context| FakeDocumentView { path: path.to_owned(), is_dirty: false, focus_handle: view_context.focus_handle() });
        let entry = self.context.read(|app| DocumentEntry::new(&view, app));
        self.documents.update(&mut self.context, |documents, documents_context| documents.open(entry, documents_context));
        self.context.run_until_parked();
        view
    }

    /// Answers the next read that was started with `reading`.
    ///
    /// # Errors
    ///
    /// Returns that no read was started, or that nobody wants its result.
    pub(crate) fn answer_next(&self, reading: RepositoryReading) -> Result<(), String> {
        let is_wanted = self.next_read().ok_or("no read was started")?.answer(reading);
        self.context.run_until_parked();
        if is_wanted { Ok(()) } else { Err("nobody wants the result".to_owned()) }
    }

    /// Returns the next read that was started, if any.
    pub(crate) fn next_read(&self) -> Option<FakeRead> {
        self.context.run_until_parked();
        self.reader.next_read()
    }

    /// Lets `duration` pass and everything happen that is due by then.
    pub(crate) fn pass(&self, duration: Duration) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(duration);
        self.context.run_until_parked();
    }

    /// Waits, for as long as the installed Git takes, until no read runs.
    pub(crate) fn finish_reading(&mut self) {
        self.context.executor().allow_parking();
        loop {
            let (sender, changed) = async_channel::bounded(1);
            let _subscription = self.service.as_ref().map(|service| {
                self.context.update(|app| {
                    app.observe(service, move |_, _| {
                        let _is_first = sender.try_send(()).is_ok();
                    })
                })
            });
            self.context.run_until_parked();
            if self.repository().get("isReading") != Some(&Value::Bool(true)) {
                break;
            }
            let _is_notified = self.context.foreground_executor().block_test(changed.recv()).is_ok();
        }
    }

    /// Runs `git.refresh`.
    pub(crate) fn refresh(&mut self) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new("git.refresh"), &CommandArguments::default(), app));
        self.context.run_until_parked();
        outcome
    }

    /// Tells the service that Rustide's window became active.
    pub(crate) fn activate_window(&mut self) {
        if let Some(service) = &self.service {
            service.update(&mut self.context, GitService::window_activated);
        }
        self.context.run_until_parked();
    }

    /// Returns the state `git.repository`.
    pub(crate) fn repository(&self) -> Value {
        self.context.read(|app| StateRegistry::read(app, "git.repository")).unwrap_or_default()
    }

    /// Returns the part of the state `git.changed-files` that begins at `start` and has up to `count` files.
    pub(crate) fn changed_files(&self, start: usize, count: usize) -> Value {
        self.context.read(|app| StateRegistry::read_part(app, "git.changed-files", StatePart::new(Some(start), Some(count)))).unwrap_or_default()
    }
}

/// Returns the field of `state` at `pointer`, such as `/fileCounts/staged`. A field that is missing is not the same as one that is null.
pub(crate) fn field(state: &Value, pointer: &str) -> Option<Value> {
    state.pointer(pointer).cloned()
}
