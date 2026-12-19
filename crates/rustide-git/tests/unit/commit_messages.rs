//! Unit tests for [`CommitMessages`].

use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use tempfile::TempDir;

use crate::commit_messages::{CommitMessages, committed_text};

/// Returns messages that are kept in `folder`, or in memory only without one.
fn messages_in(context: &TestAppContext, folder: Option<PathBuf>) -> CommitMessages {
    CommitMessages::new(folder, &context.background_executor)
}

#[test]
fn set_text_when_there_is_no_repository_should_keep_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let mut messages = messages_in(&context, None);

    // Act
    let is_kept = messages.set_text("a message");

    // Assert
    assert!(!is_kept);
    assert_eq!(messages.text(), "");
}

/// A slow disk must not replace what the user has typed meanwhile, and a merge must not fill a box whose text is not known yet.
#[test]
fn finish_loading_when_the_user_has_typed_meanwhile_should_keep_the_typed_text() {
    // Arrange
    let context = TestAppContext::single();
    let folder = TempDir::new().expect("a temporary folder can be created");
    let (typed, untouched) = (Path::new("/work/Typed"), Path::new("/work/Untouched"));
    let mut messages = messages_in(&context, Some(folder.path().to_owned()));
    let are_read = [messages.show(typed).is_some(), messages.set_text("typed"), messages.show(untouched).is_some()];
    messages.fill_in(Some("Merge branch 'topic'"));
    let while_loading = messages.text().to_owned();

    // Act
    for top_folder in [typed, untouched] {
        messages.finish_loading(top_folder, "kept".to_owned());
    }

    // Assert
    assert_eq!(are_read, [true; 3]);
    assert_eq!(while_loading, "");
    assert_eq!(messages.text(), "kept");
    assert!(messages.show(typed).is_none(), "it is read only once");
    assert_eq!(messages.text(), "typed");
}

/// Covers GITCHANGES-031: a message is deleted with the commit, also when another repository is shown by then.
#[test]
fn finish_commit_when_another_repository_is_shown_should_empty_the_committed_one() {
    // Arrange
    let context = TestAppContext::single();
    let (first, second) = (Path::new("/work/First"), Path::new("/work/Second"));
    let mut messages = messages_in(&context, None);
    for top_folder in [first, second] {
        assert!(messages.show(top_folder).is_none(), "without a folder nothing is read");
        messages.set_text("the same text");
    }

    // Act
    messages.finish_commit(first, "the same text");

    // Assert
    assert_eq!(messages.text(), "the same text");
    assert!(messages.show(first).is_none());
    assert_eq!(messages.text(), "");
}

/// Covers GITCHANGES-032.
#[test]
fn committed_text_when_there_is_nothing_to_see_should_be_empty() {
    for text in ["", "\n", " \t\r\n\u{a0}\n"] {
        // Act
        let committed = committed_text(text);

        // Assert
        assert_eq!(committed, "", "case: {text:?}");
    }
}
