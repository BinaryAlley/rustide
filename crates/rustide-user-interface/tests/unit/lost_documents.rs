//! Unit tests for [`LostDocuments`]: what a person and an agent are told of the documents that did not come back.

use std::path::PathBuf;

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_platform::PathDestination;
use tempfile::TempDir;

use super::LostDocuments;
use crate::{AgentFolders, FileAccess, FolderPlace, StatusMessage};

/// The agent of these tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));

/// An application with an agent that has one folder.
struct AgentShell {
    /// The application.
    context: TestAppContext,
    /// The folder of the agent.
    own: TempDir,
    /// A folder that is not the agent's.
    other: TempDir,
}

impl AgentShell {
    /// Creates the folders and gives the agent its own.
    fn new() -> Self {
        let context = TestAppContext::single();
        let folders = [(); 2].map(|()| tempfile::tempdir().expect("a folder can be made"));
        let [own, other] = folders;
        context.update(|app| AgentFolders::give(app, AgentConnectionId::new(7), vec![FolderPlace::new(own.path())]));
        Self { context, own, other }
    }

    /// Returns what the agent may use.
    fn access(&self) -> FileAccess {
        self.context.read(|app| FileAccess::of(app, AGENT))
    }

    /// Returns the path of `name` in the agent's folder, and where it leads.
    fn own(&self, name: &str) -> (PathBuf, Option<PathDestination>) {
        let path = self.own.path().join(name);
        (path.clone(), Some(PathDestination::of(&path)))
    }

    /// Returns the path of `name` in the folder that is not the agent's, and where it leads.
    fn other(&self, name: &str) -> (PathBuf, Option<PathDestination>) {
        let path = self.other.path().join(name);
        (path.clone(), Some(PathDestination::of(&path)))
    }
}

/// Covers SOLSTATE-023: a single file is named, several are counted, and those that cannot be shown have a sentence of their own.
#[test]
fn message_when_documents_are_lost_should_name_one_and_count_several() {
    // Arrange
    let lost = |gone: &[&str], not_showable: &[&str]| {
        let mut documents = LostDocuments::default();
        for name in gone {
            documents.add_gone(PathBuf::from(name), None);
        }
        for name in not_showable {
            documents.add_not_showable(PathBuf::from(name), None);
        }
        documents
    };
    let cases = [
        (lost(&[], &[]), None),
        (lost(&["Shop/B.cs"], &[]), Some("B.cs no longer exists.")),
        (lost(&["Shop/A.cs", "Shop/B.cs"], &[]), Some("2 files that were open no longer exist.")),
        (lost(&["Shop/A.cs"], &["Shop/a.bin"]), Some("A.cs no longer exists. a.bin can no longer be shown.")),
        (lost(&[], &["Shop/a.bin", "Shop/b.bin"]), Some("2 files that were open can no longer be shown.")),
    ];

    for (documents, expected) in cases {
        // Act
        let message = documents.message();

        // Assert
        assert_eq!(message.as_deref(), expected, "case: {documents:?}");
        assert_eq!(documents.is_empty(), expected.is_none(), "case: {documents:?}");
    }
}

/// Covers SOLSTATE-023 for agents: files outside its folders are neither named nor counted, and neither are files of which nobody knows where they lead.
#[test]
fn message_for_when_some_files_are_outside_the_folders_of_the_agent_should_leave_them_out() {
    // Arrange
    let shell = AgentShell::new();
    let mut mixed = LostDocuments::default();
    for (path, destination) in [shell.other("Plan.cs"), shell.own("A.cs"), shell.other("Vault.cs")] {
        mixed.add_gone(path, destination);
    }
    mixed.add_not_showable(shell.own("b.bin").0, None);
    let mut hidden = LostDocuments::default();
    hidden.add_gone(shell.other("Plan.cs").0, shell.other("Plan.cs").1);

    // Act
    let told = [&mixed, &hidden].map(|documents| documents.message_for(&shell.access()));

    // Assert
    assert_eq!(told, [Some("A.cs no longer exists.".to_owned()), None]);
    assert_eq!(mixed.message().as_deref(), Some("3 files that were open no longer exist. b.bin can no longer be shown."));
}

/// Covers SOLSTATE-023 for agents: when nothing of the message is for the agent it reads the one before, and a person reads the whole message.
#[test]
fn set_about_lost_documents_when_an_agent_reads_should_tell_it_only_of_its_own_files() {
    // Arrange
    let shell = AgentShell::new();
    let read = || {
        let by_agent = shell.context.update(|app| crate::CommandDispatcher::run_for(app, AGENT, |agent_app| StatusMessage::text_for_reader(agent_app)));
        [by_agent, shell.context.read(StatusMessage::text)].map(|text| text.to_string())
    };
    let show = |(path, destination): (PathBuf, Option<PathDestination>)| {
        let mut lost = LostDocuments::default();
        lost.add_gone(path, destination);
        shell.context.update(|app| StatusMessage::set_about_lost_documents(app, lost));
    };
    shell.context.update(|app| StatusMessage::set(app, "first"));

    // Act
    shell.context.update(|app| StatusMessage::set_about_lost_documents(app, LostDocuments::default()));
    let when_empty = read();
    show(shell.other("Plan.cs"));
    let when_outside = read();
    show(shell.own("A.cs"));
    let when_inside = read();

    // Assert
    assert_eq!(when_empty, ["first", "first"]);
    assert_eq!(when_outside, ["first", "Plan.cs no longer exists."]);
    assert_eq!(when_inside, ["A.cs no longer exists.", "A.cs no longer exists."]);
}
