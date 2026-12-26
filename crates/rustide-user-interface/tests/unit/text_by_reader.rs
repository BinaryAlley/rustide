//! Unit tests for [`TextByReader`].

use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use tempfile::TempDir;

use crate::{AgentFolders, FileAccess, FolderPlace, TextByReader};

/// An agent, which may use the folder `mine` only.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));

/// Returns the path of `name` in `folder`.
fn path(folder: &TempDir, name: &str) -> PathBuf {
    folder.path().join(name)
}

/// Returns what a person and what [`AGENT`] may use, whose only folder is `mine`.
fn accesses(mine: &Path) -> [FileAccess; 2] {
    let context = TestAppContext::single();
    context.update(|app| {
        AgentFolders::give(app, AgentConnectionId::new(7), vec![FolderPlace::new(mine)]);
        [CommandOrigin::User, AGENT].map(|origin| FileAccess::of(app, origin))
    })
}

/// An agent reads the first text whose condition holds, and the text itself when none does. A person always reads the text itself.
#[test]
fn for_reader_when_an_agent_reads_should_return_the_first_text_whose_condition_holds() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [person, agent] = accesses(&path(&folder, "mine"));
    let (inside, outside) = (path(&folder, "mine/a.cs"), path(&folder, "other/b.cs"));
    let plain = || TextByReader::new("all");
    let cases = [
        ("no other text", plain(), "all"),
        ("for every agent", plain().or_for_agents("agents"), "agents"),
        ("a file inside", plain().or_without(vec![inside.clone()], "hidden"), "all"),
        ("a file outside", plain().or_without(vec![inside.clone(), outside.clone()], "hidden"), "hidden"),
        ("two conditions, the first of which does not hold", plain().or_without(vec![inside.clone()], "hidden").or_for_agents("agents"), "agents"),
        ("one put before", plain().or_for_agents("agents").first_without(vec![outside], "hidden"), "hidden"),
        ("one put before that does not hold", plain().or_for_agents("agents").first_without(vec![inside], "hidden"), "agents"),
    ];
    for (case, text, expected) in cases {
        // Act
        let (by_a_person, by_an_agent) = (text.for_reader(&person), text.for_reader(&agent));

        // Assert
        assert_eq!((by_a_person, text.text(), by_an_agent), ("all", "all", expected), "case: {case}");
    }
}

/// What follows is read by everybody, whichever text they read before it.
#[test]
fn followed_by_when_there_are_other_texts_should_add_the_sentence_to_each() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [person, agent] = accesses(&path(&folder, "mine"));

    // Act
    let text = TextByReader::new("It failed.").or_for_agents("Something failed.").followed_by("One file stayed.");

    // Assert
    assert_eq!((text.for_reader(&person), text.for_reader(&agent)), ("It failed. One file stayed.", "Something failed. One file stayed."));
}

/// Only a text without others is the same for everybody.
#[test]
fn is_for_everybody_when_there_is_another_text_should_be_false() {
    // Act
    let answers = [TextByReader::new("all").is_for_everybody(), TextByReader::new("all").or_for_agents("agents").is_for_everybody()];

    // Assert
    assert_eq!(answers, [true, false]);
}
