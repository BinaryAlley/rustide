//! Unit tests for [`register_build`](crate::register_build): the names it needs, and builds that are ended at unusual moments.

use std::{fs, path::PathBuf, rc::Rc, sync::mpsc, thread, time::Duration};

use gpui::{App, AppContext as _, Entity, TestAppContext};
use parking_lot::Mutex;
use rustide_commands::{Command, CommandArguments, CommandError, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, DockingService, DocumentWell, ErrorListService, OutputService, RegistrationError, SolutionService, StateRegistry,
    register_shell_commands,
};
use rustide_workspace::{HostLaunchOptions, WorkspaceError, fixtures::FakeLanguageHost};
use serde_json::Value;

use crate::{
    BuildOptions,
    build_commands::{BUILD_SOLUTION, CANCEL},
    register_build,
};

/// Registers the shell's commands and the build feature in `app`, with builds that run as `options` say, and returns the solution.
fn register_with(options: BuildOptions, app: &mut App) -> Result<Entity<SolutionService>, RegistrationError> {
    let host_options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let solution = app.new(|_| SolutionService::new(host_options));
    let documents = app.new(|_| DocumentWell::new());
    register_shell_commands(app, &solution, &documents)?;
    let docking = app.new(|_| DockingService::new(0.25));
    register_build(app, &solution, &documents, &docking, options)?;
    Ok(solution)
}

/// Takes a name that the build feature needs.
type Occupant = fn(&mut App) -> bool;

#[test]
fn register_build_when_a_name_is_taken_should_return_which() {
    // Arrange
    let cases: [(Occupant, RegistrationError); 5] = [
        (|app| OutputService::register(app, "Build").is_ok(), RegistrationError::DuplicateOutput { name: "Build" }),
        (|app| ErrorListService::source(app, "Build").is_ok(), RegistrationError::DuplicateErrorListSource { name: "Build" }),
        (
            |app| CommandDispatcher::register(app, Command::new(CANCEL, "Other"), None).is_ok(),
            RegistrationError::Command(CommandError::DuplicateId { id: CANCEL }),
        ),
        (
            |app| StateRegistry::register(app, "build.status", "Other.", Rc::new(|_| Value::Null)).is_ok(),
            RegistrationError::DuplicateState { id: "build.status" },
        ),
        (
            |app| StateRegistry::register(app, "build.projects", "Other.", Rc::new(|_| Value::Null)).is_ok(),
            RegistrationError::DuplicateState { id: "build.projects" },
        ),
    ];

    for (occupy, expected) in cases {
        let context = TestAppContext::single();
        let is_occupied = context.update(occupy);

        // Act
        let result = context.update(|app| register_with(BuildOptions::with_connection(FakeLanguageHost::default().connector()), app));

        // Assert
        assert!(is_occupied);
        assert_eq!(result.err(), Some(expected));
    }
}

/// Covers BUILDBASE-026: a process that is being started while Rustide exits is not used, and its input is closed.
#[test]
fn quit_when_the_process_is_being_started_should_end_it_as_soon_as_it_runs() {
    // Arrange
    let context = TestAppContext::single();
    context.executor().allow_parking();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Shop.slnx");
    fs::write(&path, "<Solution />").expect("the solution can be written");
    let host = FakeLanguageHost::default();
    let connect = host.connector();
    let (reached_sender, reached) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel::<()>();
    let waiting = Mutex::new(may_go_on);
    let options = BuildOptions::with_connection(move || {
        let is_awaited = reached_sender.send(()).is_ok() && waiting.lock().recv().is_ok();
        if is_awaited { connect() } else { Err(WorkspaceError::HostStartFailed { reason: "the test is over".to_owned() }) }
    });
    let solution = context.update(|app| register_with(options, app)).expect("the names are new");
    context.update(|app| solution.update(app, |service, service_context| service.open(path, service_context)));
    while context.read(|app| solution.read(app).session().is_none()) {
        context.run_until_parked();
        thread::yield_now();
    }
    let started = context.update(|app| CommandDispatcher::run(BUILD_SOLUTION, &CommandArguments::default(), app));
    context.run_until_parked();
    let has_reached = reached.recv_timeout(Duration::from_secs(60));

    // Act
    context.quit();

    // Assert
    assert_eq!((started, has_reached), (CommandOutcome::Started { operation: 1 }, Ok(())));
    go_on.send(()).expect("the build waits for it");
    let mut process = host.next_start().expect("the process starts");
    assert!(process.wait_until_closed(), "the process can still be written to");
    assert!(process.received().is_empty(), "the process was asked for something: {:?}", process.received());
}
