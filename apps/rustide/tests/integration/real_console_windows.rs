//! Behavior test for the console windows that the executables of Rustide switch on (specs/debugger/running-and-stepping.md, DEBUGRUN-140 and DEBUGRUN-145). The
//! console host does not stand beside the program of the tests, so no window opens.

use std::{
    env, fs, thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::{Workbench, use_real_console_windows};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_host_protocol::StartTarget;
use rustide_platform::can_show_console_window;
use rustide_user_interface::{CommandDispatcher, StateRegistry, fixtures::expect_other_threads};
use rustide_workspace::fixtures::FakeHostProgram;
use serde_json::{Value, json};

use crate::workbench::{git_that_reads_nothing, open_solution_as_a_person, wait_until_loaded};

/// How long the test waits for what other threads and programs do. It only keeps a broken test from hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(90);

/// Returns the field `field` of the state `state`.
fn field(context: &TestAppContext, state: &str, field: &str) -> Value {
    context.read(|app| StateRegistry::read(app, state)).and_then(|value| value.get(field).cloned()).unwrap_or_default()
}

/// Waits until the field `name` of the state `state` is `expected`, and returns whether it ever is.
fn wait_for(context: &TestAppContext, state: &str, name: &str, expected: &Value) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    loop {
        context.run_until_parked();
        if field(context, state, name) == *expected {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::park_timeout(Duration::from_millis(5));
        context.executor().advance_clock(Duration::from_millis(5));
    }
}

/// Covers DEBUGRUN-140 and DEBUGRUN-145: with the real windows switched on, Rustide looks for its console host beside itself when a console program is
/// debugged. Without the host the program runs, and the reason is told. A system that has no such windows gives none.
#[test]
fn use_real_console_windows_when_the_host_is_missing_should_run_the_program_and_say_why_it_has_no_window() {
    // Arrange
    let host = env::current_exe().expect("this program is a file").with_file_name(format!("rustide-cli{}", env::consts::EXE_SUFFIX));
    assert!(!host.exists(), "this test would open a window");
    let folder = tempfile::tempdir().expect("a folder can be created");
    let (solution, project) = (folder.path().join("Harbor.slnx"), folder.path().join("Zeta.csproj"));
    fs::write(&solution, r#"<Solution><Project Path="Zeta.csproj" /></Solution>"#).expect("the solution can be written");
    fs::write(&project, "<Project />").expect("the project can be written");
    let target = StartTarget { command: "Zeta.exe".to_owned(), arguments: Vec::new(), working_directory: "bin".to_owned(), is_console_program: true };
    let programs = FakeHostProgram::reporting_programs(&[(&project, Some(target))]).and_then(FakeHostProgram::succeeding_at_builds);
    let host_program = programs.expect("the stand-in for the host can be written");
    let fake_adapter = FakeDebugAdapter::answering();
    let context = TestAppContext::single();
    expect_other_threads(&context);

    // Act
    let created = context.update(|app| {
        use_real_console_windows(app);
        Workbench::create_with_debugger(app, host_program.launch_options(), git_that_reads_nothing(), fake_adapter.connector())
    });
    let workbench = created.expect("everything is registered once");
    let opened = open_solution_as_a_person(&context, &solution);
    wait_until_loaded(&context, &workbench);
    let has_program = wait_for(&context, "debug.startup-items", "itemCount", &json!(1));
    let started = context.update(|app| CommandDispatcher::run(CommandId::new("debug.start"), &CommandArguments::default(), app));
    let is_running = wait_for(&context, "debug.session", "state", &json!("running"));

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(has_program && is_running, "the program does not run: {started:?}");
    let reason = field(&context, "debug.console", "reason");
    assert_eq!(field(&context, "debug.console", "isOpen"), json!(false));
    assert_eq!(reason.as_str().is_some_and(|text| text.contains("console host is not where Rustide looks")), can_show_console_window(), "{reason}");
}
