//! Integration tests for what an agent sees and does with bookmarks (BOOKMARK-060, BOOKMARK-061).

use std::fs;

use rustide_commands::CommandOutcome;
use tempfile::TempDir;

use crate::bookmarks_shell::{BookmarksShell, CART};

/// Returns a shell with a bookmark on line 5 of `Shop/Cart.cs`, in the folder "Mine", and one on line 3 of a file outside the solution, in the folder "Secret",
/// with the path of that file and what deletes it.
#[expect(clippy::expect_used, reason = "a shell or a file that cannot be set up must fail the test that needs it")]
fn shell_with_outside_bookmark() -> (BookmarksShell, String, TempDir) {
    let shell = BookmarksShell::new().expect("the shell sets up");
    let outside = tempfile::tempdir().expect("a folder can be made");
    let path = outside.path().join("Private.cs");
    fs::write(&path, CART).expect("the file can be written");
    let path = path.to_string_lossy().into_owned();
    shell.set("Cart.cs", &[5]);
    shell.run("edit.toggle-bookmark", &[("file", &path), ("line", "3")]);
    for (folder, file, line) in [("Mine", shell.path("Cart.cs").to_string_lossy().into_owned(), "5"), ("Secret", path.clone(), "3")] {
        shell.run("bookmarks.new-folder", &[("name", folder)]);
        shell.run("bookmarks.move", &[("file", &file), ("line", line), ("into", folder)]);
    }
    (shell, path, outside)
}

/// Covers BOOKMARK-061: neither state tells an agent of a bookmark outside its folders, nor of the folder that holds nothing else.
#[test]
fn states_when_an_agent_reads_them_should_say_nothing_of_other_files() {
    // Arrange
    let (shell, _, _outside) = shell_with_outside_bookmark();

    for state in ["editor.bookmarks", "bookmarks.window"] {
        // Act
        let (given, whole) = (shell.state_for_agent(state).to_string(), shell.state(state).to_string());

        // Assert
        assert!(whole.contains("Private.cs") && whole.contains("Secret"), "{state}: {whole}");
        assert!(!given.contains("Private.cs") && !given.contains("Secret"), "{state}: {given}");
        assert!(given.contains("Cart.cs") && given.contains("Mine"), "{state}: {given}");
    }
}

/// Covers BOOKMARK-061: an agent that names a bookmark or a folder that it is not given gets the answer for one that is not there.
#[test]
fn commands_when_an_agent_names_what_it_is_not_given_should_refuse_as_if_there_were_none() {
    // Arrange
    let (shell, path, _outside) = shell_with_outside_bookmark();
    let commands: [(&'static str, &[(&str, &str)]); 3] =
        [("bookmarks.rename", &[("name", "x")]), ("bookmarks.set-enabled", &[("on", "false")]), ("bookmarks.select-row", &[])];

    for (command, more) in commands {
        let with = |name: [(&'static str, String); 2]| {
            let pairs: Vec<(&str, &str)> =
                name.iter().filter(|(_, value)| !value.is_empty()).map(|(key, value)| (*key, &**value)).chain(more.iter().copied()).collect();
            shell.run_as_agent(&[], command, &pairs)
        };

        // Act
        let hidden = with([("file", path.clone()), ("line", "3".to_owned())]);
        let absent = with([("file", path.clone()), ("line", "4".to_owned())]);
        let hidden_folder = with([("folder", "Secret".to_owned()), ("line", String::new())]);
        let absent_folder = with([("folder", "Nothing".to_owned()), ("line", String::new())]);

        // Assert
        assert!(matches!(hidden, CommandOutcome::Failed { .. }), "{command}: {hidden:?}");
        assert_eq!((hidden, hidden_folder), (absent, absent_folder), "{command}");
    }
    assert_eq!(shell.enabled(), [true, true]);
}

/// Covers BOOKMARK-061: an agent sets no bookmark in a file outside its folders, and goes to none there.
#[test]
fn toggle_and_next_when_an_agent_runs_them_should_stay_in_its_folders() {
    // Arrange
    let (shell, path, _outside) = shell_with_outside_bookmark();

    // Act
    let set = shell.run_as_agent(&[], "edit.toggle-bookmark", &[("file", &path), ("line", "1")]);
    let gone_to = [(); 2].map(|()| {
        shell.run_as_agent(&[], "edit.next-bookmark", &[]);
        shell.caret()
    });

    // Assert
    assert!(matches!(set, CommandOutcome::Failed { .. }), "{set:?}");
    assert_eq!(gone_to, [(); 2].map(|()| Some(("Cart.cs".to_owned(), 5))));
    assert_eq!(shell.lines(), [5, 3]);
}

/// Covers BOOKMARK-061: switching all leaves those alone that the agent is not given, and does not say whether there are any.
#[test]
fn enable_all_when_an_agent_runs_it_should_leave_other_files() {
    // Arrange
    let (shell, _, _outside) = shell_with_outside_bookmark();

    // Act
    let outcome = shell.run_as_agent(&[], "edit.enable-all-bookmarks", &[]);

    // Assert
    assert_eq!((outcome, shell.enabled()), (CommandOutcome::Completed, vec![false, true]));
    assert!(!shell.status().contains("Private"), "{}", shell.status());
}

/// Covers BOOKMARK-061: removing them all or in the document needs the permission, and the question is for the user alone.
#[test]
fn clearing_when_an_agent_runs_it_should_need_the_permission_and_the_user() {
    // Arrange
    let (shell, _, _outside) = shell_with_outside_bookmark();
    shell.open("Cart.cs");

    // Act
    let refused = ["edit.clear-bookmarks", "edit.clear-all-bookmarks-in-document"].map(|command| shell.run_as_agent(&[], command, &[]));
    let still_there = shell.lines();
    let asked = shell.run_as_agent(&["Discard Unsaved Work"], "edit.clear-bookmarks", &[]);
    let CommandOutcome::Asked { question } = asked else { panic!("{asked:?}") };
    let answer = [("question", &*question.to_string()), ("answer", "yes")];
    shell.run_as_agent(&["Discard Unsaved Work"], "window.answer-question", &answer);
    let after_its_answer = shell.lines();

    // Assert
    assert!(refused.iter().all(|outcome| *outcome != CommandOutcome::Completed), "{refused:?}");
    assert_eq!((still_there, after_its_answer), (vec![5, 3], vec![5, 3]));
}

/// Covers BOOKMARK-061: a folder stays when a bookmark is in it that the agent is not given.
#[test]
fn delete_when_an_agent_deletes_a_shared_folder_should_leave_it() {
    // Arrange
    let (shell, path, _outside) = shell_with_outside_bookmark();
    shell.run("bookmarks.move", &[("file", &path), ("line", "3"), ("into", "Mine")]);

    // Act
    shell.run_as_agent(&[], "bookmarks.select-row", &[("folder", "Mine")]);
    let outcome = shell.run_as_agent(&[], "bookmarks.delete", &[]);

    // Assert
    let state = shell.state("editor.bookmarks").to_string();
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert!(state.contains("Mine"), "{state}");
    assert_eq!(shell.lines().len(), 2);
}

/// Covers BOOKMARK-061: an agent can say yes to deleting a folder only with the permission.
#[test]
fn delete_when_an_agent_deletes_its_folder_should_need_the_permission_for_a_yes() {
    // Arrange
    let (shell, _, _outside) = shell_with_outside_bookmark();
    let path = shell.path("Cart.cs").to_string_lossy().into_owned();
    shell.run("bookmarks.new-folder", &[("name", "Shared")]);
    shell.run("bookmarks.move", &[("file", &path), ("line", "5"), ("into", "Shared")]);
    shell.run_as_agent(&[], "bookmarks.select-row", &[("folder", "Shared")]);
    let asked = shell.run_as_agent(&[], "bookmarks.delete", &[]);
    let CommandOutcome::Asked { question } = asked else { panic!("{asked:?}") };
    let answer = [("question", &*question.to_string()), ("answer", "yes")];

    // Act
    let refused = shell.run_as_agent(&[], "window.answer-question", &answer);
    let after_refusal = shell.lines();
    shell.run_as_agent(&["Discard Unsaved Work"], "window.answer-question", &answer);

    // Assert
    assert_ne!(refused, CommandOutcome::Completed);
    assert_eq!((after_refusal.len(), shell.lines()), (2, vec![3]));
}

/// Covers BOOKMARK-044: only the user gets the text box for a name, and an agent has to give the name.
#[test]
fn rename_when_an_agent_gives_no_name_should_open_no_box() {
    // Arrange
    let (shell, _, _outside) = shell_with_outside_bookmark();

    // Act
    let outcome = shell.run_as_agent(&[], "bookmarks.rename", &[("folder", "Mine")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.state("bookmarks.window").get("isRenaming"), Some(&false.into()));
}
