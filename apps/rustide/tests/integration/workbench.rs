//! Integration tests for [`Workbench`]: start-up, key bindings in the main window, opening a solution by command,
//! the navigation history across the Solution Explorer and the text editor, what the save commands write to disk from
//! either of them, and searching in the Solution Explorer.

use std::{
    cell::Cell,
    env,
    error::Error,
    fs,
    io::{self, BufRead as _, BufReader, Write as _},
    net::{Ipv4Addr, TcpStream},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use rustide::{Workbench, assets_folder, main_window_bounds, open_main_window, start_desktop};
use rustide_automation::{AutomationEndpoint, AutomationRequest, AutomationResponse, RunOutcome, answer_request, listen_for_automation, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_containers_window::container_engine_clients;
use rustide_csharp::register_csharp;
use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_git::{GitServiceOptions, RepositoryReading, fixtures::FakeRepositoryReader};
use rustide_host_protocol::MessageToHost;
use rustide_platform::FolderWatch;
use rustide_process_diagnostics::fixtures::{FakeHeapRuntime, FakeHeapStep};
use rustide_testkit::Override;
use rustide_user_interface::{
    CommandDispatcher, ExitProgress, LanguageHost, SettingsRegistry, SolutionService, StateRegistry, StatusMessage, ToolWindowId, exit_progress, exit_rustide,
    exit_works,
    fixtures::{expect_other_threads, with_mcp_on},
};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{
        FakeHostProgram, FakeLanguageHost, FakeMemoryProfiler, FakeSolutionLoad, SampleSolutionFolder, SolutionFileFixture, SolutionFileOverrides,
        persons_clearance,
    },
};

/// How long a test waits for the state to say that files were saved. It only keeps a broken test from hanging.
const SAVE_LIMIT: Duration = Duration::from_secs(60);

/// Every state that the built-in features register, in the order in which the registry lists them.
const STATES: &[&str] = &[
    "bookmarks.window",
    "breakpoints.window",
    "build.configuration-manager",
    "build.configurations",
    "build.projects",
    "build.status",
    "call-stack.window",
    "code-coverage.file",
    "code-coverage.results",
    "code-coverage.risk-hotspots",
    "code-coverage.window",
    "comparison.active",
    "comparison.files",
    "containers.details",
    "containers.window",
    "debug.autos",
    "debug.breakpoint-settings",
    "debug.breakpoints",
    "debug.call-stack",
    "debug.console",
    "debug.diagnostic-events",
    "debug.diagnostic-memory",
    "debug.diagnostic-processor",
    "debug.diagnostic-tools",
    "debug.exception",
    "debug.exception-settings",
    "debug.immediate",
    "debug.launch-profiles",
    "debug.locals",
    "debug.memory-profiler",
    "debug.next-statement",
    "debug.programs",
    "debug.quick-watch",
    "debug.session",
    "debug.starts",
    "debug.startup-items",
    "debug.startup-page",
    "debug.threads",
    "debug.value-at-pointer",
    "debug.watch-1",
    "debug.watch-2",
    "debug.watch-3",
    "debug.watch-4",
    "diagnostic-tools.window",
    "edit.clipboard-history",
    "editor.agent-commands",
    "editor.bookmarks",
    "editor.formatting",
    "editor.previewed-changes",
    "editor.rename",
    "error-list.entries",
    "error-list.window",
    "exception-settings.window",
    "files.unfinished-saves",
    "files.unsaved-work",
    "find-in-files.results",
    "find-in-files.results-window",
    "find-in-files.results-windows",
    "find-in-files.search",
    "find-in-files.window",
    "git.annotations",
    "git.branch-dialog",
    "git.branches",
    "git.changed-files",
    "git.changes",
    "git.commit-files",
    "git.history",
    "git.identity",
    "git.merge-editor",
    "git.remotes",
    "git.repositories",
    "git.repository",
    "git.stashes",
    "git.tags",
    "go-to-all",
    "mcp.connections",
    "mcp.permissions",
    "memory-profiler.allocations",
    "memory-profiler.graph",
    "memory-profiler.rows",
    "memory-profiler.values",
    "new-project.additions",
    "new-project.creations",
    "new-project.dialog",
    "new-project.kinds",
    "options.settings",
    "options.window",
    "output.text",
    "packages.installed",
    "packages.projects",
    "packages.restore",
    "packages.rows",
    "packages.sources",
    "packages.text",
    "packages.versions",
    "packages.window",
    "processes.window",
    "project-properties.pages",
    "quick-find.boxes",
    "quick-find.incremental-search",
    "reference-list",
    "shell.docking",
    "shell.documents",
    "shell.menus",
    "shell.navigation-history",
    "shell.question",
    "shell.recentSolutions",
    "shell.redo-steps",
    "shell.second-toolbar",
    "shell.status-bar",
    "shell.taskbar-button",
    "shell.toolbar",
    "shell.undo-steps",
    "solution-explorer.file-operations",
    "solution-explorer.new-item",
    "solution-explorer.references",
    "solution-explorer.tree",
    "symbol-results.window",
    "symbol-results.windows",
    "task-list.entries",
    "task-list.window",
    "test-box",
    "test-explorer.run",
    "test-explorer.tests",
    "test-explorer.window",
    "workspace.solution",
];

/// Returns launch options whose language host cannot start, so loading a solution needs no .NET.
fn host_that_cannot_start() -> HostLaunchOptions {
    HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"))
}

/// Returns the options of a Git service whose reads never end, so that no test starts the Git of this computer or depends on its configuration.
pub(crate) fn git_that_reads_nothing() -> GitServiceOptions {
    let (watch, events, _) = FolderWatch::with_reporter();
    GitServiceOptions::new(Arc::new(FakeRepositoryReader::default())).with_folder_watch(watch, events)
}

/// Returns the value of a state response, or `None` for any other response.
fn state_value(response: AutomationResponse) -> Option<serde_json::Value> {
    match response {
        AutomationResponse::State { value, .. } => Some(value),
        AutomationResponse::Commands { .. } | AutomationResponse::CommandRun { .. } | AutomationResponse::States { .. } | AutomationResponse::Error { .. } => {
            None
        }
    }
}

/// Waits until the solution of `workbench` has loaded: its tree exists and nothing is loading.
pub(crate) fn wait_until_loaded(context: &TestAppContext, workbench: &Workbench) {
    let (signal, done) = async_channel::bounded::<()>(1);
    let is_loaded = |service: &SolutionService| service.tree().is_some() && !service.is_loading();
    if context.read(|app| is_loaded(workbench.solution.read(app))) {
        return;
    }
    let _subscription = context.update(|app| {
        app.observe(&workbench.solution, move |service, observer_app| {
            if is_loaded(service.read(observer_app)) {
                signal.close();
            }
        })
    });
    context.executor().allow_parking();
    let _closed = context.foreground_executor().block_test(done.recv());
}

/// Opens the solution at `path` as a person does with File > Open, which needs no permission (ADR 0006, point 2), and lets what it started settle.
pub(crate) fn open_solution_as_a_person(context: &TestAppContext, path: &Path) -> CommandOutcome {
    let arguments = CommandArguments::default().with("path", path.to_string_lossy());
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new("file.open-project-solution"), &arguments, app));
    context.run_until_parked();
    outcome
}

#[test]
fn create_when_called_should_register_the_built_in_features_once() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let first = context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing()).map(|_| ()));
    let second = context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing()).map(|_| ()));

    // Assert
    assert!(first.is_ok(), "first: {first:?}");
    assert!(second.is_err());
    let states: Vec<&str> = context.read(StateRegistry::states).into_iter().map(|(id, _)| id).collect();
    assert_eq!(states, STATES);
    assert_eq!(context.read(StatusMessage::text).as_ref(), StatusMessage::READY);
}

/// The seam of the debugging tests: a workbench whose debugger is the one the test gives has every built-in feature, and making it starts no debugger.
/// That a debugging session talks to that debugger is tested where the sessions are.
#[test]
fn create_with_debugger_when_called_should_register_the_built_in_features_and_start_no_debugger() {
    // Arrange
    let context = TestAppContext::single();
    let fake_adapter = FakeDebugAdapter::answering();
    expect_other_threads(&context);

    // Act
    let created =
        context.update(|app| Workbench::create_with_debugger(app, host_that_cannot_start(), git_that_reads_nothing(), fake_adapter.connector()).map(|_| ()));

    // Assert
    assert!(created.is_ok(), "created: {created:?}");
    let states: Vec<&str> = context.read(StateRegistry::states).into_iter().map(|(id, _)| id).collect();
    assert_eq!(states, STATES);
    assert!(context.read(|app| CommandDispatcher::command(app, CommandId::new("debug.start")).is_some()), "the start command is registered");
    assert_eq!(fake_adapter.start_count(), 0);
}

/// The seam of the tests that profile a made-up program: such a workbench has every built-in feature, starts no profiler before one is needed, and then lists
/// the programs of the profiler that the test gives in place of those that run on this computer (MEMPROF-011).
#[test]
fn create_with_debugger_and_profiler_when_the_memory_profiler_is_opened_should_list_the_programs_of_the_given_one() {
    // Arrange
    let context = TestAppContext::single();
    expect_other_threads(&context);
    let (fake_adapter, computer) = (FakeDebugAdapter::answering(), FakeMemoryProfiler::new());
    computer.add_program(4242, "Zeta", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    let (start_count, profiler) = (Rc::new(Cell::new(0)), computer.start());
    let counted = Rc::clone(&start_count);
    let start_profiler = move || {
        counted.set(counted.get() + 1);
        profiler
    };

    // Act
    let created = context.update(|app| {
        let git_options = git_that_reads_nothing();
        Workbench::create_with_debugger_and_profiler(app, host_that_cannot_start(), git_options, fake_adapter.connector(), start_profiler).map(|_| ())
    });
    let started_at_first = start_count.get();
    let opened = context.update(|app| CommandDispatcher::run(CommandId::new("debug.memory-profiler"), &CommandArguments::default(), app));
    let programs = || {
        let rows = context.read(|app| StateRegistry::read(app, "memory-profiler.rows")).unwrap_or_default();
        rows.get("rows").and_then(serde_json::Value::as_array).cloned().unwrap_or_default()
    };
    let deadline = Instant::now() + SAVE_LIMIT;
    while programs().is_empty() && Instant::now() < deadline {
        context.run_until_parked();
        thread::park_timeout(Duration::from_millis(5));
    }

    // Assert
    assert!(created.is_ok(), "created: {created:?}");
    let states: Vec<&str> = context.read(StateRegistry::states).into_iter().map(|(id, _)| id).collect();
    assert_eq!(states, STATES);
    assert_eq!((started_at_first, opened, start_count.get()), (0, CommandOutcome::Completed, 1));
    let listed = programs();
    assert_eq!(listed.len(), 1, "only the program of the given profiler is listed");
    assert!(listed.first().is_some_and(|row| row.to_string().contains("Zeta") && row.to_string().contains("4242")), "{listed:?}");
    assert_eq!(fake_adapter.start_count(), 0);
}

/// Covers CONTAINERS-090 and CONTAINERS-102: the four settings that switch a question of the Containers window off are on at first and for the user only,
/// so that no agent can take a question away. The other two only change what the list shows: the grouping is harmless for agents, and the display format,
/// which no control of a page shows yet (CONTAINERS-091), is given without a page and for the user only until it has one.
#[test]
fn answer_request_when_the_settings_are_read_should_leave_the_questions_of_the_containers_window_to_the_user() {
    // Arrange
    let context = TestAppContext::single();
    let created = context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing()).map(|_| ()));
    let cases = [
        ("containers.confirm-before-pruning-containers", serde_json::json!(true), true),
        ("containers.confirm-before-pruning-images", serde_json::json!(true), true),
        ("containers.confirm-before-removing-a-container", serde_json::json!(true), true),
        ("containers.confirm-before-removing-an-image", serde_json::json!(true), true),
        ("containers.display-string-format", serde_json::json!(""), true),
        ("containers.group-by-compose-project", serde_json::json!(true), false),
    ];

    // Act
    let settings = read_state(&context, "options.settings");

    // Assert
    let entry_of = |name: &str| {
        let is_named = |entry: &&serde_json::Value| entry.get("name").and_then(serde_json::Value::as_str) == Some(name);
        settings.as_array().into_iter().flatten().find(is_named).cloned().unwrap_or_default()
    };
    assert!(created.is_ok(), "created: {created:?}");
    for (name, default, is_for_user_only) in cases {
        let entry = entry_of(name);
        assert_eq!(entry.get("default"), Some(&default), "{name}: {entry}");
        assert_eq!(entry.get("value"), Some(&default), "{name}: {entry}");
        assert_eq!(entry.get("isForUserOnly"), Some(&serde_json::json!(is_for_user_only)), "{name}: {entry}");
    }
    let display_format = entry_of("containers.display-string-format");
    assert_eq!(display_format.get("page").filter(|page| !page.is_null()), None, "the display format has a page: {display_format}");
}

#[test]
fn open_main_window_when_shortcuts_are_pressed_should_run_their_commands_where_they_apply() {
    // Arrange
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    context.update(|app| {
        let bounds = main_window_bounds(app, false);
        open_main_window(app, &workbench, bounds);
    });
    context.run_until_parked();
    let window_handle = context.windows().into_iter().next().expect("the main window is open");
    let mut window = VisualTestContext::from_window(window_handle, &context);
    window.run_until_parked();

    // Act
    window.simulate_keystrokes("ctrl-[ s");
    let global = window.update(|_, app| StatusMessage::text(app));
    window.simulate_keystrokes("alt-enter");
    let in_explorer = window.update(|_, app| StatusMessage::text(app));
    window.update(|window, app| {
        window.blur(app);
        StatusMessage::set(app, StatusMessage::READY);
    });
    window.simulate_keystrokes("alt-enter");
    let outside_explorer = window.update(|_, app| StatusMessage::text(app));

    // Assert
    assert_eq!(global.as_ref(), "Sync with Active Document is not available in Rustide yet.");
    assert_eq!(in_explorer.as_ref(), "Only the properties of projects can be shown. Select a project.");
    assert_eq!(outside_explorer.as_ref(), StatusMessage::READY);
}

#[test]
fn answer_request_when_a_solution_is_opened_by_path_should_show_it_in_the_states() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create_with(SolutionFileOverrides {
        name: Override::Fixed("Sample".to_owned()),
        solution_folders: Override::Fixed(vec![("docs".to_owned(), vec!["readme.md".to_owned()])]),
    });
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    let path = solution_file.path().display().to_string();

    // Act
    let opened = open_solution_as_a_person(&context, solution_file.path());
    wait_until_loaded(&context, &workbench);
    let solution = context.update(|app| answer_request(AutomationRequest::ReadState { state: "workspace.solution".to_owned(), start: None, count: None }, app));
    let tree = context.update(|app| answer_request(AutomationRequest::ReadState { state: "solution-explorer.tree".to_owned(), start: None, count: None }, app));

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    let solution_value = state_value(solution).expect("the solution state is registered");
    assert_eq!(solution_value.get("name").and_then(serde_json::Value::as_str), Some("Sample"));
    assert_eq!(solution_value.get("path").and_then(serde_json::Value::as_str), Some(path.as_str()));
    let tree_value = state_value(tree).expect("the tree state is registered");
    let texts: Vec<&str> = tree_value
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .map_or_else(Vec::new, |rows| rows.iter().filter_map(|row| row.get("text").and_then(serde_json::Value::as_str)).collect());
    assert_eq!(texts.get(1), Some(&"docs"));
}

#[test]
fn assets_folder_when_called_should_name_an_assets_folder() {
    // Act
    let folder = assets_folder();

    // Assert
    assert!(folder.ends_with("assets") || env::var_os("RUSTIDE_ASSETS_PATH").is_some());
}

/// Covers MCPOPTIONS-011 and MCPOPTIONS-012 for a start with MCP on: agents can attach as soon as the settings were read.
#[test]
fn start_desktop_when_called_should_open_the_window_the_solution_and_the_automation_endpoint() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let endpoint_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let endpoint_file = endpoint_folder.path().join("endpoint.json");
    let settings_folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(settings_folder.path().join("settings.json"), "{\"mcp.enabled\": true}").expect("the settings can be written");

    // Act
    let started = context.update(|app| {
        SettingsRegistry::start(app, Some(settings_folder.path().to_path_buf()));
        let bounds = main_window_bounds(app, false);
        start_desktop(app, Some(solution_file.path().to_path_buf()), &endpoint_file, bounds, git_that_reads_nothing())
    });
    let workbench = started.expect("the desktop starts");
    wait_until_loaded(&context, &workbench);
    context.run_until_parked();
    let unwritable = context.update(|app| {
        let bounds = main_window_bounds(app, false);
        start_desktop(app, None, &endpoint_folder.path().join("missing").join("endpoint.json"), bounds, git_that_reads_nothing()).map(|_| ())
    });

    // Assert
    assert_eq!(context.windows().len(), 1);
    assert_eq!(AutomationEndpoint::read(&endpoint_file).map(|endpoint| endpoint.token.len()), Ok(32));
    assert_eq!(
        context.read(|app| workbench.solution.read(app).session().map(|session| session.solution().path().to_path_buf())).as_deref(),
        Some(solution_file.path())
    );
    assert!(unwritable.is_err(), "a second start registers everything twice");
}

/// Covers BUILD-005, SECTX-006 and NOTDONE-006: an agent reads through automation which rows a person sees in red, and Build Solution is none of them any more.
#[test]
fn answer_request_when_the_solution_node_is_selected_should_show_which_build_rows_work() {
    // Arrange
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let opened = open_solution_as_a_person(&context, solution_file.path());
    wait_until_loaded(&context, &workbench);
    let before = state_value(
        context.update(|app| answer_request(AutomationRequest::ReadState { state: "solution-explorer.tree".to_owned(), start: None, count: None }, app)),
    )
    .unwrap_or_default();
    let solution_key = before
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("kind") == Some(&serde_json::json!("Solution"))))
        .and_then(|row| row.get("key"))
        .and_then(serde_json::Value::as_str)
        .map_or_else(String::new, str::to_owned);
    let select = AutomationRequest::RunCommand {
        command: "solution-explorer.select-node".to_owned(),
        arguments: [("node".to_owned(), solution_key)].into_iter().collect(),
    };
    let selected = context.update(|app| answer_request(select, app));

    // Act
    let tree = context.update(|app| answer_request(AutomationRequest::ReadState { state: "solution-explorer.tree".to_owned(), start: None, count: None }, app));

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(matches!(selected, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "selected: {selected:?}");
    let tree_value = state_value(tree).unwrap_or_default();
    let menu = tree_value.get("contextMenu").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let row_of = |command: &str| menu.iter().find(|row| row.get("command") == Some(&serde_json::json!(command))).cloned().unwrap_or_default();
    let build_solution = row_of("build.build-solution");
    let shown = ["label", "shortcut", "isEnabled", "isImplemented"].map(|key| build_solution.get(key).cloned().unwrap_or_default());
    let expected = [serde_json::json!("Build Solution"), serde_json::json!("F6"), serde_json::json!(true), serde_json::json!(true)];
    assert_eq!(shown, expected, "tree: {tree_value}");
    assert_eq!(row_of("solution-explorer.rebuild-solution").get("isImplemented"), Some(&serde_json::json!(true)), "tree: {tree_value}");
    let started = context.update(|app| CommandDispatcher::run(CommandId::new("build.build-solution"), &CommandArguments::default(), app));
    assert_eq!(started, CommandOutcome::Started { operation: 1 }, "the row's command builds");
}

/// Opens an empty solution in `folder` as a person, so that an agent may use the files there (MCPOPTIONS-059), and waits for it to load.
///
/// # Errors
///
/// Returns why the solution's file could not be written, or the outcome of the command when it did not open it.
pub(crate) fn open_solution_in(context: &TestAppContext, workbench: &Workbench, folder: &Path) -> Result<(), String> {
    let path = folder.join("Sample.slnx");
    fs::write(&path, "<Solution />").map_err(|error| error.to_string())?;
    let outcome = open_solution_as_a_person(context, &path);
    if outcome != CommandOutcome::Completed {
        return Err(format!("{outcome:?}"));
    }
    wait_until_loaded(context, workbench);
    Ok(())
}

/// Opens the file at `path` as an agent does that was given `folder` when its program was started (MCPOPTIONS-059), with no solution open. The agent has a
/// connection of its own, whose first line says which folders it was given.
///
/// # Errors
///
/// Returns why the connection failed.
fn open_file_as_an_agent_with(context: &TestAppContext, folder: &Path, path: &Path) -> Result<AutomationResponse, Box<dyn Error>> {
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let endpoint = listen_for_automation(client)?;
    let (port, token) = (endpoint.port, endpoint.token);
    let connect = serde_json::json!({ "type": "connect", "body": { "folders": [folder] } });
    let open = serde_json::json!({ "type": "runCommand", "body": { "command": "file.open-file", "arguments": { "path": path } } });
    let (sender, receiver) = async_channel::bounded(1);
    let agent = thread::spawn(move || {
        let exchange = || {
            let mut connection = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
            write!(connection, "{token}\n{connect}\n{open}\n")?;
            BufReader::new(connection).lines().take(2).collect::<io::Result<Vec<String>>>()
        };
        let _is_sent = sender.send_blocking(exchange()).is_ok();
    });
    context.executor().allow_parking();
    let answers = context.foreground_executor().block_test(receiver.recv())??;
    let _joined = agent.join();
    context.run_until_parked();
    Ok(serde_json::from_str(answers.last().ok_or("nothing was answered")?)?)
}

/// Runs the command `command` with the arguments `pairs` of names and values, as automation does, and lets what it
/// started settle.
pub(crate) fn run_command(context: &TestAppContext, command: &str, pairs: &[(&str, &str)]) -> AutomationResponse {
    let arguments = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let response = context.update(|app| answer_request(AutomationRequest::RunCommand { command: command.to_owned(), arguments }, app));
    context.run_until_parked();
    response
}

/// Returns the value of the state `state`, as automation reads it, or `null` when it is not registered.
pub(crate) fn read_state(context: &TestAppContext, state: &str) -> serde_json::Value {
    state_value(context.update(|app| answer_request(AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }, app)))
        .unwrap_or_default()
}

/// Returns the key of the Solution Explorer row whose text is `text` in the tree state `tree`.
pub(crate) fn tree_row_key(tree: &serde_json::Value, text: &str) -> String {
    tree.get("rows")
        .and_then(serde_json::Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("text") == Some(&serde_json::json!(text))))
        .and_then(|row| row.get("key"))
        .and_then(serde_json::Value::as_str)
        .map_or_else(String::new, str::to_owned)
}

/// Opens a solution holding the solution folder `docs` with the file `readme.md` in `workbench`, waits for it to load,
/// expands `docs` and returns the keys of `docs` and `readme.md`.
fn open_solution_with_a_readme(context: &TestAppContext, workbench: &Workbench, solution_fixture: &mut SolutionFileFixture) -> (String, String) {
    let solution_file = solution_fixture.create_with(SolutionFileOverrides {
        solution_folders: Override::Fixed(vec![("docs".to_owned(), vec!["readme.md".to_owned()])]),
        ..SolutionFileOverrides::default()
    });
    assert_eq!(open_solution_as_a_person(context, solution_file.path()), CommandOutcome::Completed);
    wait_until_loaded(context, workbench);
    let docs = tree_row_key(&read_state(context, "solution-explorer.tree"), "docs");
    run_command(context, "solution-explorer.expand-node", &[("node", &docs)]);
    let readme = tree_row_key(&read_state(context, "solution-explorer.tree"), "readme.md");
    (docs, readme)
}

/// Covers ADR 0006, points 1 to 3, and MCPOPTIONS-022 (operator, 2026-12-18): an agent can neither open nor close a solution, nor load projects, whether a
/// solution is open or not. Nothing opens, the open one stays, and the person is not asked for a file.
#[test]
fn answer_request_when_an_agent_opens_or_closes_a_solution_should_refuse_and_leave_everything_as_it_was() {
    // Arrange
    let mut solution_fixture = SolutionFileFixture::default();
    let person_solution = solution_fixture.create();
    let agent_solution = solution_fixture.create();
    let (person_path, agent_path) = (person_solution.path().display().to_string(), agent_solution.path().display().to_string());
    let by_path = |path: &str| vec![("path".to_owned(), path.to_owned())];
    let requests = [
        ("file.open-project-solution", by_path(&agent_path)),
        ("file.open-project-solution", by_path(&person_path)),
        ("file.open-project-solution", Vec::new()),
        ("file.open-folder", Vec::new()),
        ("file.open-workspace", Vec::new()),
        ("file.open-web-site", Vec::new()),
        ("file.close-solution", Vec::new()),
        ("solution-explorer.reload-project", Vec::new()),
        ("solution-explorer.load-direct-dependencies", Vec::new()),
        ("solution-explorer.load-entire-dependency-tree", Vec::new()),
    ];

    for is_open in [false, true] {
        let context = TestAppContext::single();
        let workbench =
            context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
        if is_open {
            assert_eq!(open_solution_as_a_person(&context, person_solution.path()), CommandOutcome::Completed);
            wait_until_loaded(&context, &workbench);
            context.run_until_parked();
        }
        let everything = || {
            let states = ["workspace.solution", "solution-explorer.tree", "shell.documents"].map(|state| read_state(&context, state));
            (states, context.read(|app| workbench.solution.read(app).is_loading()))
        };
        let before = everything();

        for (command, arguments) in &requests {
            // Act
            let request = AutomationRequest::RunCommand { command: (*command).to_owned(), arguments: arguments.iter().cloned().collect() };
            let status = context.read(StatusMessage::text);
            let response = context.update(|app| answer_request(request, app));
            let (at_once, status_after) = (everything(), context.read(StatusMessage::text));
            context.run_until_parked();

            // Assert
            let AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } = &response else {
                panic!("{command} {arguments:?} with a solution open: {is_open}: {response:?}")
            };
            assert!(
                message.contains("did not run") && message.contains("Open Solutions") && message.contains("Only the user can turn"),
                "{command}: {message}"
            );
            // Only compared at once: later the language host, which cannot start here, reports that in the status bar at a time of its own.
            assert_eq!(status_after, status, "{command} {arguments:?}");
            assert_eq!(at_once, before, "{command} {arguments:?}");
            assert_eq!(everything(), before, "{command} {arguments:?}, later");
        }
        let open_path = before.0.first().and_then(|solution| solution.get("path")).and_then(serde_json::Value::as_str);
        assert_eq!(open_path, is_open.then_some(person_path.as_str()));
        assert!(!context.did_prompt_for_paths());
    }
}

/// Covers ADR 0006, point 1: File > Open > File shows a solution or a project file as text, so it is no way around the permission to open solutions.
#[test]
fn answer_request_when_an_agent_opens_a_solution_or_project_file_as_a_file_should_show_its_text_and_load_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    for name in ["Other.slnx", "Other.sln", "Other.slnf", "Other.csproj"] {
        let context = TestAppContext::single();
        let workbench =
            context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
        let path = folder.path().join(name);
        fs::write(&path, "<Solution />\n").expect("the file can be written");

        // Act
        let opened = open_file_as_an_agent_with(&context, folder.path(), &path).expect("the agent can connect");

        // Assert
        assert!(matches!(opened, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{name}: {opened:?}");
        assert_eq!(read_state(&context, "shell.documents").get("active"), Some(&serde_json::json!(path.display().to_string())), "{name}");
        assert_eq!(read_state(&context, "workspace.solution"), serde_json::Value::Null, "{name}");
        assert!(!context.read(|app| workbench.solution.read(app).is_loading()), "{name}");
    }
}

/// Covers NAVHIST-024 (operator, 2026-12-18): opening a file from the Solution Explorer records the Solution Explorer
/// with the item selected there, then the opened document.
#[test]
fn answer_request_when_a_file_is_opened_from_the_solution_explorer_should_record_the_explorer_then_the_document() {
    // Arrange
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    let mut solution_fixture = SolutionFileFixture::default();
    let (_, readme) = open_solution_with_a_readme(&context, &workbench, &mut solution_fixture);
    run_command(&context, "solution-explorer.select-node", &[("node", &readme)]);

    // Act
    let opened = run_command(&context, "solution-explorer.open", &[]);

    // Assert
    assert!(matches!(opened, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "opened: {opened:?}");
    let history = read_state(&context, "shell.navigation-history");
    let rows = history.get("rows").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    assert_eq!(rows.len(), 2, "history: {history}");
    let document = rows.first().cloned().unwrap_or_default();
    assert_eq!(document.get("kind"), Some(&serde_json::json!("document")), "history: {history}");
    assert_eq!(document.get("text"), Some(&serde_json::json!("readme.md: Line: 1")));
    assert_eq!(document.get("isCurrent"), Some(&serde_json::json!(true)));
    let explorer = rows.get(1).cloned().unwrap_or_default();
    assert_eq!(explorer.get("kind"), Some(&serde_json::json!("toolWindow")), "history: {history}");
    assert_eq!(explorer.get("toolWindow"), Some(&serde_json::json!("solution-explorer")));
    assert_eq!(explorer.get("selectedItem"), Some(&serde_json::json!(readme)));
    assert_eq!(explorer.get("text"), Some(&serde_json::json!("Solution Explorer")), "NAVHIST-012: a tool window's row is its title");
}

/// Covers NAVHIST-024 and NAVHIST-030: going back to the Solution Explorer's place activates it and selects the item
/// that was selected there again.
#[test]
fn answer_request_when_navigating_back_to_the_solution_explorer_should_activate_it_and_select_its_item_again() {
    // Arrange
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    let mut solution_fixture = SolutionFileFixture::default();
    let (docs, readme) = open_solution_with_a_readme(&context, &workbench, &mut solution_fixture);
    run_command(&context, "solution-explorer.select-node", &[("node", &readme)]);
    run_command(&context, "solution-explorer.open", &[]);
    run_command(&context, "solution-explorer.select-node", &[("node", &docs)]);

    // Act
    let navigated = run_command(&context, "view.navigate-backward", &[]);

    // Assert
    assert!(matches!(navigated, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "navigated: {navigated:?}");
    let docking = read_state(&context, "shell.docking");
    assert_eq!(docking.get("active"), Some(&serde_json::json!("solution-explorer")), "docking: {docking}");
    let tree = read_state(&context, "solution-explorer.tree");
    assert_eq!(tree.get("selectedNode"), Some(&serde_json::json!(readme)), "tree: {tree}");
}

/// Covers NAVHIST-024: activating a tool window with its keyboard shortcut records a place for it.
#[test]
fn answer_request_when_the_solution_explorer_is_activated_should_record_a_place_for_it_after_the_document() {
    // Arrange
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    open_solution_in(&context, &workbench, folder.path()).expect("the solution opens");
    let notes = folder.path().join("Notes.txt");
    fs::write(&notes, "first line\n").expect("the file can be written");
    run_command(&context, "file.open-file", &[("path", &notes.display().to_string())]);

    // Act
    let activated = run_command(&context, "view.solution-explorer", &[]);

    // Assert
    assert!(matches!(activated, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "activated: {activated:?}");
    let history = read_state(&context, "shell.navigation-history");
    let texts: Vec<&str> = history
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .map_or_else(Vec::new, |rows| rows.iter().filter_map(|row| row.get("text").and_then(serde_json::Value::as_str)).collect());
    assert_eq!(texts, ["Solution Explorer", "Notes.txt: first line"], "history: {history}");
    assert_eq!(history.pointer("/rows/0/isCurrent"), Some(&serde_json::json!(true)));
}

/// Covers NAVHIST-037: opening a solution empties the history.
#[test]
fn answer_request_when_a_solution_is_opened_should_empty_the_navigation_history() {
    // Arrange
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    open_solution_in(&context, &workbench, folder.path()).expect("the solution opens");
    let notes = folder.path().join("Notes.txt");
    fs::write(&notes, "first line\n").expect("the file can be written");
    run_command(&context, "file.open-file", &[("path", &notes.display().to_string())]);
    run_command(&context, "view.solution-explorer", &[]);
    let before = read_state(&context, "shell.navigation-history");
    let mut solution_fixture = SolutionFileFixture::default();

    // Act
    open_solution_with_a_readme(&context, &workbench, &mut solution_fixture);

    // Assert
    let rows_before = before.get("rows").and_then(serde_json::Value::as_array).map_or(0, Vec::len);
    assert_eq!(rows_before, 2, "two places were recorded first: {before}");
    let after = read_state(&context, "shell.navigation-history");
    assert_eq!(after.get("rows"), Some(&serde_json::json!([])), "history: {after}");
}

/// The text every file of a [`SavingSolution`] holds on disk before anything is saved.
const ORIGINAL: &str = "original\n";

/// What [`change_files`] types at the start of a file.
const TYPED: &str = "changed ";

/// A solution on disk with a solution folder and two projects, open in a workbench.
pub(crate) struct SavingSolution {
    /// The solution file, `Sample.slnx`.
    solution: PathBuf,
    /// `readme.md`, in the solution folder `docs`.
    readme: PathBuf,
    /// `guide.md`, in the solution folder `docs`.
    guide: PathBuf,
    /// The project file `App/App.csproj`.
    project: PathBuf,
    /// `App/notes.txt`, a file of the project `App`.
    pub(crate) notes: PathBuf,
    /// `Lib/tool.txt`, a file of the project `Lib`.
    tool: PathBuf,
    /// `outside.txt`, which belongs to nothing in the solution.
    outside: PathBuf,
    /// The folder that holds the files; removed when the value is dropped.
    _folder: tempfile::TempDir,
    /// The program that tells which files the projects hold.
    _host: FakeHostProgram,
    /// The language host of the open documents, which answers nothing.
    _language_host: FakeLanguageHost,
}

impl SavingSolution {
    /// Returns every file of the solution that a test changes, and the one outside it.
    const fn files(&self) -> [&PathBuf; 7] {
        [&self.solution, &self.readme, &self.guide, &self.project, &self.notes, &self.tool, &self.outside]
    }

    /// Returns the names of the files that hold what [`change_files`] typed, read from the disk.
    fn written(&self) -> Vec<String> {
        self.files().into_iter().filter(|path| is_written(path)).filter_map(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned()).collect()
    }
}

/// Writes a [`SavingSolution`], opens it in a new workbench and waits for it to load.
///
/// # Errors
///
/// Returns why the files, the programs or the workbench could not be made, or that the solution did not open.
pub(crate) fn open_saving_solution(context: &TestAppContext) -> Result<(Workbench, SavingSolution), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let path = |relative: &str| relative.split('/').fold(folder.path().to_path_buf(), |joined, part| joined.join(part));
    let (solution, project, library) = (path("Sample.slnx"), path("App/App.csproj"), path("Lib/Lib.csproj"));
    let (notes, tool) = (path("App/notes.txt"), path("Lib/tool.txt"));
    let (readme, guide, outside) = (path("readme.md"), path("guide.md"), path("outside.txt"));
    fs::create_dir_all(path("App"))?;
    fs::create_dir_all(path("Lib"))?;
    for file in [&project, &library, &notes, &tool, &readme, &guide, &outside] {
        fs::write(file, ORIGINAL)?;
    }
    let folder_rows = "<Folder Name=\"/docs/\"><File Path=\"readme.md\" /><File Path=\"guide.md\" /></Folder>";
    let project_rows = "<Project Path=\"App/App.csproj\" /><Project Path=\"Lib/Lib.csproj\" />";
    fs::write(&solution, format!("<Solution>{folder_rows}{project_rows}</Solution>\n"))?;
    let host = FakeHostProgram::reporting(&[(&project, vec![&notes]), (&library, vec![&tool])])?;
    let language_host = FakeLanguageHost::default();
    expect_other_threads(context);
    let workbench = context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing()))?;
    context.update(|app| LanguageHost::set(app, language_host.client()));
    let opened = open_solution_as_a_person(context, &solution);
    if opened != CommandOutcome::Completed {
        return Err(format!("the solution did not open: {opened:?}").into());
    }
    wait_until_loaded(context, &workbench);
    let files = SavingSolution { solution, readme, guide, project, notes, tool, outside, _folder: folder, _host: host, _language_host: language_host };
    Ok((workbench, files))
}

/// Opens each of `paths` in the text editor and types [`TYPED`] at its start; the last one is then the active document.
fn change_files(context: &TestAppContext, paths: &[&PathBuf]) {
    for path in paths {
        run_command(context, "file.open-file", &[("path", &path.display().to_string())]);
        run_command(context, "editor.insert-text", &[("text", TYPED)]);
    }
}

/// Shows the Solution Explorer, which gives it the focus, and selects the row whose text starts with `text`, as clicking the
/// row does. The rows of the solution folder `docs` are shown first. Returns the key of the row, empty when there is none.
pub(crate) fn click_explorer_row(context: &TestAppContext, text: &str) -> String {
    let docs = tree_row_key(&read_state(context, "solution-explorer.tree"), "docs");
    run_command(context, "solution-explorer.expand-node", &[("node", &docs)]);
    let tree = read_state(context, "solution-explorer.tree");
    let rows = tree.get("rows").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let row_text = rows.iter().filter_map(|row| row.get("text").and_then(serde_json::Value::as_str)).find(|shown| shown.starts_with(text)).unwrap_or_default();
    let key = tree_row_key(&tree, row_text);
    run_command(context, "view.solution-explorer", &[]);
    run_command(context, "solution-explorer.select-node", &[("node", &key)]);
    key
}

/// Returns whether the file at `path` holds what [`change_files`] typed, read from the disk.
fn is_written(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| text.starts_with(TYPED))
}

/// Returns whether the open document at `path` has unsaved changes, or `None` when it is not open.
fn has_unsaved_changes(context: &TestAppContext, path: &Path) -> Option<bool> {
    let documents = read_state(context, "shell.documents");
    let path = serde_json::json!(path.to_string_lossy());
    documents.get("documents")?.as_array()?.iter().find(|document| document.get("path") == Some(&path))?.get("isDirty")?.as_bool()
}

/// Waits until the state `shell.documents` says that none of the open documents at `paths` has unsaved changes, where an agent reads how its save went
/// (FILECMD-045).
fn wait_until_saved(context: &TestAppContext, paths: &[&PathBuf]) {
    let deadline = Instant::now() + SAVE_LIMIT;
    while paths.iter().any(|path| has_unsaved_changes(context, path) != Some(false)) {
        assert!(Instant::now() < deadline, "not every file was saved: {}", read_state(context, "shell.documents"));
        thread::park_timeout(Duration::from_millis(5));
        context.run_until_parked();
    }
}

/// Returns whether the toolbar button that runs `command` is enabled.
fn is_button_enabled(context: &TestAppContext, command: &str) -> Option<bool> {
    let toolbar = read_state(context, "shell.toolbar");
    toolbar.as_array()?.iter().find(|entry| entry.get("command") == Some(&serde_json::json!(command)))?.get("isEnabled")?.as_bool()
}

/// Returns the paths of the open documents in tab order, and the active one's.
fn tabs(context: &TestAppContext) -> (Vec<String>, Option<String>) {
    let documents = read_state(context, "shell.documents");
    let paths = documents
        .get("documents")
        .and_then(serde_json::Value::as_array)
        .map_or_else(Vec::new, |open| open.iter().filter_map(|document| document.get("path").and_then(serde_json::Value::as_str).map(str::to_owned)).collect());
    (paths, documents.get("active").and_then(serde_json::Value::as_str).map(str::to_owned))
}

/// Covers FILECMD-021 and EDITOR-080: in a document, Save Selected Items writes the active document only.
#[test]
fn answer_request_when_save_is_run_in_a_document_should_write_the_active_document_only() {
    // Arrange
    let context = TestAppContext::single();
    let (_workbench, files) = open_saving_solution(&context).expect("the solution opens");
    click_explorer_row(&context, "guide.md");
    change_files(&context, &[&files.guide, &files.readme]);

    // Act
    let saved = run_command(&context, "file.save", &[]);

    // Assert
    assert!(matches!(saved, AutomationResponse::CommandRun { outcome: RunOutcome::Started { .. } }), "saved: {saved:?}");
    wait_until_saved(&context, &[&files.readme]);
    assert_eq!((is_written(&files.readme), has_unsaved_changes(&context, &files.readme)), (true, Some(false)));
    assert_eq!((is_written(&files.guide), has_unsaved_changes(&context, &files.guide)), (false, Some(true)), "still selected, but the document is in use");
}

/// Covers FILECMD-020, FILECMD-022, FILECMD-025 and the edge case of another changed document being active: with the
/// Solution Explorer focused, the selected file is written and named, and the tabs and the selection stay.
#[test]
fn answer_request_when_save_is_run_in_the_solution_explorer_should_write_the_selected_file_only() {
    // Arrange
    let context = TestAppContext::single();
    let (_workbench, files) = open_saving_solution(&context).expect("the solution opens");
    change_files(&context, &[&files.guide, &files.readme]);
    let guide_key = click_explorer_row(&context, "guide.md");
    let tabs_before = tabs(&context);
    let menus = read_state(&context, "shell.menus");

    // Act
    let saved = run_command(&context, "file.save", &[]);

    // Assert
    assert!(matches!(saved, AutomationResponse::CommandRun { outcome: RunOutcome::Started { .. } }), "saved: {saved:?}");
    wait_until_saved(&context, &[&files.guide]);
    assert_eq!((is_written(&files.guide), has_unsaved_changes(&context, &files.guide)), (true, Some(false)));
    assert_eq!((is_written(&files.readme), has_unsaved_changes(&context, &files.readme)), (false, Some(true)));
    assert_eq!(tabs(&context), tabs_before, "saving opens, closes and activates nothing");
    assert_eq!(read_state(&context, "solution-explorer.tree").get("selectedNode"), Some(&serde_json::json!(guide_key)));
    let file_rows = menus.pointer("/0/rows").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let save_row = file_rows.iter().find(|row| row.get("command") == Some(&serde_json::json!("file.save"))).cloned().unwrap_or_default();
    assert_eq!(save_row.get("label"), Some(&serde_json::json!("Save guide.md")), "the File menu named it: {save_row}");
}

/// Covers FILECMD-022: a project saves its own file and its changed documents, and the solution those of everything in it;
/// a changed document of another project, or outside the solution, is not saved.
#[test]
fn answer_request_when_a_project_or_the_solution_is_selected_should_save_the_changed_files_in_it_only() {
    // Arrange
    let cases = [
        ("a project", "App", vec!["App.csproj", "notes.txt"]),
        ("another project", "Lib", vec!["tool.txt"]),
        ("the solution", "Solution ", vec!["Sample.slnx", "readme.md", "App.csproj", "notes.txt", "tool.txt"]),
    ];

    for (case, row, expected) in cases {
        let context = TestAppContext::single();
        let (_workbench, files) = open_saving_solution(&context).expect("the solution opens");
        change_files(&context, &[&files.project, &files.solution, &files.notes, &files.tool, &files.readme, &files.outside]);
        click_explorer_row(&context, row);

        // Act
        let saved = run_command(&context, "file.save", &[]);

        // Assert
        assert!(matches!(saved, AutomationResponse::CommandRun { outcome: RunOutcome::Started { .. } }), "case: {case}: {saved:?}");
        wait_until_saved(&context, &files.files().into_iter().filter(|path| expected.iter().any(|name| path.ends_with(name))).collect::<Vec<_>>());
        assert_eq!(files.written(), expected, "case: {case}");
        assert_eq!(has_unsaved_changes(&context, &files.outside), Some(true), "case: {case}");
    }
}

/// Covers FILECMD-022 and FILECMD-023: with the Solution Explorer focused, the command is enabled, and runs, exactly when it
/// would save at least one file. A solution folder saves nothing, whatever is changed in it.
#[test]
fn answer_request_when_the_selected_item_changes_should_enable_save_exactly_when_it_would_save_a_file() {
    // Arrange
    let cases: [(&str, &str, &[&str], bool); 7] = [
        ("a solution folder with a changed file", "docs", &["readme.md"], false),
        ("a project while only other files are changed", "App", &["readme.md", "tool.txt", "outside.txt", "Sample.slnx"], false),
        ("a project with a changed file", "App", &["notes.txt"], true),
        ("a project whose own file is changed", "App", &["App.csproj"], true),
        ("the solution while only an outside file is changed", "Solution ", &["outside.txt"], false),
        ("the solution with a changed file in a project", "Solution ", &["tool.txt"], true),
        ("the solution with a changed file in a solution folder", "Solution ", &["readme.md"], true),
    ];

    for (case, row, changed, expected) in cases {
        let context = TestAppContext::single();
        let (_workbench, files) = open_saving_solution(&context).expect("the solution opens");
        let changed_files: Vec<&PathBuf> =
            files.files().into_iter().filter(|path| path.file_name().is_some_and(|name| changed.iter().any(|wanted| name == *wanted))).collect();
        change_files(&context, &changed_files);
        let key = click_explorer_row(&context, row);
        let is_enabled = is_button_enabled(&context, "file.save");

        // Act
        let saved = run_command(&context, "file.save", &[]);

        // Assert
        assert_eq!(changed_files.len(), changed.len(), "case: {case}: every file is found");
        assert_ne!(key, "", "case: {case}: the row is shown");
        assert_eq!(is_enabled, Some(expected), "case: {case}");
        assert_eq!(matches!(saved, AutomationResponse::CommandRun { outcome: RunOutcome::Started { .. } }), expected, "case: {case}: {saved:?}");
        wait_until_saved(&context, if expected { &changed_files } else { &[] });
        assert_eq!(files.written().is_empty(), !expected, "case: {case}: written: {:?}", files.written());
    }
}

/// Covers FILECMD-030 and EDITOR-080: Save All writes every changed document, the project and the solution file and
/// one outside the solution included, and writes no unchanged one.
#[test]
fn answer_request_when_save_all_is_run_should_write_every_changed_document_and_no_unchanged_one() {
    // Arrange
    let context = TestAppContext::single();
    let (_workbench, files) = open_saving_solution(&context).expect("the solution opens");
    run_command(&context, "file.open-file", &[("path", &files.guide.display().to_string())]);
    change_files(&context, &[&files.project, &files.solution, &files.notes, &files.outside]);
    let written_by_another_program = "written by another program\n";
    fs::write(&files.guide, written_by_another_program).expect("the file can be written");
    click_explorer_row(&context, "docs");

    // Act
    let saved = run_command(&context, "file.save-all", &[]);

    // Assert
    assert!(matches!(saved, AutomationResponse::CommandRun { outcome: RunOutcome::Started { .. } }), "saved: {saved:?}");
    wait_until_saved(&context, &[&files.project, &files.solution, &files.notes, &files.outside]);
    for path in [&files.project, &files.solution, &files.notes, &files.outside] {
        assert_eq!((is_written(path), has_unsaved_changes(&context, path)), (true, Some(false)), "{}", path.display());
    }
    assert_eq!(fs::read_to_string(&files.guide).ok().as_deref(), Some(written_by_another_program), "an unchanged document is not written");
}

/// Covers FILECMD-035 and FILECMD-040: a file that cannot be written keeps its unsaved changes, the status bar names it,
/// and the other files are written.
#[test]
fn answer_request_when_a_file_cannot_be_written_should_keep_it_changed_name_it_and_write_the_others() {
    // Arrange
    let context = TestAppContext::single();
    let (_workbench, files) = open_saving_solution(&context).expect("the solution opens");
    change_files(&context, &[&files.guide, &files.readme, &files.notes]);
    fs::remove_file(&files.readme).expect("the file can be removed");
    fs::create_dir_all(&files.readme).expect("a folder can take its place, so the file cannot be written");

    // Act
    run_command(&context, "file.save-all", &[]);

    // Assert
    assert_eq!(has_unsaved_changes(&context, &files.readme), Some(true));
    assert_eq!((is_written(&files.guide), has_unsaved_changes(&context, &files.guide)), (true, Some(false)));
    assert_eq!((is_written(&files.notes), has_unsaved_changes(&context, &files.notes)), (true, Some(false)));
    let status = read_state(&context, "shell.status-bar");
    let text = status.get("text").and_then(serde_json::Value::as_str).unwrap_or_default();
    assert!(text.contains("readme.md") && !text.contains("guide.md") && !text.contains("notes.txt"), "the one file not saved is named: {text}");
}

/// Covers FILECMD-005 and FILECMD-020: Ctrl+S, pressed after Ctrl+W, S gave the Solution Explorer the focus, saves the
/// file selected there.
#[test]
fn simulate_keystrokes_when_ctrl_s_is_pressed_in_the_solution_explorer_should_write_the_selected_file_only() {
    // Arrange
    let context = TestAppContext::single();
    let (workbench, files) = open_saving_solution(&context).expect("the solution opens");
    context.update(|app| {
        let bounds = main_window_bounds(app, false);
        open_main_window(app, &workbench, bounds);
    });
    context.run_until_parked();
    let window_handle = context.windows().into_iter().next().expect("the main window is open");
    let mut window = VisualTestContext::from_window(window_handle, &context);
    click_explorer_row(&context, "guide.md");
    change_files(&context, &[&files.guide, &files.readme]);

    // Act
    window.simulate_keystrokes("ctrl-w s");
    window.simulate_keystrokes("ctrl-s");
    window.run_until_parked();

    // Assert
    assert_eq!((is_written(&files.guide), has_unsaved_changes(&context, &files.guide)), (true, Some(false)));
    assert_eq!((is_written(&files.readme), has_unsaved_changes(&context, &files.readme)), (false, Some(true)));
}

/// An agent that reads the tree while the next one is built gets the latest finished one at once, and does not make the
/// build run in its place.
#[test]
fn answer_request_when_the_next_tree_is_being_built_should_show_the_latest_finished_tree_at_once() {
    // Arrange
    let mut context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    let load = FakeSolutionLoad::new("Sample", 3);
    workbench.solution.update(&mut context, |service, service_context| service.open_load(load.load(), service_context));
    load.read_solution();
    context.run_until_parked();
    load.evaluate_project(0);
    context.run_until_parked();
    let finished = read_state(&context, "solution-explorer.tree");
    load.evaluate_project(1);
    let waiting_builds = || context.dispatcher.scheduler().pending_task_counts().1;
    while waiting_builds() == 0 && context.executor().tick() {}
    let waiting_before = waiting_builds();

    // Act
    let during = read_state(&context, "solution-explorer.tree");

    // Assert
    let solution = read_state(&context, "workspace.solution");
    assert_eq!(during, finished, "the tree an agent reads is the latest finished one");
    assert!(waiting_before > 0, "evaluating a project starts a build in the background");
    assert_eq!(waiting_builds(), waiting_before, "reading neither runs a build nor starts one");
    assert_eq!(solution.get("isLoading"), Some(&serde_json::json!(true)), "solution: {solution}");
    assert_eq!(solution.pointer("/projects/1/state"), Some(&serde_json::json!("loaded")), "the solution's own state is current: {solution}");
    context.run_until_parked();
    let after = read_state(&context, "solution-explorer.tree");
    let expansion = |state: &serde_json::Value, text: &str| {
        let rows = state.get("rows").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
        rows.into_iter().find(|row| row.get("text") == Some(&serde_json::json!(text))).and_then(|row| row.get("expansion").cloned())
    };
    assert_eq!(expansion(&finished, "Project000"), Some(serde_json::json!("collapsed")), "the first project is loaded: {finished}");
    assert_eq!(expansion(&finished, "Project001"), Some(serde_json::json!("none")), "the second project is not: {finished}");
    assert_eq!(expansion(&after, "Project001"), Some(serde_json::json!("collapsed")), "the next tree shows it: {after}");
}

/// Opens the main window of `workbench`, lets it draw and returns it, or `None` when it did not open.
pub(crate) fn open_window(context: &TestAppContext, workbench: &Workbench) -> Option<VisualTestContext> {
    context.update(|app| {
        let bounds = main_window_bounds(app, false);
        open_main_window(app, workbench, bounds);
    });
    context.run_until_parked();
    let window_handle = context.windows().into_iter().next()?;
    Some(VisualTestContext::from_window(window_handle, context))
}

/// Returns what the Solution Explorer's state says about the search in `field`.
fn search_state(context: &TestAppContext, field: &str) -> serde_json::Value {
    read_state(context, "solution-explorer.tree").pointer(&format!("/search/{field}")).cloned().unwrap_or_default()
}

/// Covers SESEARCH-020, SESEARCH-021, SESEARCH-046 and SESEARCH-050: from the editor, Ctrl+;, a name and Enter twice open the first match, which can then be
/// typed in. Only opening it records places.
#[test]
fn simulate_keystrokes_when_a_name_is_searched_and_enter_pressed_twice_should_open_the_first_match_in_the_editor() {
    // Arrange
    let context = TestAppContext::single();
    let (workbench, files) = open_saving_solution(&context).expect("the solution opens");
    let mut window = open_window(&context, &workbench).expect("the main window opens");
    run_command(&context, "file.open-file", &[("path", &files.outside.display().to_string())]);
    let place_count = || read_state(&context, "shell.navigation-history").get("rows").and_then(serde_json::Value::as_array).map_or(0, Vec::len);

    // Act
    window.simulate_keystrokes("ctrl-;");
    let places_before = place_count();
    window.simulate_input("guide");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let (results_for, places_after_search) = (search_state(&context, "resultsFor"), place_count());
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    window.simulate_input("x");

    // Assert
    assert_eq!(results_for, serde_json::json!("guide"));
    assert_eq!(places_after_search, places_before, "the first match is selected without recording a place");
    assert_eq!(tabs(&context).1, Some(files.guide.display().to_string()));
    assert_eq!(has_unsaved_changes(&context, &files.guide), Some(true), "the editor has the focus, so the letter was typed there");
    assert_eq!((search_state(&context, "text"), search_state(&context, "resultsFor")), (serde_json::json!("guide"), serde_json::json!("guide")));
}

/// Covers SESEARCH-053 and FILECMD-020: Ctrl+S in the search box saves the item selected in the results.
#[test]
fn simulate_keystrokes_when_ctrl_s_is_pressed_in_the_search_box_should_write_the_selected_file_only() {
    // Arrange
    let context = TestAppContext::single();
    let (workbench, files) = open_saving_solution(&context).expect("the solution opens");
    let mut window = open_window(&context, &workbench).expect("the main window opens");
    change_files(&context, &[&files.guide, &files.readme]);
    window.simulate_keystrokes("ctrl-;");
    window.simulate_input("guide");
    window.simulate_keystrokes("enter");
    window.run_until_parked();

    // Act
    window.simulate_keystrokes("ctrl-s");
    window.run_until_parked();

    // Assert
    assert_eq!((is_written(&files.guide), has_unsaved_changes(&context, &files.guide)), (true, Some(false)));
    assert_eq!((is_written(&files.readme), has_unsaved_changes(&context, &files.readme)), (false, Some(true)));
    assert_eq!(search_state(&context, "text"), serde_json::json!("guide"));
}

/// Covers SETOOL-018, SESEARCH-094 and SESEARCH-096 in the main window: Home and Back are clicked while the user types in the editor, which keeps the focus.
#[test]
fn simulate_click_when_home_and_back_are_clicked_from_the_editor_should_change_the_tree_and_leave_the_focus_in_the_editor() {
    // Arrange
    let context = TestAppContext::single();
    let (workbench, files) = open_saving_solution(&context).expect("the solution opens");
    let mut window = open_window(&context, &workbench).expect("the main window opens");
    window.simulate_keystrokes("ctrl-;");
    window.simulate_input("guide");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let places_before = read_state(&context, "shell.navigation-history");
    let mut click_button = |selector: &'static str| {
        let button = window.debug_bounds(selector).expect("the button is drawn");
        window.simulate_click(button.center(), Modifiers::none());
        window.run_until_parked();
    };

    // Act
    click_button("solution-explorer.home-button");
    let at_home = (search_state(&context, "text"), search_state(&context, "resultsFor"));
    click_button("solution-explorer.back-button");

    // Assert
    let after_back = (search_state(&context, "text"), search_state(&context, "resultsFor"));
    let places_after = read_state(&context, "shell.navigation-history");
    window.simulate_input("x");
    assert_eq!(at_home, (serde_json::json!(""), serde_json::Value::Null));
    assert_eq!(after_back, (serde_json::json!("guide"), serde_json::json!("guide")));
    assert_eq!(places_after, places_before, "nothing is recorded in the navigation history");
    assert_eq!(has_unsaved_changes(&context, &files.guide), Some(true), "the letter was typed in the editor");
    assert_eq!(search_state(&context, "text"), serde_json::json!("guide"), "and not in the search box");
}

/// Covers SESEARCH-095 and SESEARCH-055: a search that Navigate Backward clears is ahead in the search history, and Forward shows it without moving through
/// the navigation history.
#[test]
fn answer_request_when_navigating_back_cleared_the_search_should_let_forward_show_it_again() {
    // Arrange
    let context = TestAppContext::single();
    let (_workbench, _files) = open_saving_solution(&context).expect("the solution opens");
    click_explorer_row(&context, "guide.md");
    run_command(&context, "solution-explorer.open", &[]);
    run_command(&context, "solution-explorer.search-for", &[("text", "notes")]);
    run_command(&context, "view.navigate-backward", &[]);
    let cleared = ["resultsFor", "back", "forward"].map(|field| search_state(&context, field));
    let places_before = read_state(&context, "shell.navigation-history");

    // Act
    let response = run_command(&context, "solution-explorer.forward", &[]);

    // Assert
    let notes = serde_json::json!({ "kind": "search", "text": "notes" });
    assert_eq!(cleared, [serde_json::Value::Null, serde_json::Value::Null, notes]);
    assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "response: {response:?}");
    assert_eq!(search_state(&context, "resultsFor"), serde_json::json!("notes"));
    assert_eq!(search_state(&context, "back"), serde_json::json!({ "kind": "fullTree" }));
    assert_eq!(read_state(&context, "shell.navigation-history"), places_before);
}

/// Covers SETREE-034 in the application: the project file opens as text, also of a project that failed to load, and opening one that is gone says what opening
/// any file that is gone says.
#[test]
fn answer_request_when_a_project_file_is_edited_should_show_its_text_or_say_why_not_as_for_any_file() {
    // Arrange: no language host starts, so neither project can be loaded.
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (kept, gone) = (folder.path().join("Kept.csproj"), folder.path().join("Gone.csproj"));
    let solution = folder.path().join("Sample.slnx");
    fs::write(&kept, ORIGINAL).expect("the project file can be written");
    fs::write(&solution, "<Solution><Project Path=\"Kept.csproj\" /><Project Path=\"Gone.csproj\" /></Solution>").expect("the solution file can be written");
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    let opened = open_solution_as_a_person(&context, &solution);
    wait_until_loaded(&context, &workbench);
    let tree = read_state(&context, "solution-explorer.tree");
    let rows = tree.get("rows").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let key = |name: &str| {
        let row = rows.iter().find(|row| row.get("text").and_then(serde_json::Value::as_str).is_some_and(|text| text.starts_with(name)));
        row.and_then(|row| row.get("key")).and_then(serde_json::Value::as_str).unwrap_or_default().to_owned()
    };
    let document = |path: &Path| {
        let documents = read_state(&context, "shell.documents");
        let all = documents.get("documents").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
        let shown = all.iter().find(|document| document.get("path") == Some(&serde_json::json!(path.to_string_lossy()))).cloned().unwrap_or_default();
        (shown.get("state").cloned().unwrap_or_default(), context.read(StatusMessage::text))
    };

    // Act
    let editing = run_command(&context, "solution-explorer.edit-project-file", &[("node", &key("Kept"))]);
    let (kept_state, _) = document(&kept);
    context.update(|app| StatusMessage::set(app, "nothing yet".to_owned()));
    let editing_gone = run_command(&context, "solution-explorer.edit-project-file", &[("node", &key("Gone"))]);
    let by_project = document(&gone);
    run_command(&context, "window.close-document", &[("path", &gone.to_string_lossy())]);
    context.update(|app| StatusMessage::set(app, "nothing yet".to_owned()));
    let opening_gone = run_command(&context, "file.open-file", &[("path", &gone.to_string_lossy())]);
    let by_path = document(&gone);

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(matches!(editing, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "response: {editing:?}");
    assert_eq!(kept_state.get("text"), Some(&serde_json::json!(ORIGINAL)), "state: {kept_state}");
    assert_eq!(editing_gone, opening_gone);
    assert_eq!(by_project, by_path, "a file that is gone looks the same and gives the same message");
}

/// Covers SESEARCH-017 and ADR 0004 in the application: an option turned on right before Rustide exits is on when it starts again.
#[test]
fn create_when_the_settings_were_started_should_remember_the_search_option_from_one_run_to_the_next() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let settings_folder = folder.path().join("Rustide");
    let start = || {
        let context = TestAppContext::single();
        let created = context.update(|app| {
            SettingsRegistry::start(app, Some(settings_folder.clone()));
            Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing()).map(|_| ())
        });
        context.run_until_parked();
        (context, created)
    };
    let is_on = |context: &TestAppContext| search_state(context, "options/1/isOn");
    let (first, first_created) = start();
    let at_first = is_on(&first);
    let response = run_command(&first, "solution-explorer.search-within-external-items", &[]);
    first.executor().set_block_on_ticks(10_000..=10_000);
    first.quit();

    // Act
    let (second, second_created) = start();

    // Assert
    let names: Vec<&str> = second.read(SettingsRegistry::settings).into_iter().map(|(name, _)| name).collect();
    assert!(first_created.is_ok() && second_created.is_ok(), "{first_created:?}, {second_created:?}");
    assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "response: {response:?}");
    assert_eq!((at_first, is_on(&second)), (serde_json::json!(false), serde_json::json!(true)));
    assert!(names.contains(&"solution-explorer.search-within-external-items"), "names: {names:?}");
}

/// Covers EXITING-010, EXITING-011 and GITBASE-095 in the application: the features say what they finish, and a solution that is open, with a repository that
/// is being read, gives them nothing to wait for.
#[test]
fn exit_rustide_when_a_solution_is_open_should_end_without_a_pause() {
    // Arrange
    let context = TestAppContext::single();
    let settings_folder = tempfile::tempdir().expect("a temporary folder can be created");
    context.update(|app| SettingsRegistry::start(app, Some(settings_folder.path().to_path_buf())));
    let workbench = context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is new");
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    open_solution_as_a_person(&context, solution_file.path());
    wait_until_loaded(&context, &workbench);
    let exits_at = context.executor().now();

    // Act
    context.update(exit_rustide);
    context.run_until_parked();

    // Assert
    let works = context.read(exit_works);
    let names: Vec<&str> = works.iter().map(|(name, _)| *name).collect();
    assert!(["Build", "Git", "Settings"].iter().all(|name| names.contains(name)), "{names:?}");
    assert!(works.iter().all(|(_, limit)| *limit <= Duration::from_secs(10)), "{works:?}");
    assert_eq!((context.read(exit_progress), context.executor().now()), (ExitProgress::Ended, exits_at));
}

/// Covers SESEARCH-055 and NAVHIST-024: going back to an item that the results do not show clears the search first, and to one that they show does not.
#[test]
fn answer_request_when_navigating_back_to_an_item_during_a_search_should_clear_the_search_only_if_it_hides_the_item() {
    for (text, results_for) in [("notes", serde_json::Value::Null), ("guide", serde_json::json!("guide"))] {
        // Arrange
        let context = TestAppContext::single();
        let (_workbench, _files) = open_saving_solution(&context).expect("the solution opens");
        let guide_key = click_explorer_row(&context, "guide.md");
        run_command(&context, "solution-explorer.open", &[]);
        let searched = run_command(&context, "solution-explorer.search-for", &[("text", text)]);
        let results_before = search_state(&context, "resultsFor");

        // Act
        let navigated = run_command(&context, "view.navigate-backward", &[]);

        // Assert
        let tree = read_state(&context, "solution-explorer.tree");
        assert!(matches!(searched, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{text}: {searched:?}");
        assert!(matches!(navigated, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{text}: {navigated:?}");
        assert_eq!(results_before, serde_json::json!(text), "{text}");
        assert_eq!(search_state(&context, "resultsFor"), results_for, "{text}");
        assert_eq!(tree.get("selectedNode"), Some(&serde_json::json!(guide_key)), "{text}: {tree}");
    }
}

/// Covers GITBASE-011: what was done elsewhere, such as in a terminal, shows when the user comes back to Rustide.
#[test]
fn open_main_window_when_the_window_becomes_active_again_should_read_the_repository_again() {
    // Arrange
    let mut context = TestAppContext::single();
    let reader = FakeRepositoryReader::default();
    let (watch, events, _) = FolderWatch::with_reporter();
    let git = GitServiceOptions::new(Arc::new(reader.clone())).with_folder_watch(watch, events);
    let workbench = context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git)).expect("the workbench is created once");
    let mut window = open_window(&context, &workbench).expect("the main window opens");
    window.update(|active_window, _| active_window.activate_window());
    let load = FakeSolutionLoad::new("Sample", 1);
    workbench.solution.update(&mut context, |service, service_context| service.open_load(load.load(), service_context));
    load.read_solution();
    context.run_until_parked();
    let is_read = reader.next_read().expect("the first read starts at once").answer(RepositoryReading::NoRepository);
    let pass = || {
        context.run_until_parked();
        context.executor().advance_clock(Duration::from_secs(5));
        context.run_until_parked();
        reader.next_read().is_some()
    };
    let was_read_before = pass();

    // Act
    window.deactivate_window();
    let was_read_when_left = pass();
    window.update(|active_window, _| active_window.activate_window());

    // Assert
    assert!(is_read);
    assert_eq!((was_read_before, was_read_when_left, pass()), (false, false, true));
}

/// Covers FILEOP-192 with the real editor and the real C# support: the language services hear of the new file before they get its text, so the document is in
/// its project from the start, colored and completed like any other.
#[test]
fn add_new_item_when_a_language_host_runs_should_tell_it_of_the_file_before_its_text() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    context
        .update(|app| {
            LanguageHost::set(app, fake_host.client());
            register_csharp(app)
        })
        .expect("C# takes the fake host from here on");
    let load = files.load();
    workbench.solution.update(&mut context, |service, service_context| service.open_load(load, service_context));
    files.finish_everything();
    context.run_until_parked();
    let _workspace = context.read(LanguageHost::client).expect("a host was set").open_workspace(&files.path("SampleSolution.slnx"), persons_clearance());
    let request = AutomationRequest::RunCommand {
        command: "solution-explorer.add-new-item".to_owned(),
        arguments: [
            ("node".to_owned(), format!("project|{}/Models", files.project_path("Sample.Library").to_string_lossy())),
            ("name".to_owned(), "Order.cs".to_owned()),
        ]
        .into_iter()
        .collect(),
    };

    // Act
    let response = context.update(|app| answer_request(request, app));
    context.run_until_parked();

    // Assert
    let path = files.path("Sample.Library/Models/Order.cs").to_string_lossy().into_owned();
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let opened = host.receive_until(|message| matches!(message, MessageToHost::DocumentOpenedNotification(opened) if opened.path == path));
    assert!(opened.is_some(), "{response:?}, received: {:?}", host.received());
    let is_told = host.received().iter().any(|message| matches!(message, MessageToHost::SourceFilesAddedNotification(added) if added.paths == [path.clone()]));
    assert!(is_told, "received: {:?}", host.received());
}

/// Covers DOCK-023 and FINDFILES-001 with the real Solution Explorer: the window "Find and Replace" is closed at first, floats, and docks as the last tab
/// beside it.
#[test]
fn dock_when_find_and_replace_floats_should_put_it_beside_solution_explorer() {
    // Arrange
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing())).expect("the workbench is created once");
    let is_open = || context.read(|app| workbench.docking.read(app).layout().is_open(ToolWindowId::new("find-in-files")));
    let run = |id: &'static str, arguments: &CommandArguments| context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
    let was_open = is_open();

    // Act
    let shown = run("edit.find-in-files", &CommandArguments::default());
    let docked = run("window.dock", &CommandArguments::default().with("toolWindow", "find-in-files"));

    // Assert
    assert_eq!((was_open, is_open()), (false, true));
    assert_eq!((shown, docked), (CommandOutcome::Completed, CommandOutcome::Completed));
    let tabs = context.read(|app| {
        let layout = workbench.docking.read(app).layout();
        layout.group_of(ToolWindowId::new("solution-explorer")).map_or_default(|group| layout.open_windows(group))
    });
    assert_eq!(tabs.first().map(|id| id.as_str()), Some("solution-explorer"), "{tabs:?}");
    assert_eq!(tabs.last().map(|id| id.as_str()), Some("find-in-files"), "{tabs:?}");
}

/// Covers CONTAINERS-011 for every test of this program: a workbench that a test makes names no client of a container engine, and neither does a desktop
/// that a test starts, so that no test can run the client that is installed on this computer. Only the program itself names the clients, when it starts.
#[test]
fn create_and_start_desktop_when_a_test_calls_them_should_name_no_container_engine_client() {
    // Arrange
    let (workbench_context, desktop_context) = (TestAppContext::single(), TestAppContext::single());
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let created = workbench_context.update(|app| Workbench::create_with_git(app, host_that_cannot_start(), git_that_reads_nothing()).map(|_| ()));
    let started = desktop_context.update(|app| {
        let bounds = main_window_bounds(app, false);
        start_desktop(app, None, &folder.path().join("endpoint.json"), bounds, git_that_reads_nothing()).map(|_| ())
    });
    desktop_context.run_until_parked();

    // Assert
    assert!(created.is_ok() && started.is_ok(), "created: {created:?}, started: {started:?}");
    assert_eq!(workbench_context.read(container_engine_clients), Vec::new());
    assert_eq!(desktop_context.read(container_engine_clients), Vec::new());
}
