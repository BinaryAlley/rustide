//! Behavior tests for the unsaved text of a document that only comparisons show: it has no tab of its own, and none of it gets lost
//! (specs/editor/comparison.md, COMPARE-049 and COMPARE-109).

use std::{
    fs,
    path::{Path, PathBuf},
    slice,
};

use gpui::Entity;
use rustide_commands::CommandOutcome;
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{FileRename, GlobalActions, SavePurpose, SolutionService, StateRegistry, follow_changed_files, save_changed_documents};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::{
    comparison_document::{compare, side},
    editor_fixture::EditorFixture,
};

/// The text of the file on the disk.
pub(crate) const NOW: &str = "one\ntwo new\n";

/// The text of the document once [`Changed::new`] has typed in the comparison.
pub(crate) const TYPED: &str = "one\nabtwo new\n";

/// The question before unsaved text would be lost by closing.
const SAVE_CHANGES: &str = "documents.save-changes";

/// A file that is only compared and has unsaved text.
pub(crate) struct Changed {
    /// The shell.
    pub(crate) fixture: EditorFixture,
    /// The file.
    pub(crate) file: PathBuf,
    /// The comparison that shows it.
    pub(crate) comparison: Entity<ComparisonDocument>,
}

impl Changed {
    /// Compares a file and types in the text at the right.
    ///
    /// # Errors
    ///
    /// Returns why the comparison did not open.
    pub(crate) fn new() -> Result<Self, String> {
        let fixture = EditorFixture::new()?;
        let (file, comparison) = compare(&fixture, "one\ntwo old\n", NOW)?;
        fixture.type_text("ab");
        fixture.wait_for_structure();
        Ok(Self { fixture, file, comparison })
    }

    /// Opens a second comparison of the file, with another version of it.
    ///
    /// # Errors
    ///
    /// Returns why it did not open.
    pub(crate) fn compare_again(&self) -> Result<(), String> {
        let again = ComparisonWithFile {
            earlier_path: self.file.clone(),
            file: self.file.clone(),
            earlier_version: "b2c3d4e5".into(),
            earlier_text: TextFile { text: "older\n".to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
            version: "Working tree".into(),
        };
        self.fixture.context.update(|app| again.open(app))?;
        self.fixture.wait_for_structure();
        Ok(())
    }

    /// Returns the state of the documents.
    pub(crate) fn state(&self) -> Value {
        self.fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default()
    }

    /// Returns the open question.
    pub(crate) fn question(&self) -> Value {
        self.fixture.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
    }

    /// Returns the titles of the tabs, in their order.
    pub(crate) fn tabs(&self) -> Vec<String> {
        titles(&self.state().get("documents").cloned().unwrap_or_default())
    }

    /// Returns the titles of the documents without a tab.
    pub(crate) fn without_tab(&self) -> Vec<String> {
        titles(&self.state().get("withoutTab").cloned().unwrap_or_default())
    }

    /// Returns the text of the open document and whether it is unsaved, or `None` when it is not open.
    pub(crate) fn document(&self) -> Option<(String, bool)> {
        self.fixture.context.read(|app| {
            let entry = self.fixture.documents.read(app).find(&self.file)?;
            Some((entry.text_snapshot(app)?.to_text(), entry.is_dirty(app)))
        })
    }

    /// Returns the text at the right of the comparison.
    pub(crate) fn compared_text(&self) -> String {
        side(&self.fixture, &self.comparison, ComparedSide::Right).map_or_default(|(text, ..)| text)
    }

    /// Returns the text of the file on the disk.
    pub(crate) fn on_disk(&self) -> String {
        fs::read_to_string(&self.file).unwrap_or_default()
    }

    /// Runs the command `id` for the document at `path`.
    pub(crate) fn run_on(&self, id: &'static str, path: &Path) -> CommandOutcome {
        let outcome = self.fixture.run(id, &[("path", &path.to_string_lossy())]);
        self.fixture.wait_for_structure();
        outcome
    }

    /// Runs the command `id` for the active document.
    pub(crate) fn run(&self, id: &'static str) -> CommandOutcome {
        let outcome = self.fixture.run(id, &[]);
        self.fixture.wait_for_structure();
        outcome
    }

    /// Gives `answer` to the question that `asked` opened, and returns whether there was one.
    pub(crate) fn answer(&self, asked: &CommandOutcome, answer: &str) -> bool {
        let has_answered = self.fixture.answer_question(asked, answer).is_some();
        self.fixture.wait_for_structure();
        has_answered
    }
}

/// Returns the titles of `documents` as the state lists them.
fn titles(documents: &Value) -> Vec<String> {
    let listed = documents.as_array().into_iter().flatten();
    listed.filter_map(|document| document.get("title")?.as_str().map(str::to_owned)).collect()
}

/// Returns what [`Changed::document`] returns while nothing of the typed text is lost.
#[expect(clippy::unnecessary_wraps, reason = "it is compared with what the method returns")]
pub(crate) fn typed() -> Option<(String, bool)> {
    Some((TYPED.to_owned(), true))
}

/// Covers COMPARE-049 and COMPARE-109: only the comparison has a tab, which is ordinary and shows the change, and the state names the document to save.
#[test]
fn type_when_only_a_comparison_shows_the_document_should_give_it_no_tab() {
    // Arrange, Act
    let shell = Changed::new().expect("the comparison opens");

    // Assert
    let state = shell.state();
    let tab = &state["documents"][0];
    assert_eq!((shell.tabs().len(), shell.without_tab().len()), (1, 1), "{state}");
    assert_eq!((&tab["isDirty"], &tab["isPreview"], &tab["unsavedDocument"]), (&json!(true), &json!(false), &json!(shell.file.to_string_lossy())), "{state}");
    assert_eq!((&state["withoutTab"][0]["path"], &state["withoutTab"][0]["isDirty"]), (&json!(shell.file.to_string_lossy()), &json!(true)), "{state}");
    assert_eq!(shell.document(), typed());
}

/// Covers COMPARE-049: a document that had a tab before keeps it, and both tabs show the change.
#[test]
fn type_when_the_document_has_a_tab_should_show_the_change_in_both() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Sample.cs", NOW).expect("the file opens");
    let (file, comparison) = compare(&fixture, "one\ntwo old\n", NOW).expect("the comparison opens");
    let shell = Changed { fixture, file, comparison };

    // Act
    shell.fixture.type_text("ab");
    shell.fixture.wait_for_structure();

    // Assert
    let state = shell.state();
    let are_dirty: Vec<&Value> = state["documents"].as_array().into_iter().flatten().map(|document| &document["isDirty"]).collect();
    assert_eq!(are_dirty, [&json!(true), &json!(true)], "{state}");
    assert_eq!(shell.without_tab(), Vec::<String>::new());
}

/// Covers COMPARE-109: Save, Save All and saving before other work, such as a build, write the document.
#[test]
fn save_when_the_document_has_no_tab_should_write_it() {
    for way in ["file.save", "file.save-all", "before other work", "by its path"] {
        // Arrange
        let shell = Changed::new().expect("the comparison opens");

        // Act
        match way {
            "before other work" => {
                let saving = shell.fixture.context.update(|app| save_changed_documents(&shell.fixture.documents, SavePurpose::SAVING, app));
                assert_eq!(shell.fixture.context.foreground_executor().block_test(saving), Ok(()));
            }
            "by its path" => drop(shell.run_on("file.save", &shell.file)),
            "file.save" => drop(shell.run("file.save")),
            _ => drop(shell.run("file.save-all")),
        }

        // Assert
        assert_eq!(shell.on_disk(), TYPED, "{way}");
        assert_eq!(shell.document(), Some((TYPED.to_owned(), false)), "{way}");
        assert_eq!((shell.tabs().len(), &shell.state()["documents"][0]["isDirty"]), (1, &json!(false)), "{way}");
    }
}

/// Covers COMPARE-109: Save As in the comparison writes the unsaved text to the new file and leaves the old one.
#[test]
fn save_as_when_the_document_has_no_tab_should_write_its_text_to_the_new_file() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");
    let new = shell.file.with_file_name("Other.cs");

    // Act
    shell.run_on("file.save-as", &new);

    // Assert
    assert_eq!(fs::read_to_string(&new).ok().as_deref(), Some(TYPED), "{}", shell.fixture.status());
    assert_eq!(shell.on_disk(), NOW);
}

/// Covers COMPARE-109: closing the only comparison asks about the document, whichever command closes it, also while it floats. Cancel keeps everything, Save
/// writes the text, and Don't Save gives it up.
#[test]
fn close_when_the_last_tab_that_shows_the_document_goes_should_ask() {
    for command in ["window.close-document", "window.close-all-tabs"] {
        for is_floating in [false, true] {
            for (answer, on_disk, stays) in [("cancel", NOW, true), ("save", TYPED, false), ("dont-save", NOW, false)] {
                // Arrange
                let shell = Changed::new().expect("the comparison opens");
                if is_floating {
                    shell.run("window.float-document");
                }

                // Act
                let asked = shell.run(command);
                let question = shell.question();
                let was_kept = shell.document();
                let has_answered = shell.answer(&asked, answer);

                // Assert
                let case = format!("{command}, floating: {is_floating}, {answer}");
                assert!(has_answered, "{case}: {asked:?}");
                assert_eq!(question["kind"], json!(SAVE_CHANGES), "{case}");
                assert!(question["items"].to_string().contains("Sample.cs"), "{case}: {question}");
                assert_eq!(was_kept, typed(), "{case}");
                assert_eq!(shell.on_disk(), on_disk, "{case}");
                assert_eq!((shell.document().is_some(), shell.tabs().len()), (stays, usize::from(stays)), "{case}");
                assert_eq!(shell.document(), if stays { typed() } else { None }, "{case}");
            }
        }
    }
}

/// Covers COMPARE-109: with two comparisons of the file closing one asks nothing and loses nothing, and closing the other one asks.
#[test]
fn close_when_another_comparison_shows_the_document_should_ask_only_at_the_last_one() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");
    shell.compare_again().expect("the second comparison opens");
    let count = shell.tabs().len();

    // Act
    let first = shell.run("window.close-document");
    let between = (shell.tabs().len(), shell.document());
    let last = shell.run("window.close-document");

    // Assert
    assert_eq!((count, first), (2, CommandOutcome::Completed));
    assert_eq!(between, (1, typed()));
    assert!(matches!(last, CommandOutcome::Asked { .. }), "{last:?}");
    assert_eq!(shell.document(), typed());
}

/// Covers COMPARE-109: closing both comparisons at once asks once, and closing the others keeps the text while one stays.
#[test]
fn close_tabs_when_two_comparisons_show_the_document_should_ask_only_when_both_go() {
    for (command, is_asked) in [("window.close-all-tabs", true), ("window.close-other-tabs", false)] {
        // Arrange
        let shell = Changed::new().expect("the comparison opens");
        shell.compare_again().expect("the second comparison opens");

        // Act
        let outcome = shell.run(command);

        // Assert
        let question = shell.question();
        assert_eq!(matches!(outcome, CommandOutcome::Asked { .. }), is_asked, "{command}: {outcome:?}");
        assert_eq!(question["items"].as_array().map(Vec::len), Some(usize::from(is_asked)), "{command}: {question}");
        assert_eq!(shell.document(), typed(), "{command}");
    }
}

/// Covers RECENTSLN-008 and DOCWELL-059: Close Document Tabs closes comparisons of files too. It asks once about the unsaved text that only they show, and not
/// when nothing is unsaved.
#[test]
fn close_document_tabs_when_files_are_compared_should_close_the_comparisons_after_one_question() {
    for (answer, is_open, saved) in [("cancel", true, NOW), ("dont-save", false, NOW), ("save", false, TYPED)] {
        // Arrange
        let shell = Changed::new().expect("the comparison opens");
        shell.compare_again().expect("the second comparison opens");

        // Act
        let outcome = shell.run("window.close-document-tabs");
        let question = shell.question();
        let is_answered = shell.answer(&outcome, answer);

        // Assert
        assert!(is_answered, "{answer}: {outcome:?}");
        assert_eq!((&question["kind"], question["items"].as_array().map(Vec::len)), (&json!(SAVE_CHANGES), Some(1)), "{answer}: {question}");
        assert_eq!((shell.tabs().len(), shell.document().is_some()), (if is_open { 2 } else { 0 }, is_open), "{answer}: {}", shell.state());
        assert_eq!(shell.on_disk(), saved, "{answer}");
    }

    let unchanged = EditorFixture::new().expect("the shell can be set up");
    compare(&unchanged, "one\ntwo old\n", NOW).expect("the comparison opens");
    let outcome = unchanged.run("window.close-document-tabs", &[]);
    let left = unchanged.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    assert_eq!((outcome, titles(&left["documents"])), (CommandOutcome::Completed, Vec::new()));
}

/// Covers COMPARE-109 with FILECMD-035: the solution closes and "Save" is chosen, but the file cannot be written. The solution, the comparison and the unsaved
/// text stay, and once nothing is in the way any more the same answer writes the text and closes the solution.
#[test]
fn close_solution_when_saving_the_document_fails_should_keep_the_text_and_the_solution() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");
    shell.fixture.open_solution("<Solution />", []).expect("the solution opens");
    let protect = |is_protected: bool| {
        let mut permissions = fs::metadata(&shell.file).expect("the file is there").permissions();
        permissions.set_readonly(is_protected);
        fs::set_permissions(&shell.file, permissions).expect("the protection can be changed");
    };
    let is_open = || shell.fixture.context.read(|app| SolutionService::main(app).is_some_and(|solution| solution.read(app).tree().is_some()));
    protect(true);

    // Act
    let asked = shell.run("file.close-solution");
    let question = shell.question();
    let is_answered = shell.answer(&asked, "save");

    // Assert
    assert!(is_answered, "{asked:?}");
    assert_eq!(question["kind"], json!("documents.save-changes-before-closing-solution"));
    assert_eq!((shell.document(), shell.tabs().len(), shell.on_disk().as_str(), is_open()), (typed(), 1, NOW, true), "{}", shell.state());
    protect(false);
    let asked_again = shell.run("file.close-solution");
    assert!(shell.answer(&asked_again, "save"), "{asked_again:?}");
    assert_eq!((shell.document(), shell.tabs().len(), shell.on_disk().as_str(), is_open()), (None, 0, TYPED, false), "{}", shell.state());
}

/// Covers COMPARE-109: what opens the file gives it a tab with the same unsaved text and history. Closing that tab again asks nothing while the comparison is
/// open, and then the document has none again.
#[test]
fn open_file_when_the_document_has_no_tab_should_give_it_one_until_that_closes() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");

    // Act
    shell.run_on("file.open-file", &shell.file);
    let opened = (shell.tabs().len(), shell.without_tab().len(), shell.fixture.text());
    let closed = shell.run_on("window.close-document", &shell.file);
    let after = (shell.tabs().len(), shell.without_tab().len(), shell.document());
    shell.run("edit.undo");

    // Assert
    assert_eq!(opened, (2, 0, TYPED.to_owned()));
    assert_eq!((closed, after), (CommandOutcome::Completed, (1, 1, typed())));
    assert_eq!((shell.compared_text().as_str(), shell.document()), (NOW, Some((NOW.to_owned(), false))));
}

/// Covers COMPARE-109: a comparison that a feature closes without a question leaves the unsaved text in a tab.
#[test]
fn close_when_nobody_is_asked_should_give_the_document_a_tab() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");
    let tab = shell.fixture.active_path().or_else(|| shell.state()["active"].as_str().map(str::to_owned)).expect("the comparison is active");

    // Act
    let closed = shell.fixture.context.update(|app| shell.fixture.documents.update(app, |well, context| well.close(Path::new(&tab), context)));
    shell.fixture.wait_for_structure();

    // Assert
    assert_eq!(closed, Ok(()));
    assert_eq!((shell.document(), shell.tabs().len(), shell.without_tab().len()), (typed(), 1, 0), "{}", shell.state());
}

/// Covers COMPARE-109: a command for tabs says that the document has none, and changes nothing.
#[test]
fn close_document_when_its_path_has_no_tab_should_refuse() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");

    // Act
    let outcome = shell.run_on("window.close-document", &shell.file);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("no tab")), "{outcome:?}");
    assert_eq!((shell.document(), shell.tabs().len()), (typed(), 1));
}

/// Covers COMPARE-109: text that is typed after the changes were given up is kept as the first was.
#[test]
fn type_when_the_changes_were_given_up_before_should_keep_the_new_ones() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");
    let closed = shell.fixture.context.update(|app| shell.fixture.documents.update(app, |well, context| well.close(&shell.file, context)));
    shell.fixture.wait_for_structure();
    let given_up = (shell.compared_text(), shell.document());

    // Act
    shell.fixture.type_text("cd");
    shell.fixture.wait_for_structure();

    // Assert
    assert_eq!((closed, given_up), (Ok(()), (NOW.to_owned(), None)));
    assert_ne!(shell.compared_text(), NOW);
    assert_eq!(shell.document(), Some((shell.compared_text(), true)));
}

/// Covers COMPARE-109: exiting asks about the document, and Cancel keeps it.
#[test]
fn exit_when_the_document_has_no_tab_should_ask() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");

    // Act
    let asked = shell.run("file.exit");
    let question = shell.question();
    let has_answered = shell.answer(&asked, "cancel");

    // Assert
    assert!(has_answered, "{asked:?}");
    assert_eq!(question["kind"], json!("documents.save-changes-before-exit"));
    assert!(question["items"].to_string().contains("Sample.cs"), "{question}");
    assert_eq!(shell.document(), typed());
}

/// Covers COMPARE-109: a file that another program changes or deletes leaves the unsaved text, and it is said how the file stands to it.
#[test]
fn follow_changed_files_when_the_document_has_no_tab_should_keep_its_text() {
    for (content, expected) in [(Some("other\n"), "differs"), (None, "missing")] {
        // Arrange
        let shell = Changed::new().expect("the comparison opens");
        match content {
            Some(text) => fs::write(&shell.file, text),
            None => fs::remove_file(&shell.file),
        }
        .expect("the file can be changed");

        // Act
        shell.fixture.context.update(|app| follow_changed_files(&shell.fixture.documents, slice::from_ref(&shell.file), app));
        shell.fixture.wait_for_structure();

        // Assert
        let state = shell.state();
        assert_eq!(state["withoutTab"][0]["diskState"], json!(expected), "{state}");
        assert_eq!((shell.document(), shell.compared_text().as_str(), shell.tabs().len()), (typed(), TYPED, 1), "{expected}");
    }
}

/// Covers COMPARE-109: when the file gets another name in Rustide, the unsaved text goes with it, still without a tab, and is saved to the new file.
#[test]
fn change_files_and_rename_when_the_document_has_no_tab_should_keep_its_text() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");
    let new = shell.file.with_file_name("Other.cs");
    let rename = FileRename::new(shell.file.clone(), new.clone());

    // Act
    let renaming = shell.fixture.context.update(|app| GlobalActions::change_files_and_rename(app, "Rename".into(), Vec::new(), rename));
    let outcome = shell.fixture.context.foreground_executor().block_test(renaming);
    shell.fixture.wait_for_structure();
    let kept = shell.fixture.context.read(|app| shell.fixture.documents.read(app).find(&new).map(|entry| entry.is_dirty(app)));
    shell.run("file.save-all");

    // Assert
    assert_eq!((outcome, kept), (Ok(()), Some(true)));
    assert_eq!(fs::read_to_string(&new).ok().as_deref(), Some(TYPED));
    assert!(!shell.file.exists(), "saving made the old file again");
}

/// Covers COMPARE-109: replacing in several files changes the open document, unsaved text and all, and gives it no tab.
#[test]
fn change_files_when_the_document_has_no_tab_should_change_its_unsaved_text() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");
    let version = Some(shell.fixture.context.read(|app| {
        let model = shell.comparison.read(app).document().read(app).model().expect("the text is there");
        model.version().get()
    }));
    let edits = vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(3), text: "ONE".to_owned() }];
    let files = vec![FileEdits { path: shell.file.to_string_lossy().into_owned(), version, text_hash: None, edits }];

    // Act
    let changing = shell.fixture.context.update(|app| GlobalActions::change_files(app, "Replace".into(), files));
    let outcome = shell.fixture.context.foreground_executor().block_test(changing);
    shell.fixture.wait_for_structure();

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(shell.document(), Some((TYPED.replace("one", "ONE"), true)));
    assert_eq!((shell.tabs().len(), shell.on_disk().as_str()), (1, NOW));
}
