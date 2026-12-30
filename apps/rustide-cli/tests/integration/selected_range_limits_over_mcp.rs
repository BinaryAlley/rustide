//! Tests that no text is lost when an agent stages or reverts the selected lines through MCP, against a real workbench and the installed Git
//! (specs/git/connections-to-other-features.md: GITLINK-046; specs/editor/comparison.md: COMPARE-086; specs/git/shared-behavior.md: GITBASE-050): with unsaved
//! text, with a text or an index that changes meanwhile, and with line endings and encodings that Git converts.

use std::{fs, io};

use gpui::App;
use serde_json::json;

use crate::editor_menu_limits_over_mcp::{COMMITTED, CURRENT, FILE, LineSession, REVERT, STAGE, run};

/// How a file is written on the disk and kept by Git.
struct Form {
    /// What is special about it.
    case: &'static str,
    /// The text of `.gitattributes`.
    attributes: Option<&'static str>,
    /// Returns the bytes on the disk of a text whose lines end in a line feed.
    on_disk: fn(&str) -> Vec<u8>,
    /// Returns the bytes that Git keeps of it.
    in_git: fn(&str) -> Vec<u8>,
}

/// Returns `text` as it is.
fn plain(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// Returns `text` with a carriage return before each line feed.
fn with_carriage_returns(text: &str) -> Vec<u8> {
    text.replace('\n', "\r\n").into_bytes()
}

/// Returns `text` with a byte order mark.
fn with_mark(text: &str) -> Vec<u8> {
    format!("\u{feff}{text}").into_bytes()
}

/// Returns `text` in UTF-16, little endian, with a byte order mark.
fn in_utf16(text: &str) -> Vec<u8> {
    format!("\u{feff}{text}").encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// Returns `text` without the line feed at its end.
fn without_last_line_end(text: &str) -> Vec<u8> {
    text.trim_end_matches('\n').as_bytes().to_vec()
}

/// The forms of the file in these tests.
const FORMS: [Form; 5] = [
    Form { case: "CRLF that Git converts", attributes: Some("*.cs text eol=crlf\n"), on_disk: with_carriage_returns, in_git: plain },
    Form { case: "CRLF that Git keeps", attributes: Some("*.cs -text\n"), on_disk: with_carriage_returns, in_git: with_carriage_returns },
    Form { case: "UTF-16 that Git converts", attributes: Some("*.cs text working-tree-encoding=UTF-16 eol=lf\n"), on_disk: in_utf16, in_git: plain },
    Form { case: "a byte order mark", attributes: None, on_disk: with_mark, in_git: with_mark },
    Form { case: "no line end at the end", attributes: None, on_disk: without_last_line_end, in_git: without_last_line_end },
];

impl Form {
    /// Opens the file, which was committed with [`COMMITTED`] and has [`CURRENT`] now, in this form.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn open(&self) -> Result<LineSession, String> {
        LineSession::with_file(self.attributes, &(self.on_disk)(COMMITTED), &(self.on_disk)(CURRENT))
    }
}

/// Returns the bytes of the file on the disk.
fn on_disk(session: &LineSession) -> Vec<u8> {
    fs::read(session.repository.path(FILE)).unwrap_or_default()
}

/// Puts `text` into the index as the file, as another program does, under the name that Git gives it.
///
/// # Errors
///
/// Returns why the index could not be changed.
fn put_into_index(session: &LineSession, text: &str) -> io::Result<()> {
    let name = session.name_of(text.as_bytes());
    session.repository.git(["update-index", "--cacheinfo", &format!("100644,{name},{FILE}")]).map(drop)
}

/// Types at the start of the document, as a person does.
fn type_at_the_start(app: &mut App) {
    run("editor.set-selection", &[("anchor", "0")], app);
    run("editor.insert-text", &[("text", "typed ")], app);
}

/// Types at the start of line 2, without saving, and lets the agent stage that line, so that it is asked about the unsaved text. Returns the name of what
/// was staged before, and the number of the question.
fn ask_about_unsaved_text(session: &LineSession) -> (String, String) {
    session.go_to("2");
    session.person_runs("editor.insert-text", &[("text", "typed ")]);
    let staged = session.staged();
    let answer = session.agent_runs(STAGE);
    session.wait_until("it asks about the unsaved text", |waiting| waiting.question_number().is_some());
    let question = session.question_number().unwrap_or_default();
    assert_eq!(session.staged(), staged, "nothing is staged before the answer: {answer:?}");
    (staged, question)
}

/// Covers GITLINK-046, GITBASE-050 and GITBASE-084: the agent lets the unsaved text be saved. The whole document is then on the disk, and only the line is
/// staged.
#[test]
fn stage_selected_range_when_unsaved_text_is_saved_first_should_stage_the_line_and_keep_the_text() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    let (_, question) = ask_about_unsaved_text(&session);
    let text = session.text();
    let count = session.git_operations().len();

    // Act
    let answered = session.agent_calls("command_window_answer-question", &json!({ "question": question, "answer": "save" }));
    let ending = session.end_of(&answered);
    session.wait_until("the line is staged", |waiting| waiting.git_operations().last().is_some_and(|last| last["result"] == json!("succeeded")));

    // Assert
    let line = text.lines().nth(1).unwrap_or_default();
    assert!(line.contains("typed "), "{text}");
    assert_eq!(session.staged(), session.name_of(COMMITTED.replace("two", line).as_bytes()), "{:?}", session.end_of_staging(count, ending));
    assert_eq!((session.text(), String::from_utf8_lossy(&on_disk(&session)).into_owned()), (text.clone(), text));
}

/// Covers GITLINK-046 and GITBASE-050: the agent answers Cancel. Nothing is staged or written, and the unsaved text stays.
#[test]
fn stage_selected_range_when_the_question_about_unsaved_text_is_canceled_should_change_nothing() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    let (staged, question) = ask_about_unsaved_text(&session);
    let text = session.text();

    // Act
    let answered = session.agent_calls("command_window_answer-question", &json!({ "question": question, "answer": "cancel" }));
    session.wait_idle();

    // Assert
    assert!(!answered.1, "{answered:?}");
    assert_eq!((session.staged(), session.text(), on_disk(&session)), (staged, text, plain(CURRENT)));
}

/// Covers GITLINK-046: unsaved text in other lines survives a revert, which is one step that can be undone and writes nothing.
#[test]
fn revert_selected_range_when_other_lines_are_unsaved_should_keep_them_and_be_one_step() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    session.allow_discarding();
    session.context.update(type_at_the_start);
    session.settle();
    let typed = session.text();
    session.go_to("2");

    // Act
    let ending = session.revert();
    let reverted = session.text();
    session.person_runs("edit.undo", &[]);

    // Assert
    assert_eq!(typed, format!("typed {CURRENT}"));
    assert_eq!(reverted, typed.replace("2\n", "two\n"), "{ending:?}");
    assert_eq!(session.text(), typed, "one Undo brings the lines back");
    assert_eq!(on_disk(&session), plain(CURRENT), "nothing is written");
}

/// Covers GITLINK-046, COMPARE-086 and AGENTS.md rule 25: a person types while the version of the commit is read. Neither command does anything with any of the
/// selected differences, it is said, and what was typed stays.
#[test]
fn range_commands_when_the_text_changes_meanwhile_should_do_nothing_and_say_it() {
    for command in [STAGE, REVERT] {
        // Arrange
        let session = LineSession::new().expect("the file opens");
        session.allow_discarding();
        session.person_runs("edit.select-all", &[]);
        let staged = session.staged();
        let count = session.git_operations().len();

        // Act
        let ending = if command == REVERT {
            session.revert_while(type_at_the_start)
        } else {
            let of_command = session.agent_runs_while(command, type_at_the_start);
            session.end_of_staging(count, of_command)
        };

        // Assert
        assert_eq!(session.text(), format!("typed {CURRENT}"), "{command}: {ending:?}");
        assert_eq!((session.staged(), on_disk(&session)), (staged, plain(CURRENT)), "{command}: {ending:?}");
        assert!(!ending.is_success() && !ending.message.is_empty(), "{command}: {ending:?}");
    }
}

/// Covers GITLINK-046 and COMPARE-086: another program has staged another text for one of two selected differences, before the command or while it reads. The
/// other difference would still fit, but it is all or nothing.
#[test]
fn stage_selected_range_when_one_of_several_differences_no_longer_fits_should_stage_none() {
    let other = COMMITTED.replace("two", "II");
    for is_meanwhile in [false, true] {
        // Arrange
        let session = LineSession::new().expect("the file opens");
        session.person_runs("edit.select-all", &[]);
        let count = session.git_operations().len();
        if !is_meanwhile {
            put_into_index(&session, &other).expect("the index can be changed");
        }

        // Act
        let of_command = session.agent_runs_while(STAGE, |_| {
            if is_meanwhile {
                put_into_index(&session, &other).expect("the index can be changed");
            }
        });
        let ending = session.end_of_staging(count, of_command);

        // Assert
        assert_eq!(session.staged(), session.name_of(other.as_bytes()), "meanwhile: {is_meanwhile}, {ending:?}");
        assert!(!ending.is_success() && !ending.message.is_empty(), "meanwhile: {is_meanwhile}, {ending:?}");
        assert_eq!((session.text().as_str(), on_disk(&session)), (CURRENT, plain(CURRENT)), "meanwhile: {is_meanwhile}");
    }
}

/// Covers GITLINK-046 and COMPARE-086: another program stages other lines while the command reads. They stay staged beside the line that the agent stages.
#[test]
fn stage_selected_range_when_other_lines_are_staged_meanwhile_should_keep_them() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    session.go_to("2");
    let count = session.git_operations().len();
    let with_other_line = COMMITTED.replace("seven", "VII");

    // Act
    let of_command = session.agent_runs_while(STAGE, |_| {
        put_into_index(&session, &with_other_line).expect("the index can be changed");
    });
    let ending = session.end_of_staging(count, of_command);

    // Assert
    assert!(ending.is_success(), "{ending:?}");
    assert_eq!(session.staged(), session.name_of(with_other_line.replace("two", "2").as_bytes()));
}

/// Covers GITLINK-046 and COMPARE-086: of a file in any form only the line of the caret is staged, in the form that Git keeps, and no other byte changes.
#[test]
fn stage_selected_range_when_git_converts_the_file_should_change_only_the_line() {
    for form in FORMS {
        // Arrange
        let session = form.open().expect("the file opens");
        session.go_to("2");

        // Act
        let ending = session.stage();

        // Assert
        let expected = (form.in_git)(&COMMITTED.replace("two", "2"));
        assert!(ending.is_success(), "case: {}, {ending:?}", form.case);
        assert_eq!(session.staged(), session.name_of(&expected), "case: {}", form.case);
        assert_eq!(on_disk(&session), (form.on_disk)(CURRENT), "case: {}: the file stays", form.case);
    }
}

/// Covers GITLINK-046 and COMPARE-086: when every difference is staged together, Git has the bytes that `git add` gives, also when the last line gets or loses
/// its end, or every line ends otherwise than before.
#[test]
fn stage_selected_range_when_everything_is_selected_should_give_the_bytes_of_git_add() {
    let texts = |form: &Form| (form.case, form.attributes, (form.on_disk)(COMMITTED), (form.on_disk)(CURRENT));
    let others = [
        ("a line end at the end is added", None, without_last_line_end(COMMITTED), plain(CURRENT)),
        ("the line end at the end is removed", None, plain(COMMITTED), without_last_line_end(CURRENT)),
        ("every line ends otherwise", Some("*.cs -text\n"), with_carriage_returns(COMMITTED), plain(CURRENT)),
    ];
    for (case, attributes, committed, current) in FORMS.iter().map(texts).chain(others) {
        // Arrange
        let session = LineSession::with_file(attributes, &committed, &current).expect("the file opens");
        session.person_runs("edit.select-all", &[]);

        // Act
        let ending = session.stage();

        // Assert
        let added = session.repository.git(["hash-object", FILE]).expect("git works");
        assert!(ending.is_success(), "case: {case}, {ending:?}");
        assert_eq!(session.staged(), added, "case: {case}");
        assert_eq!(on_disk(&session), current, "case: {case}: the file stays");
    }
}

/// Covers GITLINK-046: of a file in any form only the line of the caret is reverted. Once a person has saved it, no other byte of the file is another one.
#[test]
fn revert_selected_range_when_git_converts_the_file_should_change_only_the_line() {
    for form in FORMS {
        // Arrange
        let session = form.open().expect("the file opens");
        session.allow_discarding();
        session.go_to("2");

        // Act
        let ending = session.revert();
        session.person_runs("file.save", &[]);
        session.wait_until("the file is saved", |waiting| on_disk(waiting) != (form.on_disk)(CURRENT));

        // Assert
        let written = on_disk(&session);
        assert_eq!(written, (form.on_disk)(&CURRENT.replace("2\n", "two\n")), "case: {}, {ending:?}", form.case);
    }
}
