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
    TestAppContext, Window, div,
};
use rustide_build::{BuildOptions, register_build};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_host_protocol::{
    BuildDiagnostic, BuildOutcome, BuildOutput, BuildOutputNotification, BuildProject, BuildSeverity, BuildSolutionRequest, BuildSolutionResponse,
    BuildStartedNotification, MessageFromHost, MessageToHost, ProjectBuildFinishedNotification, ProjectBuildOutcome, ProjectBuildStartedNotification,
    ProjectNumber, RequestId,
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentEditorFactory, DocumentEntry, DocumentView, DocumentWell, SolutionService, StatePart, StateRegistry, StatusMessage,
    register_document_editor, register_shell_commands, register_shell_states,
};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{FakeHostProcess, FakeLanguageHost},
};
use serde_json::{Value, json};
use tempfile::TempDir;

/// How long to wait for something a build should do. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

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
    /// How saving ends, as soon as the test sends it.
    save_outcomes: Option<Receiver<Result<(), String>>>,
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

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }
}

/// The shell with the build feature, a solution file and no window.
pub(crate) struct BuildShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// Where the builds' processes come from, when the test plays them.
    pub(crate) host: FakeLanguageHost,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The documents opened so far.
    opened: Rc<RefCell<Vec<Entity<FakeDocument>>>>,
    /// The folder of the solution; removed when the shell is dropped.
    folder: TempDir,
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
        let context = TestAppContext::single();
        context.executor().allow_parking();
        let opened: Rc<RefCell<Vec<Entity<FakeDocument>>>> = Rc::default();
        let factory_opened = Rc::clone(&opened);
        let no_host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let solution_service = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(no_host));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_build(app, &solution, &documents, options).map_err(|error| error.to_string())?;
            register_document_editor(
                app,
                DocumentEditorFactory {
                    id: "fake",
                    can_open: |_| true,
                    open: Rc::new(move |path, open_app| {
                        let view =
                            open_app.new(|view_context| FakeDocument { path, is_dirty: false, save_outcomes: None, focus_handle: view_context.focus_handle() });
                        factory_opened.borrow_mut().push(view.clone());
                        DocumentEntry::new(&view, open_app)
                    }),
                },
            );
            Ok::<_, String>(solution)
        })?;
        Ok(Self { context, host, solution: solution_service, opened, folder })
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

    /// Returns severity, description, project, file and line of each entry of the Error List.
    pub(crate) fn entries(&self) -> Vec<Value> {
        let entries = list(&self.state("error-list.entries"), "entries");
        entries.iter().map(|entry| ["severity", "description", "project", "file", "line"].map(|name| field(entry, name)).into_iter().collect()).collect()
    }

    /// Returns the text of the status bar.
    pub(crate) fn status_bar(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time. Timers run on as real time passes.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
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

    /// Ends the build with `outcome` after 12.4 seconds, with the numbers of projects that `counts` gives: succeeded, failed, up to date and skipped.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when nobody reads.
    pub(crate) fn send_response(&mut self, outcome: BuildOutcome, counts: [u32; 4]) -> io::Result<()> {
        self.send_response_to(self.request.request_id, outcome, counts)
    }

    /// Answers the request `request_id` as [`PlayedBuild::send_response`] does.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when nobody reads.
    pub(crate) fn send_response_to(&mut self, request_id: RequestId, outcome: BuildOutcome, counts: [u32; 4]) -> io::Result<()> {
        let [succeeded_count, failed_count, up_to_date_count, skipped_count] = counts;
        let response = BuildSolutionResponse {
            request_id,
            outcome,
            succeeded_count,
            failed_count,
            up_to_date_count,
            skipped_count,
            error_count: 2,
            warning_count: 1,
            duration_milliseconds: 12_400,
        };
        self.process.send(&MessageFromHost::BuildSolutionResponse(response))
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
