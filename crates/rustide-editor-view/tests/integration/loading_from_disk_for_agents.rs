//! Hostile-input tests for what an agent's answer leaves for later in the text editor (specs/options/mcp-page.md: MCPOPTIONS-055 and MCPOPTIONS-059;
//! specs/shell/changes-outside.md: OUTSIDE-024 and OUTSIDE-102; ADR 0006): the version on disk is loaded into a document on behalf of whoever gave the answer.

use std::{collections::BTreeSet, fs, path::Path, slice, time::Duration};

use gpui::{AppContext as _, VisualTestContext};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, MainWindow, SolutionService, StateRegistry, StatusMessage, follow_changed_files};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// The connection of the agent.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent of that connection.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// The text of the file when the user opens it.
const OPENED: &str = "class Shelf\n{\n}\n";

/// The text that another program writes to the file.
const ON_DISK: &str = "class Shelf\n{\n    int count;\n}\n";

/// What an agent is told about a file in the folder of Rustide's settings (MCPOPTIONS-054).
const SETTINGS_REFUSAL: &str = "This did not run. AI agents cannot change Rustide's own settings files.";

/// Opens the main window of `fixture`, makes it the active one and lets a long time pass in which nobody presses anything, so that Rustide may ask by itself.
fn open_quiet_main_window(fixture: &mut EditorFixture) -> VisualTestContext {
    let (documents, docking) = (fixture.documents.clone(), fixture.docking.clone());
    let solution = fixture.context.update(|app| app.new(|_| SolutionService::new(HostLaunchOptions::from_environment())));
    let (_main_window, opened) =
        fixture.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
    let mut window = opened.clone();
    window.update(|main, _| main.activate_window());
    window.run_until_parked();
    fixture.context.executor().advance_clock(Duration::from_secs(60));
    window.run_until_parked();
    window
}

/// Lets everything happen that waits, also what waits for a quiet moment, such as a question that Rustide asks by itself.
fn pass_quiet_moment(fixture: &EditorFixture, window: &mut VisualTestContext) {
    for _ in 0..5 {
        fixture.context.run_until_parked();
        fixture.context.executor().advance_clock(Duration::from_millis(10));
        window.run_until_parked();
    }
    fixture.context.executor().advance_clock(Duration::from_secs(2));
    fixture.context.run_until_parked();
    window.run_until_parked();
}

/// Lets the documents of `fixture` follow the change of the file at `path` on disk, and returns the question that Rustide asks about it.
fn question_after_change(fixture: &EditorFixture, window: &mut VisualTestContext, path: &Path) -> Value {
    let changed = path.to_path_buf();
    fixture.context.update(|app| follow_changed_files(&fixture.documents, slice::from_ref(&changed), app));
    pass_quiet_moment(fixture, window);
    fixture.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Covers MCPOPTIONS-055, MCPOPTIONS-059 and OUTSIDE-102: the text is replaced after the agent's answer has returned, as if the user had answered, so an
/// agent that answers "Load from Disk" takes the user's edits out of a document outside the folders it may use.
#[test]
fn answer_question_when_an_agent_loads_from_disk_should_leave_a_document_outside_its_folders_as_it_is() {
    for is_in_its_folders in [true, false] {
        // Arrange
        let settings = tempfile::tempdir().expect("a folder for the settings can be created");
        let elsewhere = tempfile::tempdir().expect("a folder for the agent can be created");
        let mut fixture = EditorFixture::with_settings_folder(Some(settings.path())).expect("the shell is set up");
        let mut window = open_quiet_main_window(&mut fixture);
        let path = fixture.open("Shelf.cs", OPENED).expect("the user opens the file");
        fixture.type_text("x");
        let edited = fixture.text();
        let of_the_file = path.parent().expect("the file is in a folder").to_path_buf();
        let given = if is_in_its_folders { of_the_file } else { elsewhere.path().to_path_buf() };
        fixture.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(given).follow()]));
        fs::write(&path, ON_DISK).expect("another program writes the file");
        let question = question_after_change(&fixture, &mut window, &path);
        let number = question.get("id").map_or_default(Value::to_string);
        let arguments = CommandArguments::default().with("question", number).with("answer", "load");

        // Act
        let outcome = fixture.context.update(|app| {
            let names_on: BTreeSet<&'static str> = ["Discard Unsaved Work"].into_iter().collect();
            CommandDispatcher::run_with_permissions(app, AGENT, names_on, |agent_app| {
                CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, agent_app)
            })
        });
        pass_quiet_moment(&fixture, &mut window);

        // Assert
        let case = format!("in the agent's folders: {is_in_its_folders}, answered: {outcome:?}");
        assert_eq!(question.get("kind"), Some(&json!("documents.changed-on-disk")), "{case}: {question}");
        assert_ne!(edited, OPENED, "{case}: the user has unsaved edits");
        if is_in_its_folders {
            assert_eq!((outcome, fixture.text()), (CommandOutcome::Completed, ON_DISK.to_owned()), "{case}: an agent may load a document of its folders");
        } else {
            assert_eq!(fixture.text(), edited, "{case}: the agent took the user's edits out of a document that it may not change");
        }
    }
}

/// Covers MCPOPTIONS-054, MCPOPTIONS-055 and OUTSIDE-105: a document from the folder of Rustide's settings that the user has opened is closed to agents, also
/// when that folder is one the agent was given. An agent that answers "Load from Disk" leaves it as it is, with the user's edits, and is told which file was
/// left alone and why. A person loads it.
#[test]
fn answer_question_when_an_agent_loads_from_disk_should_leave_a_document_of_the_settings_folder_as_it_is() {
    for origin in [CommandOrigin::User, AGENT] {
        // Arrange
        let settings = tempfile::tempdir().expect("a folder for the settings can be created");
        let path = settings.path().join("Shelf.cs");
        fs::write(&path, OPENED).expect("the file can be written into the settings folder");
        let mut fixture = EditorFixture::with_settings_folder(Some(settings.path())).expect("the shell is set up");
        let mut window = open_quiet_main_window(&mut fixture);
        let opened = fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
        fixture.type_text("x");
        let edited = fixture.text();
        fixture.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(settings.path()).follow()]));
        fs::write(&path, ON_DISK).expect("another program writes the file");
        let question = question_after_change(&fixture, &mut window, &path);
        let number = question.get("id").map_or_default(Value::to_string);
        let arguments = CommandArguments::default().with("question", number).with("answer", "load");

        // Act
        let (outcome, told) = fixture.context.update(|app| {
            let names_on: BTreeSet<&'static str> = ["Discard Unsaved Work"].into_iter().collect();
            let outcome = CommandDispatcher::run_with_permissions(app, origin, names_on, |answering_app| {
                CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, answering_app)
            });
            (outcome, StatusMessage::text(app).to_string())
        });
        pass_quiet_moment(&fixture, &mut window);

        // Assert
        let case = format!("{origin:?}, opened: {opened:?}, answered: {outcome:?}, told: {told}");
        assert_eq!(question.get("kind"), Some(&json!("documents.changed-on-disk")), "{case}: {question}");
        assert_ne!(edited, OPENED, "{case}: the user has unsaved edits");
        if origin == CommandOrigin::User {
            assert_eq!((outcome, fixture.text()), (CommandOutcome::Completed, ON_DISK.to_owned()), "{case}: a person may load every document");
        } else {
            assert_eq!(fixture.text(), edited, "{case}: the agent took the user's edits out of a document that is closed to it");
            assert!(told.contains("Shelf.cs") && told.contains(SETTINGS_REFUSAL), "{case}: the agent is not told which file was left alone and why");
        }
    }
}
