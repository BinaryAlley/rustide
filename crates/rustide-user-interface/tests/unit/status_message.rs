//! Unit tests for [`StatusMessage`]: which of the messages an agent reads that may not read the one that shows.

use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandId, CommandOrigin, Guarded};

use super::EARLIER_LIMIT;
use crate::{AgentFolders, CommandDispatcher, FolderPlace, READ_PROGRAM_OUTPUT, StatusMessage};

/// The file of a frame of which no agent is told, because there is no session.
const HIDDEN: &str = "/elsewhere/Vault.cs";

/// Shows `text` as a message about the frame in [`HIDDEN`].
fn show_about_frame(context: &TestAppContext, text: &str) {
    context.update(|app| StatusMessage::set_about_frame(app, text.to_owned(), Some(Path::new(HIDDEN))));
}

/// Shows `text` as a message that an agent reads only with Read Program Output.
fn show_guarded(context: &TestAppContext, text: &str) {
    context.update(|app| StatusMessage::set_guarded(app, Guarded::new(text.to_owned(), Some(&READ_PROGRAM_OUTPUT))));
}

/// Returns the message that an agent reads while exactly `permissions` are on.
fn read_by_agent(context: &TestAppContext, permissions: &[&'static str]) -> String {
    let names_on = permissions.iter().copied().collect();
    let read = |app: &mut gpui::App| StatusMessage::text_for_reader(app).to_string();
    context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, read))
}

/// Returns the message that the person reads.
fn read_by_person(context: &TestAppContext) -> String {
    context.read(|app| StatusMessage::text_for_reader(app).to_string())
}

/// Covers DEBUGRUN-117: a message about a frame that an agent is not told of gives this agent the text before, whatever it is permitted, and a person the
/// message. One about external code, which has no file, is told to everybody.
#[test]
fn set_about_frame_when_an_agent_is_not_told_of_the_frame_should_tell_it_the_message_before() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StatusMessage::set(app, "first"));

    // Act
    show_about_frame(&context, "Vault.cs is gone");
    let hidden = [read_by_agent(&context, &[]), read_by_agent(&context, &[READ_PROGRAM_OUTPUT.name]), read_by_person(&context)];
    context.update(|app| StatusMessage::set_about_frame(app, "no source", None));
    let external = [read_by_agent(&context, &[]), read_by_person(&context)];

    // Assert
    assert_eq!(hidden, ["first", "first", "Vault.cs is gone"]);
    assert_eq!(external, ["no source", "no source"]);
}

/// Covers DEBUGRUN-117 with DEBUGRUN-082: what stood there before a message about a hidden frame is the last message that this agent may read, not the last one
/// that everybody may.
#[test]
fn set_about_frame_when_the_message_before_needs_a_permission_should_go_by_the_permission() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StatusMessage::set(app, "first"));
    show_guarded(&context, "token7413 was not found");

    // Act
    show_about_frame(&context, "Vault.cs is gone");

    // Assert
    let read = [&[][..], &[READ_PROGRAM_OUTPUT.name]].map(|permissions| read_by_agent(&context, permissions));
    assert_eq!(read, ["first", "token7413 was not found"]);
}

/// Covers DEBUGRUN-044 with DEBUGRUN-117: once a message about a hidden frame is taken back, everybody reads that Rustide is ready. When another message has
/// come since, that one stays, and the one that was taken back is told to nobody.
#[test]
fn take_back_when_the_message_is_about_a_frame_should_make_everybody_read_that_rustide_is_ready() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StatusMessage::set(app, "first"));
    show_about_frame(&context, "Vault.cs is gone");
    let other = TestAppContext::single();
    show_about_frame(&other, "Vault.cs is gone");
    show_guarded(&other, "token7413 was not found");

    // Act
    for each in [&context, &other] {
        each.update(|app| StatusMessage::take_back(app, "Vault.cs is gone"));
    }

    // Assert
    assert_eq!([read_by_agent(&context, &[]), read_by_person(&context)], [StatusMessage::READY; 2]);
    assert_eq!([read_by_agent(&other, &[]), read_by_person(&other)], [StatusMessage::READY, "token7413 was not found"]);
}

/// Covers RESTORE-052: a message with a command that an agent may not read gives this agent the text before, and a person the message and its command.
#[test]
fn set_guarded_with_command_when_an_agent_may_not_read_it_should_tell_it_the_message_before() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StatusMessage::set(app, "first"));
    let text = Guarded::new("token7413 was not restored".to_owned(), Some(&READ_PROGRAM_OUTPUT));

    // Act
    context.update(|app| StatusMessage::set_guarded_with_command(app, text, CommandId::new("view.error-list")));

    // Assert
    let read = [&[][..], &[READ_PROGRAM_OUTPUT.name]].map(|permissions| read_by_agent(&context, permissions));
    assert_eq!(read, ["first", "token7413 was not restored"]);
    assert_eq!(read_by_person(&context), "token7413 was not restored");
    assert_eq!(context.read(StatusMessage::command), Some(CommandId::new("view.error-list")));
}

/// Covers REFS-056: an agent that may not use each of the files reads the other text, and a person always the message.
#[test]
fn set_naming_files_when_an_agent_may_not_use_one_of_them_should_tell_it_the_other_text() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a folder can be made");
    let connection = AgentConnectionId::new(7);
    context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(folder.path())]));
    let (own, hidden) = (folder.path().join("Shop.csproj"), PathBuf::from(HIDDEN));
    let read = |app: &mut gpui::App| StatusMessage::text_for_reader(app).to_string();

    for (files, expected) in [(Vec::new(), "all of it"), (vec![own.clone()], "all of it"), (vec![own, hidden], "less")] {
        // Act
        context.update(|app| StatusMessage::set_naming_files(app, "all of it", files.clone(), "less"));
        let by_agent = context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(connection)), read));

        // Assert
        assert_eq!([by_agent, read_by_person(&context)], [expected, "all of it"], "case: {files:?}");
    }
}

/// However many messages an agent may not read come one after the other, only some of them are kept, and always the last one that everybody may read.
#[test]
fn set_about_frame_when_many_messages_come_should_keep_the_last_one_for_everybody() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StatusMessage::set(app, "first"));

    // Act
    for number in 0..EARLIER_LIMIT * 3 {
        show_about_frame(&context, &format!("Vault{number}.cs is gone"));
    }

    // Assert
    assert_eq!(context.read(|app| StatusMessage::current(app).earlier.len()), EARLIER_LIMIT);
    assert_eq!(read_by_agent(&context, &[]), "first");
}
