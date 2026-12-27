//! Integration tests for what the commands of a comparison in a tab do for an agent once it was looked up where its files lie (COMPARE-105).

use std::{error::Error, fs, path::PathBuf};

use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::ComparisonWithFile;
use rustide_testkit::link_folder;
use rustide_text::TextEncoding;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, OUTSIDE_REFUSAL, StateRegistry, StatusMessage};
use rustide_workspace::TextFile;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{agent_operations::operation_of, editor_fixture::EditorFixture};

/// The agent that may use the folder of the files.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// The earlier text and the text of the file, which differ in two places.
const TEXTS: [&str; 2] = ["one\ntwo\nthree\nfour\n", "one\ntwo new\nthree\nfour new\n"];

/// Commands that move in a comparison or change how it is shown, each with an argument.
const COMMANDS: [(&str, Option<(&str, &str)>); 10] = [
    ("comparison.next-difference", None),
    ("comparison.previous-difference", None),
    ("comparison.go-to-difference", Some(("index", "1"))),
    ("comparison.switch-side", None),
    ("comparison.set-view-mode", Some(("mode", "inline"))),
    ("comparison.show-left-only", None),
    ("comparison.toggle-ignore-trim-whitespace", None),
    ("comparison.toggle-synchronized-views", None),
    ("comparison.toggle-summary", None),
    ("window.move-comparison-divider", Some(("share", "0.3"))),
];

/// A file in a folder below that of the agent, compared with an earlier version in a tab.
struct ComparedInTab {
    /// The editor with the tab.
    fixture: EditorFixture,
    /// The folder of the file.
    lane: PathBuf,
    /// A folder that the agent may not use.
    outside: TempDir,
}

impl ComparedInTab {
    /// Opens the comparison as a person.
    ///
    /// # Errors
    ///
    /// Returns what could not be made.
    fn new() -> Result<Self, Box<dyn Error>> {
        let fixture = EditorFixture::new()?;
        let folder = fixture.file("Seed.cs", "")?.with_file_name("");
        let lane = folder.join("Lane");
        fs::create_dir_all(&lane)?;
        fixture.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![FolderPlace::new(&folder).follow()]));
        let compared = Self { fixture, lane, outside: TempDir::new()? };
        compared.compare("Sample.cs")?;
        Ok(compared)
    }

    /// Opens the comparison of the file called `name` as a person, and lets the differences be found.
    ///
    /// # Errors
    ///
    /// Returns why there is no such tab.
    fn compare(&self, name: &str) -> Result<(), Box<dyn Error>> {
        let [earlier, now] = TEXTS;
        let file = self.lane.join(name);
        fs::write(&file, now)?;
        let comparison = ComparisonWithFile {
            earlier_path: file.clone(),
            file,
            earlier_version: "a1b2c3d4".into(),
            earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
            version: "Working tree".into(),
        };
        self.fixture.context.update(|app| comparison.open(app))?;
        self.fixture.wait_for_structure();
        Ok(())
    }

    /// Puts a link that leads outside in the place of the folder of the file.
    ///
    /// # Errors
    ///
    /// Returns why that failed.
    fn lead_outside(&self) -> Result<(), Box<dyn Error>> {
        fs::remove_dir_all(&self.lane)?;
        link_folder(self.outside.path(), &self.lane)?;
        Ok(())
    }

    /// Runs the command `id` with `argument` for `origin`, without waiting for what it leaves for later.
    fn run(&self, origin: CommandOrigin, id: &'static str, argument: Option<(&str, &str)>) -> CommandOutcome {
        let arguments = argument.map_or_else(CommandArguments::default, |(name, value)| CommandArguments::default().with(name, value));
        self.fixture.context.update(|app| {
            StatusMessage::set(app, "nothing yet");
            CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app))
        })
    }

    /// Returns the active comparison as a person reads it.
    fn seen(&self) -> Value {
        self.fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default()
    }

    /// Returns what the status bar says.
    fn status(&self) -> String {
        self.fixture.context.read(StatusMessage::text).to_string()
    }
}

/// Covers COMPARE-105: a link leads the file outside after the comparison was opened, and the agent has read nothing since. Every command is refused to it.
#[test]
fn run_when_a_link_closes_a_comparison_in_a_tab_unread_should_refuse_an_agent() {
    for (id, argument) in COMMANDS {
        // Arrange
        let compared = ComparedInTab::new().expect("the comparison opens");
        compared.lead_outside().expect("the folder can be replaced");
        let before = compared.seen();

        // Act
        let outcome = compared.run(AGENT, id, argument);
        compared.fixture.wait_for_structure();

        // Assert
        assert_eq!(compared.seen(), before, "{id}: {outcome:?}");
        assert!(format!("{outcome:?} {}", compared.status()).contains(OUTSIDE_REFUSAL), "{id}: {outcome:?} {}", compared.status());
    }
}

/// Covers COMPARE-104 and COMPARE-105: in a comparison that is open to it an agent does what a person does, once it is known where the files lie. A person's
/// command does not wait for that and is over at once, while the agent's is an operation that has finished later.
#[test]
fn run_when_a_comparison_in_a_tab_is_open_should_act_at_once_only_for_a_person() {
    for origin in [CommandOrigin::User, AGENT] {
        // Arrange
        let compared = ComparedInTab::new().expect("the comparison opens");
        let is_an_agent = origin == AGENT;

        // Act
        let outcome = compared.run(origin, "comparison.go-to-difference", Some(("index", "1")));
        let at_once = compared.seen()["currentDifference"].clone();
        let running = operation_of(&compared.fixture, origin, &outcome);
        compared.fixture.wait_for_structure();

        // Assert
        let ended = operation_of(&compared.fixture, origin, &outcome);
        if is_an_agent {
            assert_eq!((&running["status"], &ended["status"], &ended["message"]), (&json!("running"), &json!("finished"), &Value::Null), "{outcome:?}");
        } else {
            assert_eq!(outcome, CommandOutcome::Completed);
        }
        assert_eq!(at_once, json!(i32::from(!is_an_agent)), "an agent: {is_an_agent}");
        assert_eq!(compared.seen()["currentDifference"], json!(1), "an agent: {is_an_agent}");
    }
}

/// Covers COMPARE-105: what is wrong with the arguments is the answer itself, for an agent as for a person.
#[test]
fn run_when_an_argument_is_wrong_should_answer_an_agent_as_a_person() {
    // Arrange
    let compared = ComparedInTab::new().expect("the comparison opens");
    let wrong = [
        ("comparison.go-to-difference", ("index", "none")),
        ("comparison.go-to-difference", ("index", "2")),
        ("comparison.set-view-mode", ("mode", "none")),
        ("window.move-comparison-divider", ("share", "2")),
    ];

    for (id, argument) in wrong {
        // Act
        let answers = [CommandOrigin::User, AGENT].map(|origin| compared.run(origin, id, Some(argument)));

        // Assert
        assert!(matches!(&answers, [CommandOutcome::Failed { message }, other] if !message.is_empty() && *other == answers[0]), "{id}: {answers:?}");
    }
}

/// Covers COMPARE-105: the command was for the comparison that was shown then, so it does nothing in another one that is shown by the time it may act, and its
/// operation has failed with the sentence of the status bar.
#[test]
fn run_when_another_comparison_is_shown_meanwhile_should_do_nothing_for_an_agent() {
    // Arrange
    let compared = ComparedInTab::new().expect("the comparison opens");
    let outcome = compared.run(AGENT, "comparison.go-to-difference", Some(("index", "1")));

    // Act
    compared.compare("Other.cs").expect("the other comparison opens");

    // Assert
    let ended = operation_of(&compared.fixture, AGENT, &outcome);
    assert_eq!((&ended["status"], &ended["message"]), (&json!("failed"), &json!(compared.status())), "{outcome:?}");
    assert_eq!((&compared.seen()["right"]["name"], &compared.seen()["currentDifference"]), (&json!("Other.cs"), &json!(0)));
    assert!(compared.status().contains("Another comparison"), "{}", compared.status());
}
