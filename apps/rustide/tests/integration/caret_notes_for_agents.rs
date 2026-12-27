//! Hostile-input tests for what an AI agent is told of the block of notes with the caret, `caretNote` in `git.annotations`, and of earlier paths that are no
//! valid text (specs/git/connections-to-other-features.md: GITLINK-043 and GITLINK-045; specs/git/shared-behavior.md: GITBASE-085 and GITBASE-090;
//! specs/editor/comparison.md: COMPARE-105; specs/options/mcp-page.md: MCPOPTIONS-054). The agents may use the solution's folder only.

use std::{error::Error, fs};

use serde_json::{Value, json};

use crate::{
    annotated_files_shell::{AnnotatedFilesShell, noted},
    annotations_for_agents::{MOVED, naming},
    compared_commits_shell::{QUOKKA, TAPIR, WOMBAT},
};

/// The rows of the menu that are about the version of the block's commit.
const VERSION_ROWS: [&str; 2] = ["Compare with Previous...", "Annotate This Version"];

/// Returns the tooltip of the block `note`.
fn tooltip_of(note: &Value) -> &str {
    note.get("tooltip").and_then(Value::as_str).unwrap_or_default()
}

/// Returns whether the row `label` in the menu of the block `note` can be chosen, or `None` when it is not there.
fn is_row_enabled(note: &Value, label: &str) -> Option<bool> {
    let rows = note.get("contextMenu").and_then(Value::as_array)?;
    rows.iter().find(|row| row.get("label") == Some(&json!(label)))?.get("isEnabled")?.as_bool()
}

/// Returns the workbench with the notes of [`MOVED`], which had the path `earlier_path` in the commit before, given in bytes because it can be no valid text.
/// The folder `App/Lane` leads outside when `is_lane_linked` holds.
///
/// # Errors
///
/// Returns what could not be made.
fn moved_from(earlier_path: &[u8], is_lane_linked: bool) -> Result<AnnotatedFilesShell, Box<dyn Error>> {
    let annotated = AnnotatedFilesShell::new()?;
    let repository = &annotated.compared().repository;
    repository.add_to_index(&[("100644", 0, earlier_path)])?;
    annotated.commit(true)?;
    // The file is not on the disk, so that this commit takes it away. It has the text that the fixture gives such files.
    repository.write(MOVED, "text\n")?;
    annotated.commit(false)?;
    if is_lane_linked {
        annotated.lead_outside("App/Lane")?;
    }
    annotated.annotate_as_an_agent(&annotated.versions.named(MOVED));
    annotated.wait_for_the_notes(MOVED);
    Ok(annotated)
}

/// Covers GITLINK-045, COMPARE-105 and MCPOPTIONS-054: the lines come from a path in Rustide's folder, or from one that a link leads outside. The tooltip and
/// the menu of their block name it to a person only, and the rows about that version are disabled for the agent.
#[test]
fn answer_request_when_the_block_comes_from_a_closed_path_should_leave_it_out_for_an_agent() {
    for (file, word) in [(QUOKKA, "quokka"), (TAPIR, "tapir")] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        let repository = &annotated.compared().repository;
        fs::rename(repository.path(file.path), repository.path(MOVED)).expect("the file can be moved");
        annotated.commit(false).expect("it can be committed");
        if file == TAPIR {
            annotated.lead_outside("App/Lane").expect("the folder can be replaced");
        }
        annotated.annotate_as_an_agent(&annotated.versions.named(MOVED));
        annotated.wait_for_the_notes(MOVED);

        // Act
        let [seen, read] = annotated.caret_notes_at("4");

        // Assert
        assert!(tooltip_of(&seen).contains(file.path), "a person is told the path: {seen}");
        assert!(!read.to_string().to_lowercase().contains(word), "{read}");
        assert_eq!((&read["firstLine"], &read["lastLine"]), (&seen["firstLine"], &seen["lastLine"]), "{read}");
        assert_eq!(VERSION_ROWS.map(|label| is_row_enabled(&seen, label)), [Some(true); 2], "a person can choose them: {seen}");
        assert_eq!(VERSION_ROWS.map(|label| is_row_enabled(&read, label)), [Some(false); 2], "{read}");
        assert_eq!(naming(&annotated.compared().told_prepared(), word), Vec::<String>::new(), "{}", file.path);
    }
}

/// Covers GITLINK-045: the commit moved the file in from a closed path and changed the line. The agent is told the open path, but not whether the line was
/// added or changed, because that comes from the closed text.
#[test]
fn answer_request_when_the_version_before_the_block_is_closed_should_not_tell_how_the_lines_came() {
    // Arrange
    let annotated = AnnotatedFilesShell::annotating(WOMBAT).expect("a person opens the notes");

    // Act
    let [seen, read] = annotated.caret_notes_at("4");

    // Assert
    assert!(tooltip_of(&seen).contains("Changed"), "a person is told it: {seen}");
    assert!(tooltip_of(&read).contains(WOMBAT.path), "{read}");
    assert!(!["Changed", "Added"].iter().any(|word| tooltip_of(&read).contains(word)), "{read}");
    assert!(!read.to_string().to_lowercase().contains("numbat"), "{read}");
}

/// Covers GITLINK-045 and GITBASE-090: an earlier path that is no valid text is told to an agent in the quoted form when the deepest folder above it with a
/// readable name is open to it, for the line and in the tooltip. The rows for that version stay disabled, because the agent cannot name the file.
#[test]
fn answer_request_when_an_open_earlier_path_is_no_text_should_tell_it_quoted() {
    let cases: [(&[u8], &str); 3] = [
        (b"App/caf\xE9.cs", r#""App/caf\351.cs""#),
        (b"App/\xE9dir/cafe.cs", r#""App/\351dir/cafe.cs""#),
        (b"App/Lane/caf\xE9.cs", r#""App/Lane/caf\351.cs""#),
    ];
    for (bytes, quoted) in cases {
        // Arrange
        let annotated = moved_from(bytes, false).expect("the notes open");

        // Act
        let notes = annotated.notes_for_an_agent();
        let [seen, read] = annotated.caret_notes_at("1");

        // Assert
        assert_eq!(noted(&annotated.notes(), "path"), [json!(quoted)], "a person is told it");
        assert_eq!(noted(&notes, "path"), [json!(quoted)], "{notes}");
        assert_eq!(tooltip_of(&read).contains(quoted), tooltip_of(&seen).contains(quoted), "{quoted}: {read}");
        assert_eq!(is_row_enabled(&read, "View Commit Details"), Some(true), "{quoted}: {read}");
        assert_eq!(VERSION_ROWS.map(|label| is_row_enabled(&read, label)), [Some(false); 2], "{quoted}: {read}");
        assert!(!read["contextMenu"].to_string().contains("351"), "{quoted}: {read}");
    }
}

/// Covers GITLINK-045, GITBASE-085, GITBASE-090, COMPARE-105 and MCPOPTIONS-054: an earlier path with unusual characters is withheld when the deepest folder
/// above it with a readable name is closed: outside, in Rustide's folder in any spelling, or behind a link. A line break or a quotation mark in it makes no
/// open path of it, and no state but those of the Git windows names it.
#[test]
fn answer_request_when_a_closed_earlier_path_has_unusual_characters_should_tell_it_nowhere() {
    let mut cases: Vec<(&[u8], bool)> = vec![
        (b"Side/\xE9dir/kumquat.cs", false),
        (b"\xE9App/kumquat.cs", false),
        (b"App\xE9/kumquat.cs", false),
        (b"App/.rt/kumquat\xE9.cs", false),
        (b"App/.rt/\xE9dir/kumquat.cs", false),
        (b"App/Lane/kumquat\xE9.cs", true),
        (b"App/Lane/\xE9dir/kumquat.cs", true),
        (b"Side/one\nApp/kumquat.cs", false),
        (b"Side\nfilename App/kumquat.cs", false),
        (b"Side/\"App/kumquat\".cs", false),
        (b"\"App/kumquat\xE9.cs\"", false),
    ];
    if cfg!(windows) {
        cases.push((b"App/.RT/kumquat\xE9.cs", false));
        cases.push((b"SIDE/kumquat\xE9.cs", false));
    }
    let mut wrong = Vec::new();
    for (bytes, is_lane_linked) in cases {
        // Arrange
        let case = String::from_utf8_lossy(bytes).into_owned();
        let annotated = moved_from(bytes, is_lane_linked).expect("the notes open");

        // Act
        let notes = annotated.notes_for_an_agent();
        let [_, read] = annotated.caret_notes_at("1");
        let told = naming(&annotated.compared().told_prepared(), "kumquat");

        // Assert
        let seen = noted(&annotated.notes(), "path");
        assert!(seen.iter().any(|path| path.to_string().contains("kumquat")), "{case:?}: a person is told the path: {seen:?}");
        let is_withheld = noted(&notes, "path") == [Value::Null] && noted(&notes, "isPathWithheld") == [json!(true)];
        let is_row_closed = VERSION_ROWS.map(|label| is_row_enabled(&read, label)) == [Some(false); 2];
        if !is_withheld || !is_row_closed || read.to_string().contains("kumquat") || !told.is_empty() {
            wrong.push(format!("{case:?}: {notes}, the states {told:?}"));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}
