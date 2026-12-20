//! Integration tests for the search in only a part of the active document, which other features ask for (QUICKFIND-017).

use std::path::PathBuf;

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;

use crate::{
    find_shell::{FIND_ALL, FindShell, REFRESH, many_files, places, refusal},
    window_shell::WindowShell,
};

/// Lists the matches of `Total` in the second line and the first word of the third one, which the results call `Middle`.
const IN_THE_MIDDLE: [(&str, &str); 4] = [("text", "Total"), ("lookIn", "current-document"), ("searchedParts", "6-11,12-17"), ("partLabel", "Middle")];

/// Returns a shell with one open file, its path, and what keeps it on the disk.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test whose shell cannot be set up must fail")]
fn opened() -> (FindShell, PathBuf, SolutionOnDisk) {
    let files = many_files(1);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let path = files.path("Shop/App/File000.txt");
    shell.open(&path);
    (shell, path, files)
}

/// Only the matches in the parts are listed. Refresh looks where they have moved to, and what is typed in them
/// belongs to them.
#[test]
fn find_all_when_given_parts_should_list_and_refresh_only_them() {
    // Arrange
    let (shell, path, _files) = opened();

    // Act
    shell.run(FIND_ALL, &IN_THE_MIDDLE);
    let found = places(&shell.results());
    shell.edit(&path, (0, 0), "Total\n");
    shell.edit(&path, (14, 14), "Total");
    shell.run(REFRESH, &[]);

    // Assert
    let at = |line, column| ("File000.txt".to_owned(), line, column);
    assert_eq!((found, places(&shell.results())), (vec![at(3, 1)], vec![at(3, 3), at(4, 1)]));
}

/// The line above the results that repeats the search names the parts as the feature that asked for them does.
#[test]
fn description_when_parts_were_searched_should_name_them() {
    // Arrange
    let files = many_files(1);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/File000.txt"));

    // Act
    windows.shell.run(FIND_ALL, &IN_THE_MIDDLE);

    // Assert
    assert_eq!(windows.results_window("description"), "Find all \"Total\", Middle");
}

/// Results follow an edit that is made before the search has come to the document, as they are from the text as it was.
#[test]
fn find_all_when_the_document_is_edited_meanwhile_should_search_the_text_as_it_was() {
    // Arrange
    let (shell, path, _files) = opened();

    // Act
    shell.start(FIND_ALL, &IN_THE_MIDDLE);
    shell.edit(&path, (0, 0), "\n");
    shell.settle();

    // Assert
    assert_eq!(places(&shell.results()), [("File000.txt".to_owned(), 4, 1)]);
}

/// After the document was closed nobody knows where the parts are, so Refresh says so and leaves the results.
#[test]
fn refresh_when_the_document_of_the_parts_was_closed_should_refuse() {
    // Arrange
    let (shell, _, _files) = opened();
    shell.run(FIND_ALL, &IN_THE_MIDDLE);
    let before = places(&shell.results());
    shell.run("window.close-document", &[]);

    // Act
    let outcome = shell.run(REFRESH, &[]);

    // Assert
    assert!(refusal(&outcome).is_some_and(|message| message.contains("closed")), "{outcome:?}");
    assert_eq!((before.len(), places(&shell.results())), (1, before));
}

/// Parts that make no sense, or of something else than the current document, are refused.
#[test]
fn find_all_when_the_parts_make_no_sense_should_refuse() {
    let (shell, _, _files) = opened();
    for (look_in, parts) in [("current-document", "here"), ("current-document", ""), ("entire-solution", "0-5")] {
        // Act
        let outcome = shell.run(FIND_ALL, &[("text", "Total"), ("lookIn", look_in), ("searchedParts", parts)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{look_in}, {parts}: {outcome:?}");
    }
}
