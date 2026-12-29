//! [`DebugLimitsShell`]: a workbench with files inside and outside the folders of an agent and with a debugger that is a fake, for the tests of what an agent may
//! do with breakpoints, the next statement and the exception settings.
//!
//! The specification names what the states hold and not yet how their fields are called. So the breakpoints are read here from every object of a state that has
//! a `line` and a `file` or `path`, and whether one is enabled from `enabled` or `isEnabled`.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui::{App, TestAppContext, VisualTestContext};
use rustide::Workbench;
use rustide_commands::{AgentAccess, CommandArguments, CommandId, CommandOrigin, CommandOutcome, PermissionNeed};
use rustide_csharp::register_csharp;
use rustide_debug_adapter::fixtures::{FakeDebugAdapter, FakeDebuggedProgram};
use rustide_host_protocol::StartTarget;
use rustide_testkit::link_folder;
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, LanguageHost, READ_THE_CLIPBOARD, RUN_PROGRAMS, StatePart, StateRegistry, fixtures::expect_other_threads,
};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{FakeHostProgram, FakeLanguageHost},
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::workbench::{git_that_reads_nothing, open_solution_as_a_person, open_window, wait_until_loaded};

/// How long a test waits for what other threads and programs do. It only keeps a broken test from hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(90);

/// An agent that was given no folders of its own: it may use the solution's folder.
pub(crate) const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Returns whether the state `id` shows an agent with `permissions` what a person has copied, whatever it is: that is what Read the Clipboard is for
/// (MCPOPTIONS-060, MENUBAR-064).
pub(crate) fn is_of_the_clipboard(id: &str, permissions: &[&'static str]) -> bool {
    id == "edit.clipboard-history" && permissions.contains(&READ_THE_CLIPBOARD.name)
}

/// What a command needs from an agent that runs programs.
pub(crate) const RUN_PROGRAMS_ALONE: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// What an agent is told about a file outside its folders (MCPOPTIONS-059).
pub(crate) const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// How everything begins that an agent is told about a command that was refused to it (MCPOPTIONS-043, MCPOPTIONS-059).
pub(crate) const REFUSED: &str = "This did not run.";

/// The state of what Diagnostic Tools have collected.
const COLLECTION: &str = "debug.diagnostic-tools";

/// The fields of [`COLLECTION`] that tell the time of the session: how long the program has run, and the stretch between the last two pauses, which is
/// selected.
const SESSION_TIMES: [&str; 3] = ["/sessionMilliseconds", "/selection/startMilliseconds", "/selection/endMilliseconds"];

/// The state with the breakpoints.
pub(crate) const BREAKPOINTS: &str = "debug.breakpoints";

/// The name of the file in the solution's folder.
pub(crate) const INSIDE: &str = "Pier.cs";

/// The text of the file in the solution's folder. Its lines 5, 6 and 7 are statements.
pub(crate) const INSIDE_TEXT: &str = "class Pier\n{\n    void Mend()\n    {\n        Lift();\n        Nail();\n        Paint();\n    }\n}\n";

/// The name of the file outside the folders of an agent, which no other text of these tests has.
pub(crate) const OUTSIDE: &str = "Zebra.cs";

/// The name of a file outside the folders of an agent that does not exist. It is as long as [`OUTSIDE`].
pub(crate) const MISSING: &str = "Okapi.cs";

/// The line of the one statement of the file outside, a number that no state holds for another reason. The states also hold the clock of the session in
/// milliseconds and texts with its thousandths, and names of temporary folders: a session is over long before it has run for so many milliseconds, and five
/// digits do not come together in such a name by chance. A much longer file makes the tests slow.
pub(crate) const OUTSIDE_LINE: u64 = 40_937;

/// [`OUTSIDE_LINE`] as the argument of a command.
pub(crate) const OUTSIDE_LINE_TEXT: &str = "40937";

/// The states with a list that can be long in a debugging session, each with the name of its list.
const LONG_LISTS: [(&str, &str); 10] = [
    ("debug.autos", "rows"),
    ("debug.call-stack", "frames"),
    ("debug.immediate", "lines"),
    ("debug.locals", "rows"),
    ("debug.quick-watch", "rows"),
    ("debug.watch-1", "rows"),
    ("debug.watch-2", "rows"),
    ("debug.watch-3", "rows"),
    ("debug.watch-4", "rows"),
    ("output.text", "lines"),
];

/// The most answers in which a long list is read. It only keeps a list that never comes to its end from hanging a test.
const MOST_PARTS: usize = 100;

/// A breakpoint as a state tells it: the name of its file, its line and whether it is enabled, when the state says so.
pub(crate) type ListedBreakpoint = (String, u64, Option<bool>);

/// The workbench with an open solution whose folder is `work`, and the folder `elsewhere` beside it, which no agent may use unless it is given the folder.
pub(crate) struct DebugLimitsShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The debugger of every session.
    pub(crate) fake_adapter: FakeDebugAdapter,
    /// What the application is made of.
    workbench: Workbench,
    /// The program that reads the projects and stands for the process of a build, when a session is to be started.
    _host: Option<FakeHostProgram>,
    /// The host of the language services, which answers nothing and never ends by itself.
    pub(crate) language_host: FakeLanguageHost,
    /// The folder that holds both folders; removed when the shell is dropped.
    root: TempDir,
}

impl DebugLimitsShell {
    /// Creates the files and opens the solution as a person. No program can be started.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::open(files()?, None)
    }

    /// Creates the files, opens the solution as a person and lets the person debug its program until it pauses for `reason`, as the protocol names it, at the
    /// statement in the line `line` of the file at `place` below the folder of both folders. The next statement has its mark then.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused_at(place: &str, line: u64, reason: &str) -> Result<(Self, FakeDebuggedProgram), String> {
        let root = files()?;
        let project = root.path().join("work").join("Zeta.csproj");
        let target = StartTarget { command: "Zeta.exe".to_owned(), arguments: Vec::new(), working_directory: "bin".to_owned(), is_console_program: true };
        let host = FakeHostProgram::reporting_programs(&[(&project, Some(target))])
            .and_then(FakeHostProgram::succeeding_at_builds)
            .map_err(|error| error.to_string())?;
        let shell = Self::open(root, Some(host))?;
        shell.lead_to(place, line);
        shell.fake_adapter.set_exception(secret_exception());
        if !shell.wait_until(|waiting| waiting.state("debug.startup-items").get("itemCount") == Some(&json!(1))) {
            return Err("the solution has no program that can be started".to_owned());
        }
        let starting = shell.run_as_a_person("debug.start", &[]);
        if !shell.wait_until(|waiting| waiting.fake_adapter.start_count() > 0) {
            return Err(format!("no debugger was started: {starting:?}"));
        }
        let program = shell.fake_adapter.next_program().ok_or("the debugger that was started has no program")?;
        if !shell.wait_until(|waiting| waiting.session_state() == "running") {
            return Err(format!("the program does not run: {}", shell.state("debug.session")));
        }
        program.pause(reason);
        if !shell.wait_until(|waiting| waiting.state("debug.next-statement").get("isMarked") == Some(&json!(true))) {
            return Err(format!("the next statement has no mark: {}", shell.state("debug.next-statement")));
        }
        shell.settle();
        Ok((shell, program))
    }

    /// Opens the solution in the folder `work` of `root`, with `host` as the program that reads the projects, or one that cannot be started. The language
    /// services have a host of their own that lives as long as the shell: `host` ends by itself, and the message about it would take the place of the one that
    /// a test waits for in the status bar.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn open(root: TempDir, host: Option<FakeHostProgram>) -> Result<Self, String> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let options = host.as_ref().map_or_else(
            || HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll")),
            FakeHostProgram::launch_options,
        );
        let fake_adapter = FakeDebugAdapter::answering();
        let workbench = context
            .update(|app| Workbench::create_with_debugger(app, options, git_that_reads_nothing(), fake_adapter.connector()))
            .map_err(|error| error.to_string())?;
        let language_host = FakeLanguageHost::default();
        context
            .update(|app| {
                LanguageHost::set(app, language_host.client());
                // C# keeps the host that there was when it was registered.
                register_csharp(app)
            })
            .map_err(|error| error.to_string())?;
        let opened = open_solution_as_a_person(&context, &root.path().join("work").join("Harbor.slnx"));
        if opened != CommandOutcome::Completed {
            return Err(format!("the solution does not open: {opened:?}"));
        }
        wait_until_loaded(&context, &workbench);
        let shell = Self { context, fake_adapter, workbench, _host: host, language_host, root };
        shell.settle();
        Ok(shell)
    }

    /// Opens the main window, lets it draw and returns it, or `None` when it did not open.
    pub(crate) fn open_window(&self) -> Option<VisualTestContext> {
        open_window(&self.context, &self.workbench)
    }

    /// Returns the path of `name`, whose parts are separated by slashes, below the folder that holds the folders `work` and `elsewhere`.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.root.path().to_path_buf(), |path, part| path.join(part))
    }

    /// Returns the path of `name` as [`Self::path`] does, as the argument of a command.
    pub(crate) fn argument(&self, name: &str) -> String {
        self.path(name).to_string_lossy().into_owned()
    }

    /// Returns the path of the file in the solution's folder, as the argument of a command.
    pub(crate) fn inside(&self) -> String {
        self.argument(&format!("work/{INSIDE}"))
    }

    /// Returns the path of the file outside the folders of an agent, as the argument of a command.
    pub(crate) fn outside(&self) -> String {
        self.argument(&format!("elsewhere/{OUTSIDE}"))
    }

    /// Makes the folder `link` of the solution's folder lead to the folder outside.
    ///
    /// # Errors
    ///
    /// Returns why it could not be linked.
    pub(crate) fn link_outside(&self) -> Result<(), String> {
        link_folder(&self.path("elsewhere"), &self.path("work/link")).map_err(|error| error.to_string())
    }

    /// Lets the debugger tell a frame at every pause from now on that is at the statement in the line `line` of the file at `place`, as [`Self::path`] takes
    /// it.
    pub(crate) fn lead_to(&self, place: &str, line: u64) {
        let source = json!({"name": "a name of the debugger", "path": self.argument(place)});
        let frame = json!({"id": 10, "name": "Harbor.Work()", "line": line, "column": 9, "endLine": line, "endColumn": 15, "moduleId": "m", "source": source});
        self.fake_adapter.set_frames(vec![frame]);
    }

    /// Lets everything that waits happen: what other threads do in a moment, and what waits for time to pass.
    pub(crate) fn settle(&self) {
        for _ in 0..5 {
            self.context.run_until_parked();
            thread::park_timeout(Duration::from_millis(2));
            self.context.executor().advance_clock(Duration::from_secs(2));
        }
        self.context.run_until_parked();
    }

    /// Waits until `is_met` holds, which depends on other threads and programs, and returns whether it ever does.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            self.context.run_until_parked();
            if is_met(self) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(5));
        }
    }

    /// Runs the command `id` with the arguments `pairs` of names and values for `origin` while exactly `permissions` are on, and lets what it started settle.
    pub(crate) fn run_for(&self, origin: CommandOrigin, permissions: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start_for(origin, permissions, id, pairs);
        self.settle();
        outcome
    }

    /// Runs the command `id` as [`Self::run_for`] does, and leaves what it started for later.
    pub(crate) fn start_for(&self, origin: CommandOrigin, permissions: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        self.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, origin, names_on, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app))
        })
    }

    /// Runs the command `id` with the arguments `pairs` as an agent without folders of its own, while exactly `permissions` are on.
    pub(crate) fn run_as_an_agent(&self, permissions: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.run_for(AGENT, permissions, id, pairs)
    }

    /// Runs the command `id` with the arguments `pairs` as a person does.
    pub(crate) fn run_as_a_person(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.run_for(CommandOrigin::User, &[], id, pairs)
    }

    /// Returns the name of every permission there is.
    pub(crate) fn every_permission(&self) -> Vec<&'static str> {
        self.context.read(|app| CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect())
    }

    /// Returns the names of the permissions that the user's settings have on.
    pub(crate) fn permissions_on(&self) -> Vec<&'static str> {
        self.context.read(|app| AgentPermissions::names_on(app).into_iter().collect())
    }

    /// Returns what an agent needs for the command `id` and the names of its arguments, or `None` when the command is not registered.
    pub(crate) fn registration(&self, id: &'static str) -> Option<(AgentAccess, Vec<&'static str>)> {
        let command = self.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)))?;
        Some((command.agent_access, command.parameters.iter().map(|parameter| parameter.name).collect()))
    }

    /// Returns the value of the state `state` as Rustide itself reads it for the person's window, as [`read_whole`] does.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| read_whole(app, state))
    }

    /// Returns the value of the state `state` as `origin` reads it, as [`read_whole`] does.
    pub(crate) fn state_for(&self, origin: CommandOrigin, state: &str) -> Value {
        self.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| read_whole(origin_app, state)))
    }

    /// Returns whether the clock of the session stands at a time that is told with the number `number`, which is below 1,000: the time itself, the start or the
    /// end of the stretch that is selected, or its length, which one millisecond of rounding can change. From a second on, a text has the thousandths as a
    /// number of their own. The clock stands still while the program is paused, so that a test that looks for `number` lets it pause again.
    pub(crate) fn has_time_with(&self, number: u64) -> bool {
        let collection = self.state(COLLECTION);
        let [now, start, end] = SESSION_TIMES.map(|field| collection.pointer(field).and_then(Value::as_u64).unwrap_or_default());
        let length = end.saturating_sub(start);
        [now, start, end, length.saturating_sub(1), length, length + 1].iter().any(|time| time % 1_000 == number)
    }

    /// Returns the registered states in which an agent reads `text` somewhere, whatever its capitals.
    pub(crate) fn states_telling_an_agent(&self, text: &str) -> Vec<&'static str> {
        let wanted = text.to_lowercase();
        let all: Vec<&'static str> = self.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
        all.into_iter().filter(|id| self.state_for(AGENT, id).to_string().to_lowercase().contains(&wanted)).collect()
    }

    /// Returns the breakpoints that there are, as the person's window shows them.
    pub(crate) fn breakpoints(&self) -> Vec<ListedBreakpoint> {
        listed_breakpoints(&self.state(BREAKPOINTS))
    }

    /// Returns the breakpoints that `origin` reads.
    pub(crate) fn breakpoints_for(&self, origin: CommandOrigin) -> Vec<ListedBreakpoint> {
        listed_breakpoints(&self.state_for(origin, BREAKPOINTS))
    }

    /// Waits until the breakpoints are `expected`, and returns those that there are in the end. Without a state of the breakpoints nothing is waited for.
    pub(crate) fn wait_for_breakpoints(&self, expected: &[ListedBreakpoint]) -> Vec<ListedBreakpoint> {
        if !self.state(BREAKPOINTS).is_null() {
            self.wait_until(|waiting| waiting.breakpoints() == expected);
        }
        self.breakpoints()
    }

    /// Returns what a refused command must leave as it is: the breakpoints, the exception settings, the session with its next statement, an open question, the
    /// documents and the permissions.
    pub(crate) fn left_alone(&self) -> (Vec<Value>, Vec<&'static str>) {
        let states = [BREAKPOINTS, "debug.exception-settings", "debug.session", "debug.next-statement", "shell.question", "shell.documents"];
        (states.iter().map(|state| self.state(state)).collect(), self.permissions_on())
    }

    /// Returns in which state the session is.
    fn session_state(&self) -> String {
        self.state("debug.session").get("state").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Returns the names of the files of the open documents, in the order of their tabs.
    pub(crate) fn open_files(&self) -> Vec<String> {
        let documents = self.state("shell.documents");
        let listed = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        listed.iter().filter_map(|document| document.get("path").and_then(Value::as_str)).map(file_name).collect()
    }

    /// Returns the name of the file of the active document, or an empty text when there is none.
    pub(crate) fn active_file(&self) -> String {
        self.state("shell.documents").get("active").and_then(Value::as_str).map_or_default(file_name)
    }
}

/// Returns the value of the state `state` as whoever `app` runs something for reads it, or null when it is not registered. One of [`LONG_LISTS`] has its whole
/// list, read in as many parts as it takes: an answer can hold fewer items than were asked for, and each part begins where the one before ended
/// (LONGSTATE-012). All parts belong to the same moment, and the other fields are those of the first.
pub(crate) fn read_whole(app: &App, state: &str) -> Value {
    let long_list = LONG_LISTS.iter().find(|(id, _)| *id == state && StateRegistry::is_long(app, state));
    let Some((_, list)) = long_list else { return StateRegistry::read(app, state).unwrap_or_default() };
    let read_from = |start| StateRegistry::read_part(app, state, StatePart::new(Some(start), Some(StatePart::MAXIMUM_COUNT))).unwrap_or_default();
    let mut whole = read_from(0);
    let Some(items) = whole.get_mut(list).and_then(Value::as_array_mut) else { return whole };
    for _ in 1..MOST_PARTS {
        let next = read_from(items.len()).get(list).and_then(Value::as_array).cloned().unwrap_or_default();
        if next.is_empty() {
            break;
        }
        items.extend(next);
    }
    whole
}

/// Creates the folders `work` and `elsewhere` with their files.
///
/// # Errors
///
/// Returns why something could not be written.
fn files() -> Result<TempDir, String> {
    let root = tempfile::tempdir().map_err(|error| error.to_string())?;
    let blank_lines = usize::try_from(OUTSIDE_LINE).unwrap_or_default().saturating_sub(5);
    let outside_text = format!("class Hidden\n{{\n    void Hide()\n    {{\n{}        Vanish();\n    }}\n}}\n", "\n".repeat(blank_lines));
    let texts = [
        ("work/Harbor.slnx", r#"<Solution><Project Path="Zeta.csproj" /></Solution>"#),
        ("work/Zeta.csproj", "<Project />"),
        ("work/Pier.cs", INSIDE_TEXT),
        ("work/Quay.cs", "class Quay\n{\n}\n"),
        ("elsewhere/Zebra.cs", outside_text.as_str()),
    ];
    for (name, text) in texts {
        let path = root.path().join(name);
        fs::create_dir_all(path.parent().unwrap_or(&path)).and_then(|()| fs::write(&path, text)).map_err(|error| error.to_string())?;
    }
    Ok(root)
}

/// Returns an exception as a debugger tells it, whose type, message and source only a program knows: each holds the word `giraffe`.
fn secret_exception() -> Value {
    json!({
        "breakMode": "unhandled", "description": "The giraffe has escaped", "exceptionId": "CLR/Harbor.GiraffeException",
        "details": {
            "evaluateName": "$exception", "formattedDescription": "**Harbor.GiraffeException**", "fullTypeName": "Harbor.GiraffeException",
            "message": "The giraffe has escaped", "source": "Giraffe.App", "stackTrace": "", "typeName": "GiraffeException"
        },
    })
}

/// Returns the last part of `path`, whichever separator it has.
fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}

/// Returns the breakpoints that `value` holds at any depth, sorted.
pub(crate) fn listed_breakpoints(value: &Value) -> Vec<ListedBreakpoint> {
    let mut found = Vec::new();
    collect_breakpoints(value, &mut found);
    found.sort();
    found
}

/// Adds the breakpoints that `value` holds at any depth to `found`.
fn collect_breakpoints(value: &Value, found: &mut Vec<ListedBreakpoint>) {
    let place = ["file", "path"].iter().find_map(|name| value.get(name)).and_then(Value::as_str);
    if let (Some(path), Some(line)) = (place, value.get("line").and_then(Value::as_u64)) {
        let is_enabled = ["enabled", "isEnabled"].iter().find_map(|name| value.get(name)).and_then(Value::as_bool);
        found.push((file_name(path), line, is_enabled));
    }
    for inner in value.as_array().into_iter().flatten().chain(value.as_object().into_iter().flat_map(|fields| fields.values())) {
        collect_breakpoints(inner, found);
    }
}

/// Returns `states` with a fixed text for the values of [`SESSION_TIMES`] in [`COLLECTION`], so that they can be compared between pauses. The clock of the
/// session runs on while the program does, so it stands at another time at each pause, by as much as the machine happens to need. Everything else of that state
/// stays, since it could tell something of the program.
pub(crate) fn without_session_times(mut states: Vec<(&'static str, Value)>) -> Vec<(&'static str, Value)> {
    for (_, collection) in states.iter_mut().filter(|(id, _)| *id == COLLECTION) {
        for field in SESSION_TIMES {
            if let Some(time) = collection.pointer_mut(field) {
                *time = json!("the time of the session");
            }
        }
    }
    states
}

/// Returns whether `value` holds the number `number` at any depth.
pub(crate) fn holds_number(value: &Value, number: u64) -> bool {
    let is_inside = value.as_array().is_some_and(|items| items.iter().any(|item| holds_number(item, number)));
    let is_in_a_field = value.as_object().is_some_and(|fields| fields.values().any(|field| holds_number(field, number)));
    value.as_u64() == Some(number) || is_inside || is_in_a_field
}

/// Returns the breakpoint in the line `line` of the file called `name`, as a state tells one that is enabled or not.
pub(crate) fn breakpoint(name: &str, line: u64, is_enabled: bool) -> ListedBreakpoint {
    (name.to_owned(), line, Some(is_enabled))
}

/// Returns whether `outcome` says that the command did what it does, at once or in what it started.
pub(crate) const fn is_done(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. })
}

/// Returns the message with which `outcome` says that the command failed, or an empty text for every other outcome: also for a command that is not implemented
/// or not registered.
pub(crate) fn failure(outcome: &CommandOutcome) -> &str {
    match outcome {
        CommandOutcome::Failed { message } => message,
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => "",
    }
}

/// Returns ways to write the path of the file `name` in the folder `elsewhere` of `root`, which all lead there and say so by themselves: as it is, with
/// segments that change nothing, with a separator twice, out of the solution's folder, and, where the system reads them as the same file, in other letters,
/// with the other separator, with the prefix of a whole path and with what the system drops from the end of a name.
pub(crate) fn whole_spellings(root: &Path, name: &str) -> Vec<String> {
    let folder = root.join("elsewhere").to_string_lossy().into_owned();
    let work = root.join("work").to_string_lossy().into_owned();
    let mut spellings = vec![
        format!("{folder}/{name}"),
        format!("{folder}/./{name}"),
        format!("{folder}//{name}"),
        format!("{work}/../elsewhere/{name}"),
        format!("{work}/no-such-folder/../../elsewhere/{name}"),
        format!("{work}-beside/{name}"),
    ];
    if cfg!(windows) {
        let plain = format!(r"{folder}\{name}");
        spellings.extend([
            plain.clone(),
            plain.to_uppercase(),
            plain.to_lowercase(),
            plain.replace('\\', "/"),
            format!(r"\\?\{plain}"),
            format!(r"\\.\{plain}"),
            format!("{plain}."),
            format!("{plain}::$DATA"),
        ]);
    }
    spellings
}
