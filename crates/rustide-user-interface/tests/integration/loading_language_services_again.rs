//! Integration tests for [`SolutionService::load_language_services_again`] (RESTORE-012 in specs/packages/restore-on-open.md), as the language host sees it.

use std::{fs, path::PathBuf, thread, time::Duration};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_host_protocol::{EvaluationCompletion, MessageFromHost, MessageToHost, OpenWorkspaceResponse};
use rustide_user_interface::{LanguageHost, SolutionService, StatusMessage};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{FakeHostProcess, FakeLanguageHost},
};
use tempfile::TempDir;

/// An application with a solution service and a language host that the test plays.
struct Application {
    /// The application.
    context: TestAppContext,
    /// The service.
    solution: Entity<SolutionService>,
    /// The language host.
    host: FakeLanguageHost,
    /// The folder of the solution; removed when this is dropped.
    folder: TempDir,
}

impl Application {
    /// Sets the application up, with a solution file that is not open yet.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn new() -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        fs::write(folder.path().join("Shop.slnx"), "<Solution />").map_err(|error| error.to_string())?;
        let host = FakeLanguageHost::default();
        let context = TestAppContext::single();
        context.executor().allow_parking();
        let no_host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let solution = context.update(|app| {
            app.set_global(StatusMessage::default());
            LanguageHost::set(app, host.client());
            app.new(|_| SolutionService::new(no_host))
        });
        Ok(Self { context, solution, host, folder })
    }

    /// Returns the path of the solution file.
    fn solution_path(&self) -> PathBuf {
        self.folder.path().join("Shop.slnx")
    }

    /// Opens the solution, and returns the language host that was started for it, with nothing received yet.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn open(&self) -> Result<FakeHostProcess, String> {
        let path = self.solution_path();
        self.context.update(|app| self.solution.update(app, |service, context| service.open(path, context)));
        // The solution file is read on a thread of its own, and the language host starts only then (FILECMD-042).
        for _ in 0..2_000 {
            self.context.run_until_parked();
            if self.context.read(|app| self.solution.read(app).session().is_some()) {
                let mut process = self.host.next_start().ok_or("the language host was not started")?;
                process.send_ready().map_err(|error| error.to_string())?;
                return Ok(process);
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        Err("the solution was not read".to_owned())
    }

    /// Has the language services loaded again.
    fn load_again(&self) {
        self.context.update(|app| self.solution.update(app, SolutionService::load_language_services_again));
        self.context.run_until_parked();
    }
}

/// Returns whether `message` asks to load a solution.
const fn is_load(message: &MessageToHost) -> bool {
    matches!(message, MessageToHost::OpenWorkspaceRequest(_))
}

/// Covers RESTORE-012: the same solution is loaded once more. The host is not told that the solution was closed, so it goes on answering from what it knows.
#[test]
fn load_language_services_again_when_the_solution_was_loaded_should_load_it_once_more_without_closing_it() {
    // Arrange
    let application = Application::new().expect("the application can be set up");
    let mut host = application.open().expect("the solution opens");
    let Some(MessageToHost::OpenWorkspaceRequest(first)) = host.receive_until(is_load) else { panic!("the solution was not loaded") };
    let response = OpenWorkspaceResponse { request_id: first.request_id, completion: EvaluationCompletion::Completed };
    host.send(&MessageFromHost::OpenWorkspaceResponse(response)).expect("the client reads");

    // Act
    application.load_again();

    // Assert
    // The client may not have read the response yet, and then it cancels the first request, which does no harm.
    let Some(MessageToHost::OpenWorkspaceRequest(second)) = host.receive_until(is_load) else { panic!("the host was not asked again") };
    assert_eq!(PathBuf::from(&second.solution_path), application.solution_path());
    assert_ne!(second.request_id, first.request_id);
    let was_closed = host.received().iter().any(|message| matches!(message, MessageToHost::WorkspaceClosedNotification(_)));
    assert!(!was_closed, "the host was told that the solution was closed");
}

/// Covers RESTORE-012: two loads never run at once. The one that still goes on is cancelled before the next one is asked for, because the host works on both
/// otherwise, and the old one could replace what the new one found. gpui drops what a cancelled task holds only a moment later.
#[test]
fn load_language_services_again_when_the_first_load_goes_on_should_cancel_it_first() {
    // Arrange
    let application = Application::new().expect("the application can be set up");
    let mut host = application.open().expect("the solution opens");
    let Some(MessageToHost::OpenWorkspaceRequest(first)) = host.receive_until(is_load) else { panic!("the solution was not loaded") };

    // Act
    application.load_again();

    // Assert
    let Some(cancellation) = host.receive() else { panic!("the first load was not cancelled") };
    let MessageToHost::CancelRequestNotification(cancelled) = cancellation else { panic!("the host got something else: {cancellation:?}") };
    assert_eq!(cancelled.request_id, first.request_id);
    let Some(next) = host.receive() else { panic!("the host was not asked again") };
    let MessageToHost::OpenWorkspaceRequest(second) = next else { panic!("the host got something else: {next:?}") };
    assert_eq!(PathBuf::from(&second.solution_path), application.solution_path());
}

/// Nothing is loaded, and no host is started, for a solution that is not open or was closed meanwhile.
#[test]
fn load_language_services_again_when_no_solution_is_open_should_do_nothing() {
    // Arrange
    let application = Application::new().expect("the application can be set up");

    // Act
    application.load_again();

    // Assert
    thread::park_timeout(Duration::from_millis(50));
    assert!(application.host.try_next_start().is_none(), "a language host was started for nothing");
}
