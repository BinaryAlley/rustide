//! Hostile-input tests for the dialogs of features that an agent's command asks for while the options window is open (OPTIONS-005): one dialog of each
//! feature crate that has dialogs. A person opens the options window with [`CommandDispatcher::run`]; an agent's commands come from [`answer_request`], which
//! is the one way in.

use std::{collections::BTreeMap, error::Error, path::PathBuf, sync::Arc};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_git::{
    GitServiceOptions, RepositoryReading,
    fixtures::{FakeOperationRunner, FakeRepositoryReader, RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_platform::FolderWatch;
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StateRegistry, fixtures::expect_other_threads};
use rustide_workspace::{HostLaunchOptions, fixtures::SampleSolutionFolder};
use serde_json::Value;

use crate::workbench::open_window;

/// The command of the Solution Explorer that asks for the name of a new item in a dialog. It names the node that the item goes to.
const ADD_NEW_ITEM: &str = "solution-explorer.add-new-item";

/// One dialog of each feature crate that has dialogs: the command that opens it, the command that closes it, and the state that says what it shows.
const DIALOGS: [(&str, &str, &str); 3] = [
    ("build.configuration-manager", "build.close-configuration-manager", "build.configuration-manager"),
    ("git.open-identity-dialog", "git.cancel-identity", "git.identity"),
    (ADD_NEW_ITEM, "solution-explorer.cancel-new-item", "solution-explorer.new-item"),
];

/// The workbench with the sample solution loaded, its repository read, a Git that can run operations, the settings started and the main window open.
struct FeatureDialogShell {
    /// The application.
    context: TestAppContext,
    /// The solution's files.
    files: SampleSolutionFolder,
    /// What the window shows, kept as long as the test runs.
    _workbench: Workbench,
}

impl FeatureDialogShell {
    /// Creates the workbench, plays the load of the solution, answers the read of its repository and opens the main window.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn new() -> Result<Self, Box<dyn Error>> {
        let mut context = TestAppContext::single();
        expect_other_threads(&context);
        let files = SampleSolutionFolder::new(0)?;
        let reader = FakeRepositoryReader::default();
        let (watch, events, _) = FolderWatch::with_reporter();
        let git =
            GitServiceOptions::new(Arc::new(reader.clone())).with_folder_watch(watch, events).with_operation_runner(Arc::new(FakeOperationRunner::default()));
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, host, git))?;
        let settings_folder = files.path("settings");
        context.update(|app| SettingsRegistry::start(app, Some(settings_folder)));
        let load = files.load();
        workbench.solution.update(&mut context, |service, service_context| service.open_load(load, service_context));
        files.finish_everything();
        context.run_until_parked();
        let snapshot = RepositorySnapshotFixture::default()
            .create_with(RepositorySnapshotOverrides { top_folder: Override::Fixed(files.path("")), ..RepositorySnapshotOverrides::default() });
        let read = reader.next_read().ok_or("the repository is not read")?;
        if !read.answer(RepositoryReading::Ready(Box::new(snapshot))) {
            return Err("nobody wants to know about the repository".into());
        }
        let mut window = open_window(&context, &workbench).ok_or("the main window did not open")?;
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        Ok(Self { context, files, _workbench: workbench })
    }

    /// Returns the arguments that the command `id` needs to open its dialog.
    fn arguments_of(&self, id: &str) -> BTreeMap<String, String> {
        if id != ADD_NEW_ITEM {
            return BTreeMap::new();
        }
        let node = format!("project|{}/Models", self.files.project_path("Sample.Library").to_string_lossy());
        BTreeMap::from([("node".to_owned(), node)])
    }

    /// Returns the value of the state `state`, or `null` when it is not registered.
    fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns how many windows are open.
    fn window_count(&self) -> usize {
        self.context.windows().len()
    }

    /// Runs the command `id` with `arguments` as a person does, and lets what it started happen.
    fn run_as_a_person(&self, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` with `arguments` as an agent that has no permission, and lets what it started happen.
    fn run_as_an_agent(&self, id: &str, arguments: BTreeMap<String, String>) -> RunOutcome {
        let request = AutomationRequest::RunCommand { command: id.to_owned(), arguments };
        let response = self.context.update(|app| answer_request(request, app));
        self.context.run_until_parked();
        match response {
            AutomationResponse::CommandRun { outcome } => outcome,
            AutomationResponse::Commands { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } | AutomationResponse::Error { .. } => {
                RunOutcome::UnknownCommand
            }
        }
    }
}

/// Covers OPTIONS-005 for the dialogs that features open: the Configuration Manager of the build, the dialog for the name and e-mail address of commits of
/// Git, and Add New Item of the Solution Explorer. Each opens for an agent while the options window is closed. While it is open, the command is refused with
/// a message that names the window, no window opens, and the feature holds no dialog that nobody sees.
#[test]
fn answer_request_when_an_agents_command_would_open_a_dialog_of_a_feature_should_say_that_the_window_is_open() {
    let mut opened = Vec::new();
    for (open, close, state) in DIALOGS {
        // Arrange
        let shell = FeatureDialogShell::new().expect("the workbench opens");
        let (windows_at_first, state_at_first) = (shell.window_count(), shell.state(state));
        let while_closed = shell.run_as_an_agent(open, shell.arguments_of(open));
        let windows_with_the_dialog = shell.window_count();
        shell.run_as_a_person(close, &CommandArguments::default());
        let options = shell.run_as_a_person("tools.options", &CommandArguments::default().with("page", "environment.general"));
        let (options_before, state_before, windows_before) = (shell.state("options.window"), shell.state(state), shell.context.windows());

        // Act
        let outcome = shell.run_as_an_agent(open, shell.arguments_of(open));

        // Assert
        assert!(matches!(while_closed, RunOutcome::Completed { .. }) && windows_with_the_dialog > windows_at_first, "{open} opens a dialog: {while_closed:?}");
        assert_eq!((&state_before, windows_before.len()), (&state_at_first, windows_at_first + 1), "{open}: only the options window is open: {options:?}");
        let is_refused = matches!(&outcome, RunOutcome::Failed { message } if message.contains("Options"));
        if !is_refused || shell.context.windows() != windows_before || shell.state(state) != state_before {
            let (windows_after, state_after) = (shell.window_count(), shell.state(state));
            opened.push(format!(
                "{open} ended as {outcome:?}; {windows_after} windows are open where {} were; the state {state} is {state_after}",
                windows_before.len()
            ));
        }
        assert_eq!(shell.state("options.window"), options_before, "{open}");
    }
    assert_eq!(opened, Vec::<String>::new(), "dialogs of an agent have opened over the options window");
}
