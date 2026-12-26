//! Unit tests for [`FileSentences`].

use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_platform::PathDestination;

use crate::{AgentFolders, FileAccess, FolderPlace, file_sentences::FileSentences};

/// Returns what a person and what an agent may use whose only folder is `mine`.
fn accesses(mine: &Path) -> [FileAccess; 2] {
    let connection = AgentConnectionId::new(7);
    TestAppContext::single().update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(mine).follow()]);
        [CommandOrigin::User, CommandOrigin::Agent(Some(connection))].map(|origin| FileAccess::of(app, origin))
    })
}

/// Returns `path` with where it leads.
fn followed(path: PathBuf) -> (PathBuf, Option<PathDestination>) {
    let destination = PathDestination::of(&path);
    (path, Some(destination))
}

#[test]
fn message_for_when_files_could_not_be_saved_should_name_those_inside_and_say_that_there_are_others() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [person, agent] = accesses(&folder.path().join("mine"));
    let inside = || followed(folder.path().join("mine/a.cs"));
    let outside = || followed(folder.path().join("other/b.cs"));
    let cases = [
        ("one inside", vec![vec![inside()]], "0."),
        ("two inside", vec![vec![inside()], vec![inside()]], "0.; 1."),
        ("one outside", vec![vec![outside()]], "A file could not be saved."),
        ("two outside", vec![vec![outside()], vec![outside()]], "A file could not be saved."),
        ("one of each", vec![vec![outside()], vec![inside()]], "1. Another file could not be saved."),
        ("two outside behind one inside", vec![vec![inside()], vec![outside()], vec![outside()]], "0. Other files could not be saved."),
        ("two outside in one sentence", vec![vec![inside()], vec![outside(), outside()]], "0. Other files could not be saved."),
        ("nobody looked where it leads", vec![vec![(inside().0, None)]], "A file could not be saved."),
        ("nobody knows which files", vec![Vec::new()], "A file could not be saved."),
    ];
    for (case, sentences, expected) in cases {
        let mut message = FileSentences::about_saving();
        for (index, files) in sentences.into_iter().enumerate() {
            message.add_naming(format!("{index}."), files);
        }

        // Act
        let (by_a_person, by_an_agent) = (message.message_for(&person), message.message_for(&agent));

        // Assert
        assert_eq!(by_an_agent.as_deref(), Some(expected), "case: {case}");
        assert_eq!(by_a_person, message.message(), "case: {case}");
    }
}

#[test]
fn within_when_called_twice_should_put_the_words_around_what_each_reader_is_told() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [person, agent] = accesses(&folder.path().join("mine"));
    let mut message = FileSentences::about_saving();
    message.add_naming("b.cs is locked.".to_owned(), vec![followed(folder.path().join("other/b.cs"))]);

    // Act
    let framed = message.within("no build: ", ".").within("Shop was not started: ", "!");

    // Assert
    assert_eq!(framed.message_for(&person).as_deref(), Some("Shop was not started: no build: b.cs is locked!"));
    assert_eq!(framed.message_for(&agent).as_deref(), Some("Shop was not started: no build: A file could not be saved!"));
}

#[test]
fn from_when_a_text_names_no_file_should_be_for_everybody() {
    // Arrange
    let [_person, agent] = accesses(Path::new("mine"));

    // Act
    let message = FileSentences::from("The build failed.".to_owned());

    // Assert
    assert!(message.is_for_everybody());
    assert_eq!(message.message_for(&agent).as_deref(), Some("The build failed."));
    assert_eq!(FileSentences::default().message(), None);
}
