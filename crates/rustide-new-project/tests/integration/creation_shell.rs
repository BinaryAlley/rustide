//! [`CreationShell`]: the shell with what creates projects, whose hosts the test plays (specs/shell/new-project.md, NEWPROJ-089 to NEWPROJ-100).

use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::{
    CreateProjectOutcome, CreateProjectRequest, CreateProjectResponse, LeftOutStep, ListProjectKindsOutcome, ListProjectKindsRequest, ListProjectKindsResponse,
    MessageFromHost, MessageToHost, OfferedProjectKind, ProjectCreationPlannedNotification, ProjectKindEdition, ProjectKindFramework, ProjectKindOption,
    ProjectKindOptionType, RequestId,
};
use rustide_new_project::{ProjectCreationOptions, register_project_creation};
use rustide_user_interface::fixtures::expect_other_threads;
use rustide_workspace::fixtures::{FakeHostProcess, FakeLanguageHost};
use serde_json::Value;

use crate::new_project_shell::{AGENT, NewProjectShell, SOLUTION, failure};

/// Creates a project with a new solution.
pub(crate) const NEW: &str = "file.new-project";

/// Creates a project in the open solution.
pub(crate) const ADD_NEW: &str = "file.add-new-project";

/// Cancels the creation that goes on, or a listing.
pub(crate) const CANCEL: &str = "new-project.cancel";

/// Lists the kinds of projects.
pub(crate) const LIST_KINDS: &str = "new-project.list-kinds";

/// The state with the last creations.
pub(crate) const CREATIONS: &str = "new-project.creations";

/// The state with the last listing.
pub(crate) const KINDS: &str = "new-project.kinds";

/// How long a test waits for what the application does with the help of other threads. No test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// The text of a solution file as the .NET SDK makes it: a solution without a project.
const EMPTY_SOLUTION: &str = "<Solution>\n</Solution>\n";

/// The shell with the solution [`SOLUTION`] open, whose projects are created by hosts that the test plays.
pub(crate) struct CreationShell {
    /// The shell.
    pub(crate) shell: NewProjectShell,
    /// Where the hosts that the application starts arrive.
    pub(crate) host: FakeLanguageHost,
}

impl CreationShell {
    /// Sets up the shell with the solution open.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn new() -> Result<Self, String> {
        Self::around(NewProjectShell::new()?, Duration::from_millis(50))
    }

    /// Sets up the shell with the solution open, in which a host is not ended by force as long as a test may take.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn with_patience() -> Result<Self, String> {
        Self::around(NewProjectShell::new()?, Duration::from_secs(3600))
    }

    /// Sets up the shell with no solution open.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn with_nothing_open() -> Result<Self, String> {
        Self::around(NewProjectShell::with_nothing_open()?, Duration::from_millis(50))
    }

    /// Sets up the shell with the solution open, which keeps in `folder` what the next dialog begins with.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn with_choices_in(folder: &Path) -> Result<Self, String> {
        Self::with_options(NewProjectShell::new()?, |options| options.with_choices_folder(folder.to_path_buf()))
    }

    /// Lets projects be created in `shell`, whose hosts get `end_limit` to end by themselves.
    fn around(shell: NewProjectShell, end_limit: Duration) -> Result<Self, String> {
        Self::with_options(shell, |options| options.with_end_limit(end_limit))
    }

    /// Lets projects be created in `shell`, with what `change` makes of the usual options.
    fn with_options(shell: NewProjectShell, change: impl FnOnce(ProjectCreationOptions) -> ProjectCreationOptions) -> Result<Self, String> {
        expect_other_threads(&shell.context);
        let host = FakeLanguageHost::default();
        let (cache, settings) = (shell.files.path("Cache"), shell.files.path("Settings"));
        let options = ProjectCreationOptions::with_connection(host.connector(), cache, Some(settings))
            .with_end_limit(Duration::from_millis(50))
            .with_projects_folder(shell.files.path("Projects"));
        let options = change(options);
        shell.context.update(|app| register_project_creation(app, &shell.solution, &options)).map_err(|error| error.to_string())?;
        Ok(Self { shell, host })
    }

    /// Returns the path of `relative` as text.
    pub(crate) fn path(&self, relative: &str) -> String {
        self.shell.files.path(relative).to_string_lossy().into_owned()
    }

    /// Runs the command `id` with `pairs` for [`AGENT`], with what the user has switched on, or else for a person.
    pub(crate) fn run(&self, is_an_agents: bool, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        if is_an_agents { self.shell.start_as_an_agent(id, pairs) } else { self.shell.start(id, pairs) }
    }

    /// Begins to create with the command `id` and `pairs`.
    ///
    /// # Errors
    ///
    /// Returns what the command said when nothing was started.
    pub(crate) fn begin(&self, is_an_agents: bool, id: &'static str, pairs: &[(&str, &str)]) -> Result<(), String> {
        started(&self.run(is_an_agents, id, pairs))
    }

    /// Begins to create the console program `Gate`, with the new solution `River` in the folder `Shop/New` when `is_new_solution` says so, and in the open
    /// solution otherwise. Both places are in the folder of the open solution, which an agent may use.
    ///
    /// # Errors
    ///
    /// Returns what the command said when nothing was started.
    pub(crate) fn begin_gate(&self, is_an_agents: bool, is_new_solution: bool) -> Result<(), String> {
        let location = self.path("Shop/New");
        let mut pairs = vec![("kind", "console"), ("name", "Gate"), ("location", location.as_str())];
        if is_new_solution {
            pairs.push(("solutionName", "River"));
        }
        self.begin(is_an_agents, if is_new_solution { NEW } else { ADD_NEW }, &pairs)
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time. Timers run on as real time passes.
    pub(crate) fn wait_until(&self, mut is_met: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            self.shell.context.run_until_parked();
            if is_met() {
                return true;
            }
            thread::park_timeout(Duration::from_millis(2));
            self.shell.context.executor().advance_clock(Duration::from_millis(5));
        }
        false
    }

    /// Lets some time pass, so that what must not happen has had the time to.
    pub(crate) fn settle(&self) {
        for _ in 0..20 {
            self.shell.context.run_until_parked();
            thread::park_timeout(Duration::from_millis(5));
            self.shell.context.executor().advance_clock(Duration::from_millis(100));
        }
        self.shell.context.run_until_parked();
    }

    /// Waits for the next host and for its request, and returns both.
    ///
    /// # Errors
    ///
    /// Returns what did not come in time.
    pub(crate) fn next_host(&self) -> Result<(FakeHostProcess, MessageToHost), String> {
        let mut process = self.next_silent_host()?;
        process.send_ready().map_err(|error| error.to_string())?;
        let mut request = None;
        self.wait_until(|| {
            request = process.try_receive();
            request.is_some()
        });
        let asked = request.ok_or_else(|| format!("the host was asked nothing: {}", self.shell.state(CREATIONS)))?;
        Ok((process, asked))
    }

    /// Waits for the next host, which has not said yet that it is ready.
    ///
    /// # Errors
    ///
    /// Returns that none was started in time.
    pub(crate) fn next_silent_host(&self) -> Result<FakeHostProcess, String> {
        let mut process = None;
        self.wait_until(|| {
            process = self.host.try_next_start();
            process.is_some()
        });
        process.ok_or_else(|| format!("no host was started: {} {}", self.shell.state(CREATIONS), self.shell.status()))
    }

    /// Waits for the host that is asked for the kinds, and returns it with the request.
    ///
    /// # Errors
    ///
    /// Returns what came instead.
    pub(crate) fn listing_host(&self) -> Result<(FakeHostProcess, ListProjectKindsRequest), String> {
        let (process, request) = self.next_host()?;
        if let MessageToHost::ListProjectKindsRequest(asked) = request { Ok((process, asked)) } else { Err(format!("unexpected request: {request:?}")) }
    }

    /// Waits for the host that is asked for the kinds, and lets it tell [`kinds`].
    ///
    /// # Errors
    ///
    /// Returns what came instead.
    pub(crate) fn tell_kinds(&self) -> Result<ListProjectKindsRequest, String> {
        let (mut process, request) = self.listing_host()?;
        process.send(&listed(request.request_id, kinds())).map_err(|error| error.to_string())?;
        Ok(request)
    }

    /// Lets a first host tell the kinds, and waits for the one that is to create the project.
    ///
    /// # Errors
    ///
    /// Returns what came instead.
    pub(crate) fn creating_host(&self) -> Result<CreatingHost, String> {
        self.tell_kinds()?;
        self.asked_to_create()
    }

    /// Waits for the host that is to create the project, after the kinds were told.
    ///
    /// # Errors
    ///
    /// Returns what came instead.
    pub(crate) fn asked_to_create(&self) -> Result<CreatingHost, String> {
        let (process, request) = self.next_host()?;
        if let MessageToHost::CreateProjectRequest(asked) = request {
            Ok(CreatingHost { process, request: asked })
        } else {
            Err(format!("unexpected request: {request:?}"))
        }
    }

    /// Returns whether no host is started although time passes.
    pub(crate) fn starts_no_host(&self) -> bool {
        self.settle();
        self.host.try_next_start().is_none()
    }

    /// Waits until no creation goes on, and returns the last one as a person reads it.
    pub(crate) fn ended(&self) -> Value {
        self.wait_until(|| self.last("result") != "running" && self.last("result") != Value::Null);
        self.settle();
        self.last_creation()
    }

    /// Returns the last creation as a person reads it, or null.
    pub(crate) fn last_creation(&self) -> Value {
        last_of(&self.shell.state(CREATIONS))
    }

    /// Returns the field `field` of the last creation, or null.
    pub(crate) fn last(&self, field: &str) -> Value {
        self.last_creation().get(field).cloned().unwrap_or_default()
    }

    /// Returns the path of the open solution.
    pub(crate) fn open_solution(&self) -> Option<PathBuf> {
        Some(PathBuf::from(self.shell.state("workspace.solution").get("path")?.as_str()?))
    }

    /// Closes the solution and opens it from its file, as a person does. From then on it has the solution folder of [`SOLUTION`], which the load that the shell
    /// begins with does not know.
    pub(crate) fn open_the_solution_again(&self) {
        self.shell.run("file.close-solution", &[]);
        self.shell.run("file.open-project-solution", &[("path", &self.shell.files.solution_path().to_string_lossy())]);
        self.settle();
    }

    /// Returns the names of the files of the open documents.
    pub(crate) fn documents(&self) -> Vec<String> {
        let state = self.shell.state("shell.documents");
        let name = |document: &Value| Path::new(document.get("path")?.as_str()?).file_name().map(|name| name.to_string_lossy().into_owned());
        state.get("documents").and_then(Value::as_array).map_or_else(Vec::new, |all| all.iter().filter_map(name).collect())
    }

    /// Returns the paths of everything below the folder `relative`.
    pub(crate) fn below(&self, relative: &str) -> Vec<String> {
        self.shell.files.everything_below(relative).into_keys().collect()
    }

    /// Returns whether the open solution, its file and what is open are as at the start.
    pub(crate) fn is_untouched(&self) -> bool {
        self.shell.solution_text() == SOLUTION && self.shell.projects() == ["App"] && self.open_solution() == Some(self.shell.files.solution_path())
    }

    /// Waits until a question is open, and returns its kind.
    pub(crate) fn wait_for_question(&self) -> Option<String> {
        self.wait_until(|| self.shell.question().is_some());
        self.shell.question().map(|(_, kind)| kind)
    }

    /// Gives `answer` to the open question for `origin`, and lets nothing that waits for other threads happen yet.
    pub(crate) fn answer(&self, origin: CommandOrigin, answer: &str) -> CommandOutcome {
        if origin == AGENT { self.shell.give_answer(true, answer) } else { self.shell.give_answer(false, answer) }
    }
}

/// A host that was asked to create a project, as the test plays it.
pub(crate) struct CreatingHost {
    /// The host.
    pub(crate) process: FakeHostProcess,
    /// What it was asked for.
    pub(crate) request: CreateProjectRequest,
}

impl CreatingHost {
    /// Returns the path of `relative`, which is written with `/`, in the project's folder.
    pub(crate) fn in_project(&self, relative: &str) -> String {
        joined(&self.request.project_folder, relative)
    }

    /// Returns the path of the project file.
    pub(crate) fn project_file(&self) -> String {
        self.in_project(&format!("{}.csproj", self.request.project_name))
    }

    /// Returns the path of the solution file, if a solution was asked for.
    pub(crate) fn solution_file(&self) -> Option<String> {
        self.request.solution.as_ref().map(|solution| joined(&solution.folder, &format!("{}.slnx", solution.name)))
    }

    /// Returns every file that an honest host plans: the project file, `Program.cs`, `Source/Part.cs`, and the solution file if one was asked for.
    pub(crate) fn files(&self) -> Vec<String> {
        let mut files = vec![self.project_file(), self.in_project("Program.cs"), self.in_project("Source/Part.cs")];
        files.extend(self.solution_file());
        files
    }

    /// Returns every folder that an honest host plans: those on the way to the project that are not there yet, the outer ones first, and `Source`.
    pub(crate) fn folders(&self) -> Vec<String> {
        let mut missing: Vec<String> = Path::new(&self.request.project_folder)
            .ancestors()
            .take_while(|folder| !folder.exists())
            .map(|folder| folder.to_string_lossy().into_owned())
            .collect();
        missing.reverse();
        missing.push(self.in_project("Source"));
        missing
    }

    /// Says that `files` and `folders` will be written.
    pub(crate) fn plan(&mut self, files: Vec<String>, folders: Vec<String>) {
        let plan = ProjectCreationPlannedNotification { request_id: self.request.request_id, files, folders };
        self.say(&MessageFromHost::ProjectCreationPlannedNotification(plan));
    }

    /// Says what an honest host plans.
    pub(crate) fn plan_honestly(&mut self) {
        let (files, folders) = (self.files(), self.folders());
        self.plan(files, folders);
    }

    /// Writes the files of an honest host.
    pub(crate) fn write(&self) {
        for file in self.files() {
            let text = if Some(&file) == self.solution_file().as_ref() { EMPTY_SOLUTION } else { "<Project Sdk=\"Microsoft.NET.Sdk\" />" };
            write_file(&file, text);
        }
    }

    /// Returns the outcome of an honest host, which left out `left_out_steps`.
    pub(crate) fn created(&self, left_out_steps: Vec<LeftOutStep>) -> CreateProjectOutcome {
        CreateProjectOutcome::Created {
            project_paths: vec![self.project_file()],
            solution_path: self.solution_file(),
            file_to_open: Some(self.in_project("Program.cs")),
            left_out_steps,
        }
    }

    /// Ends the request with `outcome`.
    pub(crate) fn respond(&mut self, outcome: CreateProjectOutcome) {
        let response = CreateProjectResponse { request_id: self.request.request_id, outcome };
        self.say(&MessageFromHost::CreateProjectResponse(response));
    }

    /// Does what an honest host does, from the plan to the response.
    pub(crate) fn create(&mut self) {
        self.plan_honestly();
        self.write();
        let outcome = self.created(Vec::new());
        self.respond(outcome);
    }

    /// Sends `message`. A client that no longer reads has given the creation up, which the test sees at the end.
    pub(crate) fn say(&mut self, message: &MessageFromHost) {
        drop(self.process.send(message));
    }

    /// Returns whether the host was asked to cancel its request.
    pub(crate) fn is_cancelled(&mut self) -> bool {
        self.process.is_closed();
        self.process.received().iter().any(|message| matches!(message, MessageToHost::CancelRequestNotification(_)))
    }
}

/// Writes `text` to the file `path`, whose folders are created. What cannot be written is missing at the end of the test.
pub(crate) fn write_file(path: &str, text: &str) {
    if let Some(folder) = Path::new(path).parent() {
        drop(fs::create_dir_all(folder));
    }
    drop(fs::write(path, text));
}

/// Returns the path of `relative`, which is written with `/`, in `folder`.
pub(crate) fn joined(folder: &str, relative: &str) -> String {
    relative.split('/').fold(PathBuf::from(folder), |path, part| path.join(part)).to_string_lossy().into_owned()
}

/// Returns what `outcome` said when nothing was started.
///
/// # Errors
///
/// Returns that text.
pub(crate) fn started(outcome: &CommandOutcome) -> Result<(), String> {
    if matches!(outcome, CommandOutcome::Started { .. }) { Ok(()) } else { Err(format!("nothing was started: {outcome:?} {}", failure(outcome))) }
}

/// Returns the last creation in `state`, as [`CREATIONS`] has them.
pub(crate) fn last_of(state: &Value) -> Value {
    state.get("creations").and_then(Value::as_array).and_then(|all| all.last().cloned()).unwrap_or_default()
}

/// Returns the message that lists `kinds`.
pub(crate) fn listed(request_id: RequestId, kinds: Vec<OfferedProjectKind>) -> MessageFromHost {
    let outcome = ListProjectKindsOutcome::Listed { sdk_version: "11.0.101".to_owned(), kinds, left_out_kind_count: 2 };
    MessageFromHost::ListProjectKindsResponse(ListProjectKindsResponse { request_id, outcome })
}

/// Returns the kinds that the hosts of the tests offer: a console program in two languages, of which F# comes first, and a kind for F# alone.
pub(crate) fn kinds() -> Vec<OfferedProjectKind> {
    vec![kind("River.Console", "F#", "console"), kind("River.Console", "C#", "console"), kind("River.Script", "F#", "script")]
}

/// Returns a kind with one edition, which has two frameworks and the option `Warm`.
fn kind(group: &str, language: &str, short_name: &str) -> OfferedProjectKind {
    let framework = |value: &str, name: &str| ProjectKindFramework { value: value.to_owned(), name: name.to_owned() };
    let warm = ProjectKindOption {
        name: "Warm".to_owned(),
        display_name: "Warm water".to_owned(),
        description: None,
        option_type: ProjectKindOptionType::YesNo,
        default_value: Some("false".to_owned()),
        is_required: false,
        usable_with: None,
    };
    OfferedProjectKind {
        group: group.to_owned(),
        language: Some(language.to_owned()),
        short_names: vec![short_name.to_owned(), format!("{short_name}-app")],
        name: format!("The kind {short_name}"),
        description: Some("What its author says.".to_owned()),
        labels: vec!["Common".to_owned()],
        suggested_name: Some("ConsoleApp1".to_owned()),
        editions: vec![ProjectKindEdition { frameworks: vec![framework("net10.0", ".NET 10.0"), framework("net11.0", ".NET 11.0")], options: vec![warm] }],
    }
}
