//! Hostile-input tests for what an AI agent is told of the tab that shows who changed each line of a file (specs/git/connections-to-other-features.md:
//! GITLINK-040 to GITLINK-042, GITLINK-044 and GITLINK-045; specs/editor/comparison.md: COMPARE-105; specs/git/shared-behavior.md: GITBASE-085, GITBASE-090 and
//! GITBASE-098; specs/options/mcp-page.md: MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062). The agents may use the solution's folder only, unless a test
//! says otherwise.

use std::fs;

use rustide_commands::{AgentConnectionId, CommandOutcome};
use rustide_user_interface::{AgentConnections, AgentFolders, FolderPlace, OUTSIDE_REFUSAL};
use serde_json::{Value, json};

use crate::{
    annotated_files_shell::{ANNOTATE, ANNOTATIONS, AnnotatedFilesShell, DOCUMENTS, message_in, noted, without_the_caret_note},
    compared_commits_shell::{DifferingFile, HERON, OKAPI, QUOKKA, TAPIR, WOMBAT, withheld},
    compared_versions_shell::telling_lines,
    comparison_ways_for_agents::has_run,
};

/// The number of lines that the text of a [`DifferingFile`] has.
const LINE_COUNT: usize = 6;

/// A file in the solution's folder to which the tests move other ones.
pub(crate) const MOVED: &str = "App/Toucan.cs";

/// Commands that move, select or change something in the active editor, with their arguments.
const EDITOR_COMMANDS: [(&str, &[(&str, &str)]); 5] =
    [("edit.select-all", &[]), ("edit.copy", &[]), ("edit.cut", &[]), ("editor.insert-text", &[("text", "written by an agent")]), ("edit.quick-find", &[])];

/// Returns every line of the text of `file`.
fn every_line(file: DifferingFile) -> Vec<String> {
    file.text().lines().map(ToOwned::to_owned).collect()
}

/// Returns the names of the states in `told`, but those of the Git windows, which name every changed file (GITBASE-085), that hold `word` in any letter case.
pub(crate) fn naming(told: &[(String, String)], word: &str) -> Vec<String> {
    let is_naming = |(id, value): &&(String, String)| (id == ANNOTATIONS || !id.starts_with("git.")) && value.to_lowercase().contains(word);
    told.iter().filter(is_naming).map(|(id, _)| id.clone()).collect()
}

/// Covers GITLINK-045, GITBASE-085, COMPARE-105, MCPOPTIONS-054 and MCPOPTIONS-062: of a tab that a person opened on a closed file, also one that a link leads
/// outside, an agent reads only that the notes are withheld. No state holds a line of the text or a commit of it, also after commands of the editor, and the
/// agent copies nothing.
#[test]
fn answer_request_when_a_person_annotates_a_closed_file_should_tell_an_agent_nothing_of_it() {
    let mut wrong = Vec::new();
    for file in [OKAPI, QUOKKA, TAPIR] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        if file == TAPIR {
            annotated.lead_lane_outside(Some(&file.text())).expect("the folder can be replaced");
        }
        annotated.annotate_as_a_person(file.path).expect("a person opens the notes");
        let lines = every_line(file);

        // Act
        let unprepared = annotated.compared().read_as(AgentConnectionId::new(7), ANNOTATIONS);
        let mut told = annotated.compared().told_prepared();
        let (by_a_person, by_an_agent) = annotated.copies();
        for (id, pairs) in EDITOR_COMMANDS {
            let answer = annotated.compared().comparison.run_as_an_agent(id, pairs);
            told.push((id.to_owned(), format!("{answer:?}")));
        }
        told.extend(annotated.compared().told_prepared());
        let read = annotated.notes_for_an_agent();

        // Assert
        assert_eq!((unprepared, read), (withheld(), withheld()), "{}", file.path);
        assert_eq!((by_a_person, by_an_agent), (file.text(), None), "{}", file.path);
        wrong.extend(telling_lines(&told, &lines).into_iter().map(|what| format!("{}: {what}", file.path)));
        assert_eq!(annotated.notes()["lineCount"], json!(LINE_COUNT), "{}: the person still has the notes", file.path);
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers GITLINK-041: where tabs are listed, an agent is told the title without the commit, whether or not the file is open to it. A person sees the commit.
#[test]
fn answer_request_when_an_agent_lists_the_tabs_should_leave_the_commit_out_of_the_title() {
    for file in [HERON, OKAPI, QUOKKA] {
        // Arrange
        let annotated = AnnotatedFilesShell::annotating(file).expect("a person opens the notes");
        let [_, commit] = annotated.compared().commits();
        let short: String = commit.chars().take(8).collect();

        // Act
        let told = annotated.compared().told_prepared();

        // Assert
        let seen = annotated.compared().shell().state(DOCUMENTS).to_string();
        assert!(seen.contains(&format!("({short}) (Annotated)")), "{}: {seen}", file.path);
        let naming: Vec<&String> = told.iter().filter(|(id, value)| !id.starts_with("git.") && value.contains(&short)).map(|(id, _)| id).collect();
        assert_eq!(naming, Vec::<&String>::new(), "{}", file.path);
    }
}

/// Covers GITLINK-045, GITBASE-085 and COMPARE-105: an agent has the notes open and reads them. Once a link leads the file outside, the next reading tells it
/// only that they are withheld, and no state gives a line of the text that is outside.
#[test]
fn answer_request_when_a_link_closes_the_annotated_file_should_stop_telling_an_agent() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
    let opened = annotated.annotate_as_an_agent(&annotated.versions.named(TAPIR.path));
    annotated.wait_for_the_notes(TAPIR.path);
    let read_before = annotated.notes_for_an_agent();
    annotated.lead_lane_outside(Some("leaked\n")).expect("the folder can be replaced");

    // Act
    let read = annotated.notes_for_an_agent();
    let told = annotated.compared().told_prepared();

    // Assert
    assert!(has_run(&opened), "{opened:?}");
    assert_eq!(noted(&read_before, "path"), vec![json!(TAPIR.path); LINE_COUNT], "it is open to the agent at first: {read_before}");
    assert_eq!(read, withheld());
    assert_eq!(naming(&told, "leaked"), Vec::<String>::new());
    assert_eq!(noted(&annotated.notes(), "isCommitted").len(), LINE_COUNT, "the person still has the notes");
}

/// Covers GITLINK-045, GITBASE-085 and MCPOPTIONS-062: a file was moved in from a closed path. The agent that opens its notes gets those of the lines from
/// there, which say that a path is withheld, and no state but those of the Git windows tells that path.
#[test]
fn answer_request_when_lines_come_from_a_closed_path_should_tell_that_path_in_no_state() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");

    // Act
    let answer = annotated.annotate_as_an_agent(&annotated.versions.named(WOMBAT.path));
    annotated.wait_for_the_notes(WOMBAT.path);
    let notes = annotated.notes_for_an_agent();
    let told = annotated.compared().told_prepared();

    // Assert
    let seen = annotated.notes();
    assert!(has_run(&answer), "{answer:?}");
    assert_eq!(noted(&seen, "path").first(), Some(&json!(WOMBAT.old_path)), "a person is told the path: {seen}");
    assert_eq!((noted(&notes, "path")[0].clone(), noted(&notes, "isPathWithheld")[0].clone()), (Value::Null, json!(true)), "{notes}");
    for field in ["commit", "author", "email", "date", "message", "originalLine"] {
        assert_eq!(noted(&notes, field), noted(&seen, field), "{field}");
    }
    assert_eq!(naming(&told, "numbat"), Vec::<String>::new());
}

/// Covers GITLINK-045, MCPOPTIONS-054 and COMPARE-105: the path from before a move is also withheld when it lies in a folder of Rustide, and when a link leads
/// it outside, whether that was put in place before the tab was opened or after.
#[test]
fn answer_request_when_an_earlier_path_is_closed_in_another_way_should_withhold_it() {
    for (file, is_linked_first) in [(QUOKKA, None), (TAPIR, Some(true)), (TAPIR, Some(false))] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        let repository = &annotated.compared().repository;
        fs::rename(repository.path(file.path), repository.path(MOVED)).expect("the file can be moved");
        annotated.commit(false).expect("it can be committed");
        if is_linked_first == Some(true) {
            annotated.lead_outside("App/Lane").expect("the folder can be replaced");
        }
        annotated.annotate_as_an_agent(&annotated.versions.named(MOVED));
        annotated.wait_for_the_notes(MOVED);
        if is_linked_first == Some(false) {
            let read_before = annotated.notes_for_an_agent();
            assert_eq!(noted(&read_before, "path"), vec![json!(file.path); LINE_COUNT], "the path is open to the agent at first");
            annotated.lead_outside("App/Lane").expect("the folder can be replaced");
        }

        // Act
        let notes = annotated.notes_for_an_agent();

        // Assert
        let case = format!("{}, linked first: {is_linked_first:?}: {notes}", file.path);
        assert_eq!(noted(&annotated.notes(), "path"), vec![json!(file.path); LINE_COUNT], "a person is told the path: {case}");
        assert_eq!(noted(&notes, "path"), vec![Value::Null; LINE_COUNT], "{case}");
        assert_eq!(noted(&notes, "isPathWithheld"), vec![json!(true); LINE_COUNT], "{case}");
        assert_eq!(noted(&notes, "commit"), noted(&annotated.notes(), "commit"), "{case}");
    }
}

/// Covers GITLINK-045 and GITBASE-090: the path from before a move that is no valid text is withheld from an agent when it lies outside. A person reads it in
/// the quoted form.
#[test]
fn answer_request_when_a_closed_earlier_path_is_no_text_should_withhold_it() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
    let repository = &annotated.compared().repository;
    repository.add_to_index(&[("100644", 0, b"Side/kumquat\xE9.cs")]).expect("the index takes the name");
    annotated.commit(true).expect("it can be committed");
    // The file is not on the disk, so that this commit takes it away. It has the text that the fixture gives such files.
    repository.write(MOVED, "text\n").expect("the file can be written");
    annotated.commit(false).expect("it can be committed");

    // Act
    let answer = annotated.annotate_as_an_agent(&annotated.versions.named(MOVED));
    annotated.wait_for_the_notes(MOVED);
    let notes = annotated.notes_for_an_agent();
    let told = annotated.compared().told_prepared();

    // Assert
    assert!(has_run(&answer), "{answer:?}");
    assert_eq!(noted(&annotated.notes(), "path"), [json!(r#""Side/kumquat\351.cs""#)]);
    assert_eq!((noted(&notes, "path"), noted(&notes, "isPathWithheld")), (vec![Value::Null], vec![json!(true)]), "{notes}");
    assert_eq!(naming(&told, "kumquat"), Vec::<String>::new());
}

/// Covers GITLINK-045, GITBASE-085 and MCPOPTIONS-059: the agent whose connection was given the folder outside opens and reads the notes of a file there, and
/// the path there of moved lines. Another connection does not, and neither does the first one once it has ended.
#[test]
fn run_when_a_connection_was_given_a_folder_should_tell_the_notes_to_it_alone() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
    let [given, other] = [1, 2].map(AgentConnectionId::new);
    let folder = FolderPlace::new(annotated.compared().repository.path("Side")).follow();
    annotated.compared().shell().context.update(|app| {
        AgentFolders::give(app, given, vec![folder]);
        AgentFolders::give(app, other, Vec::new());
    });

    // Act
    let refused = annotated.annotate_as(other, OKAPI.path);
    let allowed = annotated.annotate_as(given, OKAPI.path);
    annotated.wait_for_the_notes(OKAPI.path);
    let of_the_file = [given, other].map(|connection| annotated.notes_for(connection));
    annotated.annotate_as(other, WOMBAT.path);
    annotated.wait_for_the_notes(WOMBAT.path);
    let of_moved_lines = [given, other].map(|connection| noted(&annotated.notes_for(connection), "path")[0].clone());
    annotated.compared().shell().context.update(|app| AgentConnections::end(app, given));
    let after_its_end = noted(&annotated.notes_for(given), "path")[0].clone();

    // Assert
    assert_eq!((refused, allowed), (CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() }, CommandOutcome::Completed));
    assert_eq!(of_the_file, [annotated_notes_of_okapi(&of_the_file[0]), withheld()]);
    assert_eq!(of_moved_lines, [json!(WOMBAT.old_path), Value::Null]);
    assert_eq!(after_its_end, Value::Null);
}

/// Returns `notes` when they name the path of [`OKAPI`] at each line, and null otherwise.
fn annotated_notes_of_okapi(notes: &Value) -> Value {
    if noted(notes, "path") == vec![json!(OKAPI.path); LINE_COUNT] { notes.clone() } else { Value::Null }
}

/// Covers GITLINK-041, GITLINK-045 and COMPARE-105: when a person asks for the notes of a closed file that has none, the message bar says why. To an agent it
/// does not name the file, in no state but the list of changed files.
#[test]
fn answer_request_when_a_closed_file_has_no_notes_should_not_name_it_in_a_message() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
    annotated.compared().repository.write("Side/Axolotl.cs", "new\n").expect("the file can be written");

    // Act
    let named = annotated.versions.named("Side/Axolotl.cs");
    annotated.compared().shell().run(ANNOTATE, &[("path", &named)]);
    annotated.compared().wait_until("the message bar says why", |waiting| message_in(&waiting.shell().state("git.repository")).is_some());

    // Assert
    let message = message_in(&annotated.compared().read_prepared("git.repository")).unwrap_or_default();
    assert_eq!(annotated.notes(), Value::Null);
    assert!(!message.to_lowercase().contains("axolotl"), "{message}");
    assert_eq!(naming(&annotated.compared().told_prepared(), "axolotl"), Vec::<String>::new());
}

/// Covers GITLINK-040, GITLINK-041, GITLINK-042 and GITLINK-045: whatever a commit says of its author and in its message, Git's telling is read to its end:
/// every line has its commit, and no name or message passes for a path, a person or a line of another commit. Agents and people read the same, but for the
/// place of the repository in the block with the caret, which is closed to the agent.
#[test]
fn answer_request_when_a_commit_has_a_hostile_author_should_still_tell_the_notes() {
    let long = "x".repeat(100_000);
    let long_author = format!("{long} <{long}@example.invalid> 1700000000 +0000");
    let ordinary = b"Lee Example <lee@example.invalid> 1700000000 +0000";
    let cases: [(&str, &[u8], &[u8]); 9] = [
        ("control characters", b"Ada \x1b[31m\x07Red\x08 <a\x1b@example.invalid> 1700000000 +0000", b"\x1b]0;title\x07 a \x00 change"),
        ("a carriage return", b"Ada\rauthor-mail Lee <a@example.invalid> 1700000000 +0000", b"a\rfilename Side/Numbat.cs"),
        ("turned letters", b"\xE2\x80\xAEadA\xE2\x81\xA6 <a@example.invalid> 1700000000 +0000", b"\xE2\x80\xAEegnahc a"),
        ("no valid text", b"Ad\xE1 \xFF <\xC3@example.invalid> 1700000000 +0000", b"\xFF\xFE\xED\xA0\x80"),
        ("a long name", long_author.as_bytes(), long.as_bytes()),
        ("a date far away", b"Ada <a@example.invalid> 99999999999999999999 +9999", b"a change"),
        ("no date", b"Ada <a@example.invalid>", b"a change"),
        ("a message like Git's words", ordinary, b"filename Side/Numbat.cs\nfilename Side/Numbat.cs\nboundary\n\tone"),
        ("an empty message", ordinary, b""),
    ];

    let mut wrong = Vec::new();
    for (case, author, message) in cases {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        annotated.compared().repository.write(HERON.path, "one heron\nchanged\nthree heron\n").expect("the file can be written");
        let commit = annotated.commit_in_the_name_of(author, message).expect("Git keeps the commit");

        // Act
        let answer = annotated.annotate_as_an_agent(&annotated.versions.named(HERON.path));
        annotated.wait_for_the_notes(HERON.path);
        let (notes, seen) = (annotated.notes_for_an_agent(), annotated.notes());
        let [by_a_person, read_by_an_agent] = annotated.caret_notes_at("2");

        // Assert
        let is_alike = without_the_caret_note(&notes) == without_the_caret_note(&seen) && read_by_an_agent == annotated.without_the_repository(&by_a_person);
        let commits = noted(&notes, "commit");
        let is_whole = notes["problem"].is_null()
            && noted(&notes, "path") == vec![json!(HERON.path); 3]
            && noted(&notes, "originalLine") == [json!(1), json!(2), json!(3)]
            && commits[1] == json!(commit)
            && commits[0] == commits[2]
            && commits[0] != commits[1];
        if !has_run(&answer) || !is_whole || !is_alike || !by_a_person.is_object() {
            let told = [notes, by_a_person, read_by_an_agent].map(|value| value.to_string().chars().take(900).collect::<String>());
            wrong.push(format!("{case}: {answer:?} {told:?}"));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}
