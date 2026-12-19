//! Integration tests for Replace All in an open document while the user goes on working in it (FINDFILES-052, FINDFILES-057, UNDOREDO-046 and AGENTS.md
//! rules 24 and 25). The new text is worked out from the text at one moment, so each test goes through the moments at which something can come in between.

use std::path::{Path, PathBuf};

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;

use crate::{
    find_shell::{FindShell, STOP, file_name, found_files, value_at},
    replace_shell::{AFTER, BEFORE, REPLACE_ALL, UNDO, UNDO_STEPS, moments, on_disk, three_files},
};

/// What each replacement here is called in the list of steps.
const STEP: &str = "Replace 'Total' with 'Sum'";

/// Only the document that the user works in.
const CURRENT_DOCUMENT: [(&str, &str); 2] = [("matchCase", "true"), ("lookIn", "current-document")];

/// More places than are changed one by one when a step is undone.
const MANY_PLACES: usize = 1_200;

/// Returns the shell with a solution whose only file, `Cart.txt`, holds `contents` and is open, with the file's path.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(contents: &str) -> Result<(SolutionOnDisk, FindShell, PathBuf), String> {
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.txt", contents);
    files.add_project("App", &["Shop/App/Cart.txt"]);
    let shell = FindShell::new(&files)?;
    shell.open(&path);
    Ok((files, shell, path))
}

/// Returns a text of `count` lines, each with one match.
fn lines_with_matches(count: usize) -> String {
    "int Total = 1;\n".repeat(count)
}

/// Returns the text of the document at `path`, or an empty text when it has none.
fn text(shell: &FindShell, path: &Path) -> String {
    shell.text_in_editor(path).unwrap_or_default()
}

/// Returns whether the replacement has not ended.
fn is_running(shell: &FindShell) -> bool {
    value_at(&shell.results(), "/search/status") == "running"
}

/// Undoes every step of the document at `path`.
fn undo_everything(shell: &FindShell, path: &Path) {
    for _ in shell.steps(UNDO_STEPS, path) {
        shell.run(UNDO, &[("path", &path.to_string_lossy())]);
    }
}

/// Covers FINDFILES-052, UNDOREDO-046 and AGENTS.md rule 25: whatever is typed while the new text is worked out stays, and the matches in it are replaced too,
/// since they are in the text that is replaced in the end. What is typed after that is not touched. The replacement is one step, whenever it happens.
#[test]
fn replace_all_when_the_user_goes_on_typing_should_replace_every_match_there_is_in_the_end() {
    for count in [3, MANY_PLACES] {
        let original = lines_with_matches(count);
        let mut typed_before_count = 0;
        for moment in moments() {
            // Arrange
            let (_files, shell, path) = opened(&original).expect("the shell can be set up");
            let started = shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &CURRENT_DOCUMENT);
            assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
            shell.go_on(moment);
            let was_running = is_running(&shell);
            let mut expected_start = String::new();

            // Act
            for typed in ["a Total, ", "b Total, ", "c Total, "] {
                let is_replaced = !text(&shell, &path).ends_with(&original);
                shell.type_at_start(&path, typed);
                expected_start = if is_replaced { format!("{typed}{expected_start}") } else { format!("{}{expected_start}", typed.replace("Total", "Sum")) };
                typed_before_count += usize::from(!is_replaced);
                shell.step();
            }
            shell.settle();

            // Assert
            let expected = format!("{expected_start}{}", original.replace("Total", "Sum"));
            assert!(text(&shell, &path) == expected, "{count} places, moment {moment}: {:?}", text(&shell, &path).get(..60));
            let replacements = shell.steps(UNDO_STEPS, &path).iter().filter(|name| *name == STEP).count();
            assert_eq!(replacements, 1, "{count} places, moment {moment}: {:?}", shell.steps(UNDO_STEPS, &path));
            assert_eq!(on_disk(&path), original, "{count} places, moment {moment}: the file was written");
            undo_everything(&shell, &path);
            assert!(text(&shell, &path) == original, "{count} places, moment {moment}: after undoing everything: {:?}", text(&shell, &path).get(..60));
            if !was_running {
                break;
            }
        }
        assert!(typed_before_count > 3, "{count} places: there was only one moment before the text was replaced");
    }
}

/// Covers FINDFILES-052 and AGENTS.md rule 25: an edit can take a match away, make one, or move those behind it. What is replaced are the matches of the text
/// as it is then, at their places there.
#[test]
fn replace_all_when_an_edit_changes_the_matches_should_go_by_the_new_text() {
    let original = "Total one\nTo tal two\nTotal three\n";
    for (case, range, typed) in
        [("a match is torn apart", (2, 2), "-"), ("a match is made", (12, 13), ""), ("a match is deleted", (0, 6), ""), ("all is deleted", (0, 33), "")]
    {
        for moment in moments() {
            // Arrange
            let (_files, shell, path) = opened(original).expect("the shell can be set up");
            shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &CURRENT_DOCUMENT);
            shell.go_on(moment);
            let was_running = is_running(&shell);
            if text(&shell, &path) != original {
                break;
            }

            // Act
            shell.edit(&path, range, typed);
            let edited = text(&shell, &path);
            shell.settle();

            // Assert
            assert_ne!(edited, original, "{case}");
            assert_eq!(text(&shell, &path), edited.replace("Total", "Sum"), "{case}, moment {moment}");
            undo_everything(&shell, &path);
            assert_eq!(text(&shell, &path), original, "{case}, moment {moment}: after undoing everything");
            if !was_running {
                break;
            }
        }
    }
}

/// Covers FINDFILES-052, FINDFILES-055 and FINDFILES-057: the user can close a document while its new text is worked out. Nothing goes on running for it, and
/// the results say what became of its file: it has the new text, or it is named as left as it was.
#[test]
fn replace_all_when_the_document_is_closed_meanwhile_should_end_and_say_what_became_of_the_file() {
    for look_in in ["current-document", "all-open-documents", "entire-solution"] {
        let mut closed_before_count = 0;
        for moment in moments() {
            // Arrange
            let (files, [closed, open, _]) = three_files();
            let shell = FindShell::new(&files).expect("the shell can be set up");
            shell.open(&open);
            shell.open(&closed);
            let started = shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[("lookIn", look_in)]);
            assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
            shell.go_on(moment);
            let was_running = is_running(&shell);
            let was_replaced = text(&shell, &closed) == AFTER;

            // Act
            shell.close(&closed);
            shell.settle();

            // Assert
            let results = shell.results();
            let is_replaced = found_files(&results).contains(&"One.txt".to_owned());
            let is_named = value_at(&results, "/unwrittenFiles").as_array().into_iter().flatten().any(|file| file_name(file) == "One.txt");
            assert!(is_replaced != is_named, "{look_in}, moment {moment}: {results}");
            let expected = if is_replaced && !was_replaced { AFTER } else { BEFORE };
            assert_eq!(on_disk(&closed), expected, "{look_in}, moment {moment}: {results}");
            if look_in != "entire-solution" {
                assert_eq!(on_disk(&closed), BEFORE, "{look_in}, moment {moment}: a file that only its editor may change was written");
            }
            assert_eq!(value_at(&results, "/search/status"), "finished", "{look_in}, moment {moment}");
            assert!(!shell.is_enabled(STOP) && !shell.step(), "{look_in}, moment {moment}: something goes on running");
            if look_in != "current-document" {
                assert_eq!(text(&shell, &open), AFTER, "{look_in}, moment {moment}: the other document");
            }
            closed_before_count += usize::from(was_running && !was_replaced);
            if !was_running {
                break;
            }
        }
        assert!(closed_before_count > 1, "{look_in}: the document was never closed while its new text was worked out");
    }
}

/// Covers FINDFILES-052 and FINDFILES-057: as long as Rustide asks whether to save a document that is being closed, that is open. It gets its new text, and it
/// keeps it when the user cancels.
#[test]
fn replace_all_when_closing_the_document_is_cancelled_should_replace_in_it() {
    for moment in moments() {
        // Arrange
        let (_files, shell, path) = opened(BEFORE).expect("the shell can be set up");
        shell.type_at_start(&path, "typed ");
        shell.settle();
        shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &CURRENT_DOCUMENT);
        shell.go_on(moment);
        let was_running = is_running(&shell);

        // Act
        shell.run("window.close-document", &[("path", &path.to_string_lossy())]);
        let was_asked = shell.is_asking();
        shell.answer("Cancel");

        // Assert
        assert!(was_asked, "moment {moment}");
        assert_eq!((text(&shell, &path), on_disk(&path)), (format!("typed {AFTER}"), BEFORE.to_owned()), "moment {moment}");
        assert!(!shell.is_enabled(STOP), "moment {moment}");
        if !was_running {
            break;
        }
    }
}
