//! [`GitShell`]: a solution, documents and the Git service, without windows, for the tests of [`GitService`].

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render, SharedString, Task, TestAppContext, Window, div};
use rustide_commands::{CommandArguments, CommandError, CommandId, CommandOutcome};
use rustide_git::{
    AuthorImageDownloader, ChangeKind, ChangeSection, ChangedFile, GitProgram, GitService, GitServiceOptions, OperationOutcome, OperationRunner,
    RepositoryPath, RepositoryReader, RepositoryReading, RepositorySnapshot,
    fixtures::{FakeOperation, FakeOperationRunner, FakeRead, FakeRepositoryReader},
};
use rustide_platform::{FolderChangeReporter, FolderWatch, FolderWatchEvents};
use rustide_user_interface::{
    CommandDispatcher, DocumentEditorFactory, DocumentEntry, DocumentOpener, DocumentSave, DocumentView, DocumentWell, SolutionService, StatePart,
    StateRegistry, StatusMessage, WritingStart,
    fixtures::{switch_agent_permissions_on, switch_mcp},
    register_document_editor, register_shell_commands,
};
use rustide_workspace::{FileFingerprint, HostLaunchOptions, SolutionFile, SolutionLoad, SolutionLoadEvent};
use serde_json::Value;

/// The parts that only some tests of a shell give it.
struct ShellExtras {
    /// Where unfinished commit messages are kept.
    message_folder: Option<PathBuf>,
    /// What starts the file manager and terminals.
    program_starter: Option<Arc<dyn rustide_git::ProgramStarter>>,
    /// What downloads pictures of commit authors.
    author_image_downloader: Option<Arc<dyn AuthorImageDownloader>>,
}

impl ShellExtras {
    /// Returns no extra parts.
    const fn none() -> Self {
        Self { message_folder: None, program_starter: None, author_image_downloader: None }
    }
}

/// The pause after the last change until the state is read, and a little more (GITBASE-013).
pub(crate) const PAUSE: Duration = Duration::from_millis(600);

/// A part of the pause that is too short for a read to start, though two of them are not.
pub(crate) const PART_OF_PAUSE: Duration = Duration::from_millis(400);

/// How long to wait for what the installed Git should lead to. It only guards against a test hanging, also on a machine that is busy with other work;
/// no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// How long a wait for the installed Git lets pass before it looks again, when nothing wakes it earlier.
const LOOK_INTERVAL: Duration = Duration::from_millis(5);

/// A document whose dirty flag and save outcome a test sets. It shows nothing.
pub(crate) struct FakeDocumentView {
    /// The document's file.
    path: PathBuf,
    /// Whether it has unsaved changes.
    is_dirty: bool,
    /// What saving returns.
    save_outcome: Result<(), String>,
    /// The mark of what another program has written into its file, over which it is only saved when that was decided.
    disk_mark: Option<FileFingerprint>,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl FakeDocumentView {
    /// Sets whether the document has unsaved changes and tells everyone who observes it, as typing and saving do.
    pub(crate) fn set_dirty(&mut self, is_dirty: bool, context: &mut Context<'_, Self>) {
        self.is_dirty = is_dirty;
        context.notify();
    }

    /// Returns whether the document has unsaved changes.
    pub(crate) const fn has_unsaved_changes(&self) -> bool {
        self.is_dirty
    }

    /// Makes saving fail with `reason` from now on.
    pub(crate) fn refuse_saving(&mut self, reason: &str) {
        self.save_outcome = Err(reason.to_owned());
    }

    /// Lets another program write `content` into the file, as the document finds out when it is saved.
    pub(crate) fn change_on_disk(&mut self, content: &str) {
        self.disk_mark = Some(FileFingerprint::of(content.as_bytes()));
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
        if self.save_outcome.is_ok() {
            self.set_dirty(false, context);
        }
        Task::ready(self.save_outcome.clone())
    }

    fn save_over(&mut self, decided: Option<FileFingerprint>, start: WritingStart, context: &mut Context<'_, Self>) -> Task<Result<DocumentSave, String>> {
        if let Some(mark) = self.disk_mark.filter(|mark| Some(*mark) != decided) {
            return Task::ready(Ok(DocumentSave::ChangedOnDisk(mark)));
        }
        if let Err(refusal) = start.begin() {
            return Task::ready(Err(refusal));
        }
        let saving = self.save(context);
        context.background_spawn(async move { saving.await.map(|()| DocumentSave::Saved) })
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }
}

/// The parts of Rustide that the Git service works with. The reads are the test's to answer and the operations the test's to end, unless it asks for the
/// installed Git, and time passes only when the test says so.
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
    /// The operations that were started.
    operations: FakeOperationRunner,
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
        Self::with_message_folder(None)
    }

    /// Creates the shell with no solution open, whose service keeps unfinished commit messages in `message_folder`.
    ///
    /// # Errors
    ///
    /// Returns why the service could not be created.
    pub(crate) fn with_message_folder(message_folder: Option<&Path>) -> Result<Self, CommandError> {
        let reader = FakeRepositoryReader::default();
        let (watch, events, changes) = FolderWatch::with_reporter();
        let operations = FakeOperationRunner::default();
        let extras = ShellExtras { message_folder: message_folder.map(Path::to_path_buf), ..ShellExtras::none() };
        Self::with_options((Arc::new(reader.clone()), Arc::new(operations.clone())), (reader, operations), (watch, events), changes, extras)
    }

    /// Creates the shell with no solution open, whose service starts the file manager and terminals with `starter` (GITREMOTE-022).
    ///
    /// # Errors
    ///
    /// Returns why the service could not be created.
    pub(crate) fn with_program_starter(starter: Arc<dyn rustide_git::ProgramStarter>) -> Result<Self, CommandError> {
        let reader = FakeRepositoryReader::default();
        let (watch, events, changes) = FolderWatch::with_reporter();
        let operations = FakeOperationRunner::default();
        let extras = ShellExtras { program_starter: Some(starter), ..ShellExtras::none() };
        Self::with_options((Arc::new(reader.clone()), Arc::new(operations.clone())), (reader, operations), (watch, events), changes, extras)
    }

    /// Creates the shell with no solution open, whose service reads and works with `program`. It hears of no changes by itself.
    ///
    /// # Errors
    ///
    /// Returns why the service could not be created.
    pub(crate) fn with_program(program: &GitProgram) -> Result<Self, CommandError> {
        let (watch, events, changes) = FolderWatch::with_reporter();
        Self::with_options(
            (Arc::new(program.clone()), Arc::new(program.clone())),
            (FakeRepositoryReader::default(), FakeOperationRunner::default()),
            (watch, events),
            changes,
            ShellExtras::none(),
        )
    }

    /// Creates the shell with no solution open, whose service reads and works with `program` and downloads pictures of commit authors with `downloader`.
    ///
    /// # Errors
    ///
    /// Returns why the service could not be created.
    pub(crate) fn with_program_and_downloader(program: &GitProgram, downloader: Arc<dyn AuthorImageDownloader>) -> Result<Self, CommandError> {
        let (watch, events, changes) = FolderWatch::with_reporter();
        let extras = ShellExtras { author_image_downloader: Some(downloader), ..ShellExtras::none() };
        Self::with_options(
            (Arc::new(program.clone()), Arc::new(program.clone())),
            (FakeRepositoryReader::default(), FakeOperationRunner::default()),
            (watch, events),
            changes,
            extras,
        )
    }

    /// Creates the shell with no solution open, whose service reads with `used_reader` and follows folders with `used_watch`.
    ///
    /// # Errors
    ///
    /// Returns why the service could not be created.
    pub(crate) fn with_reader_and_watch(used_reader: Arc<dyn RepositoryReader>, used_watch: (FolderWatch, FolderWatchEvents)) -> Result<Self, CommandError> {
        let (_, _, changes) = FolderWatch::with_reporter();
        let operations = FakeOperationRunner::default();
        Self::with_options((used_reader, Arc::new(operations.clone())), (FakeRepositoryReader::default(), operations), used_watch, changes, ShellExtras::none())
    }

    /// Creates the shell from its parts: what the service uses, and the stand-ins that the test asks.
    fn with_options(
        (used_reader, used_operations): (Arc<dyn RepositoryReader>, Arc<dyn OperationRunner>),
        (reader, operations): (FakeRepositoryReader, FakeOperationRunner),
        (watch, events): (FolderWatch, FolderWatchEvents),
        changes: FolderChangeReporter,
        extras: ShellExtras,
    ) -> Result<Self, CommandError> {
        let ShellExtras { message_folder, program_starter, author_image_downloader } = extras;
        let context = TestAppContext::single();
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, service) = context.update(|app| {
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(host));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents)?;
            let options = GitServiceOptions::new(used_reader).with_operation_runner(used_operations).with_folder_watch(watch, events);
            let options = match message_folder {
                Some(folder) => options.with_message_folder(folder),
                None => options,
            };
            let options = match program_starter {
                Some(starter) => options.with_program_starter(starter),
                None => options,
            };
            let options = match author_image_downloader {
                Some(downloader) => options.with_author_image_downloader(downloader),
                None => options,
            };
            let service = GitService::create(options, &solution, &documents, app)?;
            // An operation of an agent that waits may go on only while MCP is on (GITBASE-102).
            switch_mcp(app, true);
            Ok((solution, documents, service))
        })?;
        context.run_until_parked();
        Ok(Self { context, solution, documents, service: Some(service), reader, operations, changes })
    }

    /// Switches the permissions called `names` on for agents, as the user does, where [`CommandDispatcher::run_with_permissions`] has them on only for the
    /// moment in which a command runs: what an operation needs when its turn comes goes by what the user has switched on (GITBASE-102).
    pub(crate) fn switch_on(&self, names: &[&str]) {
        self.context.update(|app| switch_agent_permissions_on(app, names));
        self.context.run_until_parked();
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

    /// Adds an editor that opens any file, and shows nothing of it.
    pub(crate) fn add_editor(&self) {
        let open: DocumentOpener = Rc::new(|path, app| {
            let view =
                app.new(|context| FakeDocumentView { path, is_dirty: false, save_outcome: Ok(()), disk_mark: None, focus_handle: context.focus_handle() });
            DocumentEntry::new(&view, app)
        });
        self.context.update(|app| register_document_editor(app, DocumentEditorFactory { id: "sample", can_open: |_| true, open }));
    }

    /// Returns the paths of the open documents.
    pub(crate) fn open_paths(&self) -> Vec<PathBuf> {
        self.context.read(|app| self.documents.read(app).documents().iter().map(|entry| entry.path().to_owned()).collect())
    }

    /// Opens a document for `path` without unsaved changes.
    pub(crate) fn open_document(&mut self, path: &Path) -> Entity<FakeDocumentView> {
        let view = self.context.new(|view_context| FakeDocumentView {
            path: path.to_owned(),
            is_dirty: false,
            save_outcome: Ok(()),
            disk_mark: None,
            focus_handle: view_context.focus_handle(),
        });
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

    /// Waits, for as long as the installed Git takes, until no operation and no read runs.
    ///
    /// # Panics
    ///
    /// Panics when a read or an operation still runs after [`WAIT_LIMIT`], which makes the test fail.
    pub(crate) fn finish_reading(&mut self) {
        self.wait_until("the reads and the operation of the repository have ended", |shell| {
            let state = shell.repository();
            state.get("isReading") != Some(&Value::Bool(true)) && state.get("runningOperation").is_none_or(Value::is_null)
        });
    }

    /// Lets the application work until `is_met` holds, for as long as the installed Git takes. Git answers from another thread, so real time passes, and
    /// the clock of the application follows it meanwhile, so that what is due after a pause happens. `what` says what is waited for.
    ///
    /// # Panics
    ///
    /// Panics when `is_met` does not hold after [`WAIT_LIMIT`], which makes the test fail in place of hanging.
    pub(crate) fn wait_until(&self, what: &str, is_met: impl Fn(&Self) -> bool) {
        // What Git answers reaches the application from threads that the test scheduler does not run.
        self.context.executor().allow_parking();
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            self.context.run_until_parked();
            if is_met(self) {
                return;
            }
            assert!(Instant::now() < deadline, "not in time: {what}: {}", self.repository());
            let before = Instant::now();
            thread::park_timeout(LOOK_INTERVAL);
            self.context.executor().advance_clock(before.elapsed());
        }
    }

    /// Returns the next operation that was started, if any.
    pub(crate) fn next_operation(&self) -> Option<FakeOperation> {
        self.context.run_until_parked();
        self.operations.next_operation()
    }

    /// Ends the next operation that was started with `outcome`, and answers every read that follows with `snapshot`.
    ///
    /// # Errors
    ///
    /// Returns that no operation was started, that nobody wants its outcome, or that the state was not read after it.
    pub(crate) fn end_next_operation(&self, outcome: OperationOutcome, snapshot: &RepositorySnapshot) -> Result<(), String> {
        if !self.next_operation().ok_or("no operation was started")?.end(outcome) {
            return Err("nobody wants the outcome".to_owned());
        }
        if self.answer_reads(snapshot) == 0 { Err("the state was not read after the operation".to_owned()) } else { Ok(()) }
    }

    /// Answers with `snapshot` until no read is started any more, and returns how many there were.
    pub(crate) fn answer_reads(&self, snapshot: &RepositorySnapshot) -> usize {
        let mut count = 0;
        while let Some(read) = self.next_read() {
            let _is_wanted = read.answer(RepositoryReading::Ready(Box::new(snapshot.clone())));
            count += 1;
        }
        count
    }

    /// Runs the command `id` with `arguments`.
    pub(crate) fn run(&mut self, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Returns whether the command `id` can run right now.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns the text of the message box.
    pub(crate) fn commit_message(&self) -> String {
        self.context.read(|app| self.service.as_ref().map(|service| service.read(app).commit_message().to_owned())).unwrap_or_default()
    }

    /// Returns the operation `number` in `git.repository`.
    pub(crate) fn operation(&self, number: u64) -> Option<Value> {
        self.repository().get("operations")?.as_array()?.iter().find(|operation| operation.get("number") == Some(&Value::from(number))).cloned()
    }

    /// Runs `git.refresh`.
    pub(crate) fn refresh(&mut self) -> CommandOutcome {
        self.run("git.refresh", &[])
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

/// Returns the top folder of the repository in tests that read nothing from disk. Its path is absolute on this computer.
pub(crate) fn work_folder() -> PathBuf {
    PathBuf::from(if cfg!(windows) { r"C:\work\Shop" } else { "/work/Shop" })
}

/// Returns the path of `name`, whose parts are separated by slashes, seen from [`work_folder`]. A part `..` leads to the folder above.
pub(crate) fn work_path(name: &str) -> PathBuf {
    name.split('/').fold(work_folder(), |mut path, part| {
        if part == ".." {
            path.pop()
        } else {
            path.push(part);
            true
        };
        path
    })
}

/// Returns a changed file that was not renamed.
pub(crate) fn changed(path: impl AsRef<[u8]>, section: ChangeSection, kind: ChangeKind) -> ChangedFile {
    ChangedFile { path: RepositoryPath::from_bytes(path.as_ref().to_vec()), old_path: None, section, kind }
}

/// Returns the field of `state` at `pointer`, such as `/fileCounts/staged`. A field that is missing is not the same as one that is null.
pub(crate) fn field(state: &Value, pointer: &str) -> Option<Value> {
    state.pointer(pointer).cloned()
}
