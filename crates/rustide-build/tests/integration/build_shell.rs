//! [`BuildShell`]: the shell with the build feature and a host the test plays, and [`PlayedBuild`], one build of it.

use std::{
    cell::RefCell,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use async_channel::Receiver;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Styled as _, Task,
    TestAppContext, VisualTestContext, Window, div,
};
use rustide_build::{BuildOptions, register_build};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_host_protocol::{
    BuildDiagnostic, BuildOutcome, BuildOutput, BuildOutputNotification, BuildProject, BuildSeverity, BuildSolutionRequest, BuildSolutionResponse,
    BuildStartedNotification, MessageFromHost, MessageToHost, ProjectBuildFinishedNotification, ProjectBuildOutcome, ProjectBuildStartedNotification,
    ProjectNumber, RequestId, StartTarget,
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentEditorFactory, DocumentEntry, DocumentSave, DocumentView, DocumentWell, MainWindow,
    SolutionService, StatePart, StateRegistry, StatusMessage, WritingStart, install_key_bindings, register_docking_commands, register_document_editor,
    register_shell_commands, register_shell_states,
};
use rustide_workspace::{
    FileFingerprint, HostLaunchOptions,
    fixtures::{FakeHostProcess, FakeHostProgram, FakeLanguageHost},
};
use serde_json::{Value, json};
use tempfile::TempDir;

/// How long to wait for something a build should do. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// How long to wait until something is shown that the application knows already. It only guards against a test hanging, like [`WAIT_LIMIT`].
const SHOW_LIMIT: Duration = Duration::from_secs(20);

/// How long a build that is being cancelled gets before it is ended by force, instead of the five seconds of BUILD-041.
const CANCEL_LIMIT: Duration = Duration::from_millis(200);

/// The command that builds the solution.
pub(crate) const BUILD_SOLUTION: &str = "build.build-solution";

/// The command that stops the running build.
pub(crate) const CANCEL: &str = "build.cancel";

/// A document with unsaved changes or without, whose saving takes until the test says how it ended.
pub(crate) struct FakeDocument {
    /// The document's file.
    path: PathBuf,
    /// Whether it has unsaved changes.
    is_dirty: bool,
    /// Whether its file is still being read.
    is_loading: bool,
    /// How saving ends, as soon as the test sends it.
    save_outcomes: Option<Receiver<Result<(), String>>>,
    /// The mark of what another program has written into its file, over which it is only saved when that was decided, or `None` when nobody has.
    disk_mark: Option<FileFingerprint>,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for FakeDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FakeDocument {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle)
    }
}

impl DocumentView for FakeDocument {
    fn title(&self) -> SharedString {
        self.path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned()).into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        self.is_dirty
    }

    fn is_loading(&self) -> bool {
        self.is_loading
    }

    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        let Some(outcomes) = self.save_outcomes.clone() else { return Task::ready(Err("the test did not expect it to be saved".to_owned())) };
        context.spawn(async move |document, task_context| {
            let outcome = outcomes.recv().await.map_err(|error| error.to_string())?;
            if outcome.is_ok() {
                document.update(task_context, |saved, _| saved.is_dirty = false).map_err(|error| error.to_string())?;
            }
            outcome
        })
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

/// The shell with the build feature and a solution file. It has no main window until one is opened, and no tool windows of its own.
pub(crate) struct BuildShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// Where the builds' processes come from, when the test plays them.
    pub(crate) host: FakeLanguageHost,
    /// Where the tool windows are.
    pub(crate) docking: Entity<DockingService>,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The documents opened so far.
    opened: Rc<RefCell<Vec<Entity<FakeDocument>>>>,
    /// The folder of the solution; removed when the shell is dropped.
    folder: TempDir,
    /// The program that reports the solution's projects as loaded, when the shell has one; it lives as long as the shell.
    _program: Option<FakeHostProgram>,
}

impl BuildShell {
    /// Sets up the shell with a host the test plays, and opens the empty solution `Shop`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let host = FakeLanguageHost::default();
        let options = BuildOptions::with_connection(host.connector()).with_cancel_limit(CANCEL_LIMIT);
        let shell = Self::with_options(host, options, "<Solution />")?;
        shell.open_solution()?;
        Ok(shell)
    }

    /// Sets up the shell with builds started as `options` say, and `solution_text` as the solution file, without opening it.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_options(host: FakeLanguageHost, options: BuildOptions, solution_text: &str) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        fs::write(folder.path().join("Shop.slnx"), solution_text).map_err(|error| error.to_string())?;
        let no_host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        Self::set_up(folder, host, options, no_host, None)
    }

    /// Sets up the shell with builds and the reading of the projects done by the host that `host` starts, and `solution_text` as the solution file, without
    /// opening it.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_host(host: HostLaunchOptions, solution_text: &str) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        fs::write(folder.path().join("Shop.slnx"), solution_text).map_err(|error| error.to_string())?;
        Self::set_up(folder, FakeLanguageHost::default(), BuildOptions::new(host.clone()), host, None)
    }

    /// Sets up the shell with `solution_text` as the solution file and the project files `projects`, paths in the solution's folder, and opens the solution.
    /// Its language host reports each project as loaded, with the start target that stands beside it: a program, or with `None` a library. The test plays
    /// the builds; `configure` adds to how they and the programs are started.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up, or that the projects did not load.
    pub(crate) fn with_programs(
        solution_text: &str,
        projects: &[(&str, Option<StartTarget>)],
        configure: impl FnOnce(BuildOptions) -> BuildOptions,
    ) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        Self::with_programs_in(folder, solution_text, projects, configure)
    }

    /// Sets up the shell as [`BuildShell::with_programs`] does, with the solution in `folder`, whose path the test knows before.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up, or that the projects did not load.
    pub(crate) fn with_programs_in(
        folder: TempDir,
        solution_text: &str,
        projects: &[(&str, Option<StartTarget>)],
        configure: impl FnOnce(BuildOptions) -> BuildOptions,
    ) -> Result<Self, String> {
        fs::write(folder.path().join("Shop.slnx"), solution_text).map_err(|error| error.to_string())?;
        let mut reported: Vec<(PathBuf, Option<StartTarget>)> = Vec::new();
        for (relative, start_target) in projects {
            let path = folder.path().join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::write(&path, "<Project Sdk=\"Microsoft.NET.Sdk\" />\n").map_err(|error| error.to_string())?;
            reported.push((path, start_target.clone()));
        }
        let described: Vec<(&Path, Option<StartTarget>)> = reported.iter().map(|(path, start_target)| (path.as_path(), start_target.clone())).collect();
        let program = FakeHostProgram::reporting_programs(&described).map_err(|error| error.to_string())?;
        let host = FakeLanguageHost::default();
        let options = configure(BuildOptions::with_connection(host.connector()).with_cancel_limit(CANCEL_LIMIT));
        let shell = Self::set_up(folder, host, options, program.launch_options(), Some(program))?;
        shell.open_solution()?;
        let are_loaded = |waiting: &Self| {
            let loading = list(&waiting.state("workspace.solution"), "projects");
            !loading.is_empty() && loading.iter().all(|project| field(project, "state") == json!("loaded"))
        };
        if projects.is_empty() || shell.wait_until(are_loaded) { Ok(shell) } else { Err("the projects did not load".to_owned()) }
    }

    /// Sets up the shell in `folder`, which holds the solution file, with builds started as `options` say and a language host started as `solution_launch`
    /// says, without opening the solution. It keeps `program` alive.
    fn set_up(
        folder: TempDir,
        host: FakeLanguageHost,
        options: BuildOptions,
        solution_launch: HostLaunchOptions,
        program: Option<FakeHostProgram>,
    ) -> Result<Self, String> {
        let context = TestAppContext::single();
        context.executor().allow_parking();
        let opened: Rc<RefCell<Vec<Entity<FakeDocument>>>> = Rc::default();
        let factory_opened = Rc::clone(&opened);
        let (solution, documents, docking) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(solution_launch));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_build(app, &solution, &documents, &docking, options).map_err(|error| error.to_string())?;
            register_document_editor(
                app,
                DocumentEditorFactory {
                    id: "fake",
                    can_open: |_| true,
                    open: Rc::new(move |path, open_app| {
                        let view = open_app.new(|view_context| FakeDocument {
                            path,
                            is_dirty: false,
                            is_loading: false,
                            save_outcomes: None,
                            disk_mark: None,
                            focus_handle: view_context.focus_handle(),
                        });
                        factory_opened.borrow_mut().push(view.clone());
                        DocumentEntry::new(&view, open_app)
                    }),
                },
            );
            Ok::<_, String>((solution, documents, docking))
        })?;
        Ok(Self { context, host, docking, solution, documents, opened, folder, _program: program })
    }

    /// Opens the main window, with every command's shortcut bound, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.run_until_parked();
        window.clone()
    }

    /// Returns the path of `relative` in the solution's folder.
    pub(crate) fn path_of(&self, relative: &str) -> PathBuf {
        self.folder.path().join(relative)
    }

    /// Opens the solution and waits until it has loaded.
    ///
    /// # Errors
    ///
    /// Returns that it did not load.
    pub(crate) fn open_solution(&self) -> Result<(), String> {
        let path = self.path_of("Shop.slnx");
        self.context.update(|app| self.solution.update(app, |service, context| service.open(path, context)));
        let is_open = |shell: &Self| {
            shell.context.read(|app| {
                let service = shell.solution.read(app);
                service.session().is_some() && !service.is_loading()
            })
        };
        if self.wait_until(is_open) { Ok(()) } else { Err("the solution did not load".to_owned()) }
    }

    /// Closes the solution.
    pub(crate) fn close_solution(&self) {
        self.context.update(|app| self.solution.update(app, SolutionService::close));
        self.context.run_until_parked();
    }

    /// Opens a document with unsaved changes. Saving it ends with what the test sends to the returned sender.
    pub(crate) fn open_changed_document(&self, name: &str) -> (PathBuf, async_channel::Sender<Result<(), String>>) {
        let path = self.path_of(name);
        let arguments = CommandArguments::default().with("path", path.to_string_lossy());
        self.run_with("file.open-file", &arguments);
        let (sender, outcomes) = async_channel::unbounded();
        let document = self.opened.borrow().last().cloned();
        if let Some(document) = document {
            self.context.update(|app| {
                document.update(app, |changed, context| {
                    changed.is_dirty = true;
                    changed.save_outcomes = Some(outcomes);
                    context.notify();
                });
            });
        }
        (path, sender)
    }

    /// Opens a document with unsaved changes whose file another program has changed, as the document finds out when it is saved. Once the user has decided to
    /// save it all the same, saving it succeeds.
    pub(crate) fn open_document_changed_by_others(&self, name: &str) {
        let (_path, saved) = self.open_changed_document(name);
        let document = self.opened.borrow().last().cloned();
        if let Some(document) = document {
            self.context.update(|app| document.update(app, |changed, _| changed.disk_mark = Some(FileFingerprint::of(b"written by another program"))));
        }
        assert!(saved.try_send(Ok(())).is_ok(), "the document {name} is not open");
    }

    /// Gives `answer` to the open question, as a person does, and lets what goes on after it settle.
    pub(crate) fn answer(&self, answer: &str) -> CommandOutcome {
        let number = self.state("shell.question").get("id").map_or_default(Value::to_string);
        self.run_with("window.answer-question", &CommandArguments::default().with("question", number).with("answer", answer))
    }

    /// Says whether the file of the document opened last is still being read.
    pub(crate) fn set_loading(&self, is_loading: bool) {
        let Some(document) = self.opened.borrow().last().cloned() else { return };
        self.context.update(|app| {
            document.update(app, |changed, context| {
                changed.is_loading = is_loading;
                context.notify();
            });
        });
        self.context.run_until_parked();
    }

    /// Returns whether the document opened last has unsaved changes.
    pub(crate) fn is_dirty(&self) -> Option<bool> {
        let document = self.opened.borrow().last().cloned()?;
        Some(self.context.read(|app| document.read(app).is_dirty))
    }

    /// Runs the command `id`, as a person does, and lets what it started settle.
    pub(crate) fn run(&self, id: &'static str) -> CommandOutcome {
        self.run_with(id, &CommandArguments::default())
    }

    /// Runs the command `id` with `arguments` and lets what it started settle.
    pub(crate) fn run_with(&self, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Returns whether the command `id` can run now.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns the value of the state `id`, with as much of its list as one read returns.
    pub(crate) fn state(&self, id: &str) -> Value {
        let part = StatePart::new(None, Some(StatePart::MAXIMUM_COUNT));
        self.context.read(|app| StateRegistry::read_part(app, id, part).or_else(|| StateRegistry::read(app, id))).unwrap_or_default()
    }

    /// Returns the running or last build, as the state `build.status` describes it.
    pub(crate) fn current(&self) -> Value {
        field(&self.state("build.status"), "current")
    }

    /// Returns the text of the lines of the output that is chosen.
    pub(crate) fn lines(&self) -> Vec<String> {
        list(&self.state("output.text"), "lines").iter().filter_map(|line| line.get("text")?.as_str().map(str::to_owned)).collect()
    }

    /// Returns severity, description, project, file and line of each entry of the Error List, read in as many parts as it takes (LONGSTATE-012).
    pub(crate) fn entries(&self) -> Vec<Value> {
        let mut entries = Vec::new();
        loop {
            let part = StatePart::new(Some(entries.len()), Some(StatePart::MAXIMUM_COUNT));
            let state = self.context.read(|app| StateRegistry::read_part(app, "error-list.entries", part)).unwrap_or_default();
            let next = list(&state, "entries");
            if next.is_empty() {
                break;
            }
            entries.extend(next);
        }
        entries.iter().map(|entry| ["severity", "description", "project", "file", "line"].map(|name| field(entry, name)).into_iter().collect()).collect()
    }

    /// Returns the text of the status bar.
    pub(crate) fn status_bar(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time. Timers run on as real time passes.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        self.wait_at_most(WAIT_LIMIT, is_met)
    }

    /// Waits as [`BuildShell::wait_until`] does for something that only has to be shown, so that a test which waits in vain is over soon.
    pub(crate) fn wait_until_shown(&self, is_shown: impl Fn(&Self) -> bool) -> bool {
        self.wait_at_most(SHOW_LIMIT, is_shown)
    }

    /// Waits as [`BuildShell::wait_until`] does, but looks after every single step of the application, so that it stands still in the middle of what it does.
    pub(crate) fn wait_step_by_step(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while !is_met(self) {
            if Instant::now() >= deadline {
                return false;
            }
            if !self.context.executor().tick() {
                thread::park_timeout(Duration::from_millis(5));
                // `advance_clock` would run everything that waits at once. This only lets the next timer be due in the next step.
                self.context.dispatcher.advance_clock_to_next_timer();
            }
        }
        true
    }

    /// Lets the application work until `is_met` holds, for at most `limit`, and returns whether that happened.
    fn wait_at_most(&self, limit: Duration, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            self.context.run_until_parked();
            if is_met(self) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(5));
        }
        false
    }

    /// Lets a few seconds pass for the application and a moment for its threads, so that what must not happen has had the time to. What must happen is waited
    /// for with [`BuildShell::wait_until_shown`].
    pub(crate) fn settle(&self) {
        for _ in 0..8 {
            self.context.run_until_parked();
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(500));
        }
        self.context.run_until_parked();
    }

    /// Lets the application work until `future` is ready, and returns its output; `None` when it is not ready in time.
    pub(crate) fn wait_for<Output: 'static>(&self, future: impl Future<Output = Output> + 'static) -> Option<Output> {
        let (sender, output) = async_channel::bounded(1);
        self.context.foreground_executor().spawn(async move { sender.send(future.await).await }).detach();
        self.wait_until(|_| !output.is_empty());
        output.try_recv().ok()
    }

    /// Waits until no build runs any more, and returns the state in which the last one ended.
    pub(crate) fn wait_for_end(&self) -> String {
        let has_ended = self.wait_until(|shell| field(&shell.state("build.status"), "isRunning") == json!(false));
        if has_ended { field(&self.current(), "state").as_str().unwrap_or_default().to_owned() } else { "still running".to_owned() }
    }

    /// Builds the solution, and returns the build as the host sees it: started, asked for, and with nothing said yet.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn start_build(&self) -> io::Result<PlayedBuild> {
        if let CommandOutcome::Failed { message } = self.run(BUILD_SOLUTION) {
            return Err(io::Error::other(format!("the build did not start: {message}")));
        }
        self.take_started_build()
    }

    /// Returns the build whose command ran already, as the host sees it.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn take_started_build(&self) -> io::Result<PlayedBuild> {
        let mut process = self.host.next_start().ok_or_else(|| io::Error::other("no host was started"))?;
        process.send_ready()?;
        let Some(MessageToHost::BuildSolutionRequest(request)) = process.receive() else { return Err(io::Error::other("the host got no build request")) };
        Ok(PlayedBuild { process, request, folder: self.folder.path().to_path_buf() })
    }
}

/// One build, as the host sees it.
pub(crate) struct PlayedBuild {
    /// The process that builds.
    pub(crate) process: FakeHostProcess,
    /// What it was asked to build.
    pub(crate) request: BuildSolutionRequest,
    /// The solution's folder, which holds the projects.
    folder: PathBuf,
}

impl PlayedBuild {
    /// Returns the project `name` with the number `number`.
    pub(crate) fn project(&self, number: u32, name: &str) -> BuildProject {
        BuildProject {
            number: ProjectNumber::new(number),
            path: self.folder.join(name).join(format!("{name}.csproj")).to_string_lossy().into_owned(),
            configuration: Some("Debug".to_owned()),
            platform: Some("Any CPU".to_owned()),
        }
    }

    /// Says that the build of `project_count` projects has started, at 14:03:27.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when nobody reads.
    pub(crate) fn send_started(&mut self, project_count: u32) -> io::Result<()> {
        let started = BuildStartedNotification {
            request_id: self.request.request_id,
            configuration: "Debug".to_owned(),
            platform: "Any CPU".to_owned(),
            project_count,
            started_at: "2026-12-18T14:03:27+02:00".to_owned(),
        };
        self.process.send(&MessageFromHost::BuildStartedNotification(started))
    }

    /// Says that the project `name` with the number `number` has started.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when nobody reads.
    pub(crate) fn send_project_started(&mut self, number: u32, name: &str) -> io::Result<()> {
        let project = self.project(number, name);
        let started = ProjectBuildStartedNotification { request_id: self.request.request_id, project };
        self.process.send(&MessageFromHost::ProjectBuildStartedNotification(started))
    }

    /// Says that the project `name` with the number `number` has ended with `outcome`, compiled unless it was up to date.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when nobody reads.
    pub(crate) fn send_project_finished(&mut self, number: u32, name: &str, outcome: ProjectBuildOutcome) -> io::Result<()> {
        let is_compiled = matches!(outcome, ProjectBuildOutcome::Succeeded | ProjectBuildOutcome::Failed);
        let finished = ProjectBuildFinishedNotification {
            request_id: self.request.request_id,
            project: self.project(number, name),
            outcome,
            duration_milliseconds: 1_500,
            is_compiled,
        };
        self.process.send(&MessageFromHost::ProjectBuildFinishedNotification(finished))
    }

    /// Sends `outputs` as one batch, before which `omitted_output_count` outputs were left out.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when nobody reads.
    pub(crate) fn send_outputs(&mut self, omitted_output_count: u64, outputs: Vec<BuildOutput>) -> io::Result<()> {
        let notification = BuildOutputNotification { request_id: self.request.request_id, omitted_output_count, outputs };
        self.process.send(&MessageFromHost::BuildOutputNotification(notification))
    }

    /// Ends the build with `outcome` after 12.4 seconds, with the numbers of projects that `counts` gives: succeeded, failed, up to date and skipped. It had
    /// two errors and one warning.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when nobody reads.
    pub(crate) fn send_response(&mut self, outcome: BuildOutcome, counts: [u32; 4]) -> io::Result<()> {
        self.send_response_to(self.request.request_id, outcome, counts)
    }

    /// Ends the build as [`PlayedBuild::send_response`] does, with the numbers of errors and of warnings that `message_counts` gives.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when nobody reads.
    pub(crate) fn send_response_with(&mut self, outcome: BuildOutcome, counts: [u32; 4], message_counts: [u32; 2]) -> io::Result<()> {
        self.process.send(&MessageFromHost::BuildSolutionResponse(response(self.request.request_id, outcome, counts, message_counts)))
    }

    /// Answers the request `request_id` as [`PlayedBuild::send_response`] does.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when nobody reads.
    pub(crate) fn send_response_to(&mut self, request_id: RequestId, outcome: BuildOutcome, counts: [u32; 4]) -> io::Result<()> {
        self.process.send(&MessageFromHost::BuildSolutionResponse(response(request_id, outcome, counts, [2, 1])))
    }
}

/// Returns the answer to the request `request_id`: the build ended with `outcome`, with the numbers of projects that `counts` gives and of errors and warnings
/// that `message_counts` gives.
const fn response(request_id: RequestId, outcome: BuildOutcome, counts: [u32; 4], message_counts: [u32; 2]) -> BuildSolutionResponse {
    let [succeeded_count, failed_count, up_to_date_count, skipped_count] = counts;
    let [error_count, warning_count] = message_counts;
    BuildSolutionResponse {
        request_id,
        outcome,
        succeeded_count,
        failed_count,
        up_to_date_count,
        skipped_count,
        error_count,
        warning_count,
        duration_milliseconds: 12_400,
    }
}

/// Returns the field `name` of `object`, or null when it has none.
fn field(object: &Value, name: &str) -> Value {
    object.get(name).cloned().unwrap_or_default()
}

/// Returns the items of the list `name` of `object`.
fn list(object: &Value, name: &str) -> Vec<Value> {
    field(object, name).as_array().cloned().unwrap_or_default()
}

/// Returns the output `text` of the project `project_number` that is no message.
pub(crate) fn plain(project_number: Option<u32>, text: &str) -> BuildOutput {
    BuildOutput { project_number: project_number.map(ProjectNumber::new), text: text.to_owned(), diagnostic: None }
}

/// Returns the output of the project `project_number` that reports `text` with `severity`, at line 3 of `file`.
pub(crate) fn report(project_number: Option<u32>, severity: BuildSeverity, text: &str, file: Option<&str>) -> BuildOutput {
    let diagnostic = BuildDiagnostic {
        severity,
        code: Some("CS0103".to_owned()),
        text: text.to_owned(),
        tool: Some("Csc".to_owned()),
        file: file.map(str::to_owned),
        line: file.map(|_| 3),
        column: file.map(|_| 23),
        end_line: None,
        end_column: None,
        target_framework: Some("net11.0".to_owned()),
        help_address: None,
    };
    BuildOutput { diagnostic: Some(diagnostic), ..plain(project_number, &format!("reported: {text}")) }
}
