//! Integration tests for the question before a replacement is taken back, or made again, in files that were edited since (UNDOREDO-050 and UNDOREDO-053).
//!
//! The answers are found by what their buttons say, which the spec names, so the identifiers of the question and its answers are the implementer's.

use std::path::PathBuf;

use rustide_workspace::fixtures::SolutionOnDisk;

use crate::{
    find_shell::{FindShell, value_at},
    replace_shell::{AFTER, BEFORE, QUESTION, REDO, REDO_GLOBAL, REDO_STEPS, UNDO, UNDO_GLOBAL, UNDO_STEPS, has_run, on_disk, three_files},
};

/// The text of the document that was edited after the replacement.
const EDITED_SINCE: &str = "later one Sum here\n";

/// A replacement in two open documents and a closed file, after which the second document was edited. The first document is active.
struct EditedSince {
    /// The shell.
    shell: FindShell,
    /// The document that has no steps after the replacement.
    active: PathBuf,
    /// The document with a step after it.
    edited: PathBuf,
    /// The closed file.
    closed: PathBuf,
    /// The files on disk.
    _files: SolutionOnDisk,
}

impl EditedSince {
    /// Sets up the shell.
    ///
    /// # Errors
    ///
    /// Returns why that failed.
    fn new() -> Result<Self, String> {
        let (files, [active, edited, closed]) = three_files();
        let shell = FindShell::new(&files)?;
        shell.open(&active);
        shell.open(&edited);
        shell.replace("Total", "Sum", &[]);
        shell.type_at_start(&edited, "later ");
        shell.activate(&active);
        Ok(Self { shell, active, edited, closed, _files: files })
    }

    /// Returns the texts of the active document, the edited one and the closed file.
    fn texts(&self) -> [String; 3] {
        [&self.active, &self.edited, &self.closed].map(|path| self.shell.text_of(path))
    }
}

/// Covers UNDOREDO-050: the question names the action and lists the files with later changes and no others. Only plain Undo, which belongs to one document,
/// offers to take back the part of that one. Nothing changes before the answer.
#[test]
fn undo_when_a_file_was_edited_since_should_ask_before_it_changes_anything() {
    for (undo, answers) in [(UNDO, &["Undo in All Files", "Undo in This File Only", "Cancel"][..]), (UNDO_GLOBAL, &["Undo in All Files", "Cancel"])] {
        // Arrange
        let case = EditedSince::new().expect("the shell can be set up");

        // Act
        let outcome = case.shell.run(undo, &[]);

        // Assert
        let question = case.shell.state(QUESTION);
        let items = value_at(&question, "/items").as_array().cloned().unwrap_or_default();
        let words = format!("{} {}", question["title"], question["question"]);
        assert!(has_run(&outcome) && case.shell.is_asking(), "{undo}: {outcome:?}");
        assert!(words.contains("Replace 'Total' with 'Sum'"), "{undo}: {question}");
        assert_eq!(case.shell.answers(), answers, "{undo}");
        assert_eq!(items.len(), 1, "{undo}: {question}");
        assert!(items[0]["text"].as_str().is_some_and(|text| text.contains("Two.txt")), "{undo}: {question}");
        assert_eq!(case.texts(), [AFTER, EDITED_SINCE, AFTER], "{undo}");
    }
}

/// Covers UNDOREDO-050: Cancel changes nothing, and the same question can be asked again.
#[test]
fn undo_when_the_question_is_cancelled_should_change_nothing() {
    for undo in [UNDO, UNDO_GLOBAL] {
        // Arrange
        let case = EditedSince::new().expect("the shell can be set up");
        case.shell.run(undo, &[]);

        // Act
        case.shell.answer("Cancel");

        // Assert
        assert!(!case.shell.is_asking(), "{undo}");
        assert_eq!(case.texts(), [AFTER, EDITED_SINCE, AFTER], "{undo}");
        assert_eq!(case.shell.global_enabled(), (true, false), "{undo}");
        case.shell.run(undo, &[]);
        assert!(case.shell.is_asking(), "{undo}");
    }
}

/// Covers UNDOREDO-050: Undo in All Files takes back the action everywhere and the later steps with it. Nothing is lost: these can be made again, after the
/// action.
#[test]
fn undo_when_answered_with_all_files_should_take_back_the_later_steps_too_and_keep_them_for_redo() {
    for undo in [UNDO, UNDO_GLOBAL] {
        // Arrange
        let case = EditedSince::new().expect("the shell can be set up");
        case.shell.run(undo, &[]);

        // Act
        case.shell.answer("Undo in All Files");

        // Assert
        assert_eq!(case.texts(), [BEFORE; 3], "{undo}");
        assert_eq!(case.shell.global_enabled(), (false, true), "{undo}");
        assert_eq!(case.shell.steps(REDO_STEPS, &case.edited).len(), 2, "{undo}");
        case.shell.run(REDO, &[]);
        assert_eq!(case.texts(), [AFTER; 3], "{undo}: the first redo makes the action again everywhere");
        case.shell.run(REDO, &[]);
        assert_eq!(case.texts(), [AFTER, EDITED_SINCE, AFTER], "{undo}: the second one is the later step of that file");
    }
}

/// Covers UNDOREDO-050: Undo in This File Only leaves the other files alone. From then on the parts are ordinary steps of their files.
#[test]
fn undo_when_answered_with_this_file_should_leave_the_others_and_end_the_global_action() {
    // Arrange
    let case = EditedSince::new().expect("the shell can be set up");
    case.shell.run(UNDO, &[]);

    // Act
    case.shell.answer("Undo in This File Only");

    // Assert
    assert_eq!(case.texts(), [BEFORE, EDITED_SINCE, AFTER]);
    assert_eq!(case.shell.global_enabled(), (false, false));
    assert_eq!(case.shell.steps(UNDO_STEPS, &case.edited).len(), 2);
    case.shell.run(UNDO, &[]);
    case.shell.run(UNDO, &[]);
    assert!(!case.shell.is_asking());
    assert_eq!(case.texts(), [BEFORE, BEFORE, AFTER], "two steps of that file, and nothing else");
}

/// Covers UNDOREDO-046 and UNDOREDO-050: the document that was edited since has its later step on top, so plain Undo there takes back that one first and asks
/// nothing, and then the whole action.
#[test]
fn undo_when_the_later_step_is_in_the_active_document_should_take_it_back_first() {
    // Arrange
    let case = EditedSince::new().expect("the shell can be set up");
    case.shell.activate(&case.edited);

    // Act
    case.shell.run(UNDO, &[]);
    let after_one = (case.texts(), case.shell.is_asking());
    case.shell.run(UNDO, &[]);

    // Assert
    assert_eq!(after_one, ([AFTER; 3].map(str::to_owned), false));
    assert_eq!((case.texts(), case.shell.is_asking()), ([BEFORE; 3].map(str::to_owned), false));
}

/// Covers UNDOREDO-050: what the question said is looked at again when the answer comes. Text that was typed while it was open is never lost without a word.
#[test]
fn undo_when_a_file_is_edited_while_the_question_is_open_should_not_lose_the_edit_unseen() {
    // Arrange
    let case = EditedSince::new().expect("the shell can be set up");
    case.shell.run(UNDO_GLOBAL, &[]);
    case.shell.type_at_start(&case.active, "unseen ");

    // Act
    case.shell.answer("Undo in All Files");

    // Assert
    assert_eq!(case.texts(), [format!("unseen {AFTER}"), EDITED_SINCE.to_owned(), AFTER.to_owned()]);
}

/// Covers UNDOREDO-050: Redo asks in the same way when the action is not the next step to make again in every file.
#[test]
fn redo_when_the_action_is_not_the_next_step_everywhere_should_ask() {
    for (redo, answers) in [(REDO, &["Redo in All Files", "Redo in This File Only", "Cancel"][..]), (REDO_GLOBAL, &["Redo in All Files", "Cancel"])] {
        // Arrange
        let (files, [active, undone_further, closed]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&active);
        shell.open(&undone_further);
        shell.type_at_start(&undone_further, "earlier ");
        shell.replace("Total", "Sum", &[]);
        shell.run(UNDO_GLOBAL, &[]);
        shell.activate(&undone_further);
        shell.run(UNDO, &[]);
        shell.activate(&active);
        let texts = || [shell.text_of(&active), shell.text_of(&undone_further), on_disk(&closed)];
        let before = texts();

        // Act
        shell.run(redo, &[]);

        // Assert
        assert_eq!(before, [BEFORE; 3], "{redo}");
        assert!(shell.is_asking(), "{redo}");
        assert_eq!((shell.answers(), texts()), (answers.iter().copied().map(str::to_owned).collect(), before), "{redo}");
        shell.answer("Redo in All Files");
        assert_eq!(texts(), [AFTER.to_owned(), format!("earlier {AFTER}"), AFTER.to_owned()], "{redo}");
    }
}

/// Covers UNDOREDO-053: choosing several steps asks once, before anything changes, and Cancel leaves everything as it was.
#[test]
fn undo_steps_when_another_file_was_edited_since_should_ask_once_before_anything_changes() {
    for (answer, expected) in
        [("Cancel", [format!("last {AFTER}"), EDITED_SINCE.to_owned(), AFTER.to_owned()]), ("Undo in All Files", [BEFORE; 3].map(str::to_owned))]
    {
        // Arrange
        let case = EditedSince::new().expect("the shell can be set up");
        case.shell.type_at_start(&case.active, "last ");

        // Act
        case.shell.run("edit.undo-steps", &[("count", "2")]);
        let while_asking = (case.shell.is_asking(), case.texts());
        case.shell.answer(answer);

        // Assert
        assert_eq!(while_asking, (true, [format!("last {AFTER}"), EDITED_SINCE.to_owned(), AFTER.to_owned()]), "{answer}");
        assert_eq!((case.shell.is_asking(), case.texts()), (false, expected), "{answer}");
    }
}
