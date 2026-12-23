//! Unit tests for where a debugger may lead when the open solution is on another computer (DEBUGRUN-081). They are unit tests because the whole Rustide would
//! read the solution's own files there, and no test may ask the network. Only Windows has paths that name another computer.

use std::{
    collections::BTreeMap,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, TestAppContext};
use rustide_commands::CommandOrigin;
use rustide_debug_adapter::{LaunchRequest, fixtures::FakeDebugAdapter};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DebugService, DebugStart, DocumentWell, SolutionService, StateRegistry, StatusMessage, register_shell_commands,
    register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, SolutionFile, SolutionLoad, SolutionLoadEvent};
use serde_json::json;

use crate::next_statement_service::{NO_ORDINARY_FILE, register_next_statement};

/// The solution that is open in the tests of a solution on another computer. No computer has a name that ends in `.invalid`.
const SOLUTION_ON_ANOTHER_COMPUTER: &str = r"\\build-server.invalid\share\Shop\Shop.slnx";

/// Lets `context` work until `is_met` holds, for at most a minute, and returns whether that happened.
fn wait_until(context: &TestAppContext, is_met: impl Fn(&App) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        context.run_until_parked();
        if context.read(&is_met) {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    false
}

/// Opens [`SOLUTION_ON_ANOTHER_COMPUTER`] without reading anything, lets an agent's program pause in the file that the debugger names `path`, and returns why
/// the file is not opened, as the state `debug.next-statement` tells it.
///
/// # Errors
///
/// Returns what did not happen.
fn reason_at(path: &str) -> Result<String, String> {
    let context = TestAppContext::single();
    context.executor().allow_parking();
    let (sender, events) = async_channel::unbounded();
    let file = SolutionFile::parse(Path::new(SOLUTION_ON_ANOTHER_COMPUTER), "<Solution />").map_err(|error| error.to_string())?;
    sender.try_send(SolutionLoadEvent::SolutionRead(file)).map_err(|error| error.to_string())?;
    sender.try_send(SolutionLoadEvent::Finished).map_err(|error| error.to_string())?;
    let solution = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let no_host = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
        let (solution, documents) = (app.new(|_| SolutionService::new(no_host)), app.new(|_| DocumentWell::new()));
        register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
        register_shell_states(app, &solution).map_err(str::to_owned)?;
        register_next_statement(app, &documents).map_err(|error| error.to_string())?;
        solution.update(app, |service, service_context| service.open_load(SolutionLoad::with_events(events), service_context));
        Ok::<_, String>(solution)
    })?;
    if !wait_until(&context, |app| solution.read(app).session().is_some() && !solution.read(app).is_loading()) {
        return Err("the solution is not open".to_owned());
    }
    let fake_adapter = FakeDebugAdapter::answering();
    let source = json!({"name": "Vault.cs", "path": path});
    fake_adapter
        .set_frames(vec![json!({"id": 10, "name": "Vault.Total()", "line": 1, "column": 1, "endLine": 1, "endColumn": 9, "moduleId": "m", "source": source})]);
    let launch = LaunchRequest {
        program: "Shop.exe".to_owned(),
        arguments: Vec::new(),
        working_directory: "bin".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: true,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let start = DebugStart { number: 1, project: "Shop.csproj".into(), name: "Shop".to_owned(), launch, connect: Box::new(fake_adapter.connector()) };
    context
        .update(|app| {
            let service = DebugService::global(app);
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
                service.update(agent_app, |debugging, update| debugging.begin(start, update))
            })
        })
        .map_err(|error| error.to_string())?;
    let reason = |app: &App| StateRegistry::read(app, "debug.next-statement")?.get("reason")?.as_str().map(str::to_owned);
    let is_told = wait_until(&context, |app| reason(app).is_some());
    context.read(reason).filter(|_| is_told).ok_or_else(|| format!("no reason is told for {path}"))
}

/// Covers DEBUGRUN-081 (decision, 2026-12-24): when the folder of the open solution is on another computer, a path inside that folder by its name, with `.` and
/// `..` resolved in the text, is treated as a local one. No other folder of that computer is, nor the same folder of a third computer.
///
/// Every path here is in the folder `.git`, which is closed to the agent that started the program by its name alone. So nothing is asked of any computer,
/// and the reason tells how far the path came: a path inside the folder is refused because of `.git`, and every other one because of where it is.
///
/// What is wrong: every path on another computer is refused because of where it is.
#[test]
fn pause_when_the_solution_is_on_another_computer_should_treat_only_the_paths_in_its_folder_as_local() {
    // Arrange
    let cases = [
        (r"\\build-server.invalid\share\Shop\.git\Vault.cs", true),
        (r"\\BUILD-SERVER.invalid\share\shop\.git\Vault.cs", true),
        (r"\\build-server.invalid\share\Shop\App\..\.\.git\Vault.cs", true),
        (r"\\build-server.invalid\share\Other\.git\Vault.cs", false),
        (r"\\build-server.invalid\share\Shopping\.git\Vault.cs", false),
        (r"\\build-server.invalid\share\Shop\..\Other\.git\Vault.cs", false),
        (r"\\build-server.invalid\other-share\Shop\.git\Vault.cs", false),
        (r"\\third-computer.invalid\share\Shop\.git\Vault.cs", false),
    ];

    // Act
    let told = cases.map(|(path, is_inside)| (path, is_inside, reason_at(path).expect("the program pauses")));

    // Assert
    let wrong: Vec<String> = told
        .iter()
        .filter(|(_, is_inside, reason)| reason.contains(NO_ORDINARY_FILE) == *is_inside)
        .map(|(path, is_inside, reason)| format!("{path}, inside: {is_inside}: {reason}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
