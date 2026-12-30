//! Behavior tests for the ways in which the unsaved text of a document that only comparisons show could get lost: saves that fail, saving and closing at the
//! same time, Cancel, every order of closing, and changes from outside (specs/editor/comparison.md, COMPARE-049 and COMPARE-109).

use std::{fs, path::Path, slice};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_user_interface::{CommandDispatcher, GlobalActions, SavePurpose, follow_changed_files, save_changed_documents};
use serde_json::{Value, json};

use crate::{
    comparison_document::{compare, status},
    documents_without_tab::{Changed, NOW, TYPED, typed},
    editor_fixture::EditorFixture,
};

/// The command that closes one tab.
const CLOSE: &str = "window.close-document";

/// The commands that ask about unsaved text before they close or end something.
const ASKING: [&str; 4] = [CLOSE, "window.close-all-tabs", "window.close-all-but-pinned", "file.exit"];

/// The text after "cd" was typed behind what [`Changed::new`] has typed.
const TYPED_ON: &str = "one\nabcdtwo new\n";

/// Why a file cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Obstacle {
    /// It is write-protected.
    WriteProtected,
    /// A folder has its name.
    FolderInItsPlace,
    /// Its folder is gone.
    FolderGone,
}

impl Obstacle {
    /// Puts the obstacle in the way of saving `file`.
    #[expect(clippy::expect_used, reason = "an obstacle that cannot be made must fail the test")]
    fn put(self, file: &Path) {
        match self {
            Self::WriteProtected => protect(file, true),
            Self::FolderInItsPlace => {
                fs::remove_file(file).and_then(|()| fs::create_dir_all(file)).expect("a folder can take the place");
            }
            Self::FolderGone => fs::remove_dir_all(file.with_file_name("")).expect("the folder can be removed"),
        }
    }
}

/// Makes `file` write-protected, or takes that back.
#[expect(clippy::expect_used, reason = "a protection that cannot be changed must fail the test")]
fn protect(file: &Path, is_protected: bool) {
    let mut permissions = fs::metadata(file).expect("the file is there").permissions();
    permissions.set_readonly(is_protected);
    fs::set_permissions(file, permissions).expect("the protection can be changed");
}

/// Gives `answer` to the question that is open in `shell`, whoever has opened it, and returns whether there was one.
fn answer_what_is_asked(shell: &Changed, answer: &str) -> bool {
    let number = shell.question().get("id").cloned().unwrap_or_default();
    if number.is_null() {
        return false;
    }
    shell.fixture.run("window.answer-question", &[("question", &number.to_string()), ("answer", answer)]);
    shell.fixture.wait_for_structure();
    true
}

/// Returns whether `text` is lost neither way: it is in the file, or it is the unsaved text of the open document.
fn is_kept(shell: &Changed, text: &str) -> bool {
    shell.on_disk() == text || shell.document() == Some((text.to_owned(), true))
}

/// Returns the version of the text that `shell` compares at the right.
fn version_of(shell: &Changed) -> Option<u64> {
    shell.fixture.context.read(|app| shell.comparison.read(app).document().read(app).model().map(|model| model.version().get()))
}

/// Replaces the first word of the compared file, as replacing in several files does, in its text of `version`, and returns whether that was done.
fn replace_first_word(shell: &Changed, version: Option<u64>) -> bool {
    let edits = vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(3), text: "ONE".to_owned() }];
    let files = vec![FileEdits { path: shell.file.to_string_lossy().into_owned(), version, text_hash: None, edits }];
    let changing = shell.fixture.context.update(|app| GlobalActions::change_files(app, "Replace".into(), files));
    let outcome = shell.fixture.context.foreground_executor().block_test(changing);
    shell.fixture.wait_for_structure();
    outcome.is_ok()
}

/// Covers COMPARE-109 with FILECMD-035 and DOCWELL-073: the last comparison closes, or Rustide exits, and "Save" is chosen, but the file cannot be written. The
/// comparison stays, floating or not, with the unsaved text, which can be saved once nothing is in the way any more.
#[test]
fn close_when_saving_fails_should_keep_the_comparison_and_the_text() {
    for command in ASKING {
        for obstacle in [Obstacle::WriteProtected, Obstacle::FolderInItsPlace, Obstacle::FolderGone] {
            for is_floating in [false, true] {
                // Arrange
                let shell = Changed::new().expect("the comparison opens");
                if is_floating {
                    shell.run("window.float-document");
                }
                obstacle.put(&shell.file);

                // Act
                let asked = shell.run(command);
                let has_answered = shell.answer(&asked, "save");

                // Assert
                let case = format!("{command}, {obstacle:?}, floating: {is_floating}: {}", status(&shell.fixture));
                assert!(has_answered, "{case}: {asked:?}");
                // Rustide may make the folder anew, and then the text is in the file.
                let is_written = obstacle == Obstacle::FolderGone && shell.on_disk() == TYPED;
                assert!(is_written || (shell.document(), shell.tabs().len()) == (typed(), 1), "{case}: {:?}", shell.state());
                if obstacle == Obstacle::WriteProtected {
                    protect(&shell.file, false);
                    shell.run("file.save-all");
                    assert_eq!((shell.on_disk().as_str(), shell.document()), (TYPED, Some((TYPED.to_owned(), false))), "{case}: saved later");
                }
            }
        }
    }
}

/// Covers COMPARE-109 with FILECMD-035: Save, Save All and saving before other work, such as a build, fail for a write-protected file. The text stays unsaved,
/// and it is said which file it is.
#[test]
fn save_when_the_file_of_a_document_without_a_tab_is_write_protected_should_name_it_and_keep_the_text() {
    for way in ["file.save", "file.save-all", "before other work"] {
        // Arrange
        let shell = Changed::new().expect("the comparison opens");
        protect(&shell.file, true);

        // Act
        let told = if way == "before other work" {
            let saving = shell.fixture.context.update(|app| save_changed_documents(&shell.fixture.documents, SavePurpose::SAVING, app));
            format!("{:?}", shell.fixture.context.foreground_executor().block_test(saving))
        } else {
            shell.run(if way == "file.save" { "file.save" } else { "file.save-all" });
            status(&shell.fixture)
        };

        // Assert
        assert!(told.contains("Sample.cs"), "{way}: {told}");
        assert_eq!((shell.document(), shell.on_disk().as_str(), shell.tabs().len()), (typed(), NOW, 1), "{way}: {told}");
        protect(&shell.file, false);
    }
}

/// Covers COMPARE-109 with FILECMD-037: the comparison closes while its document is still being saved, also when more was typed since the save began. The
/// newest text is in the file or still open, and "Save" writes it.
#[test]
fn close_when_the_document_is_being_saved_should_not_lose_the_newest_text() {
    for command in [CLOSE, "window.close-all-tabs"] {
        for goes_on_typing in [false, true] {
            for answer in ["cancel", "save"] {
                // Arrange
                let shell = Changed::new().expect("the comparison opens");
                let newest = if goes_on_typing { TYPED_ON } else { TYPED };

                // Act
                let outcome = shell.fixture.context.update(|app| {
                    let nothing = CommandArguments::default();
                    CommandDispatcher::run(CommandId::new("file.save"), &nothing, app);
                    if goes_on_typing {
                        CommandDispatcher::run(CommandId::new("editor.insert-text"), &CommandArguments::default().with("text", "cd"), app);
                    }
                    CommandDispatcher::run(CommandId::new(command), &nothing, app)
                });
                shell.fixture.wait_for_structure();
                let was_asked = answer_what_is_asked(&shell, answer);

                // Assert
                let case = format!("{command}, types on: {goes_on_typing}, {answer}, asked: {was_asked}, {outcome:?}, on the disk: {:?}", shell.on_disk());
                assert!(is_kept(&shell, newest), "{case}, open: {:?}", shell.document());
                assert!(answer == "cancel" || shell.on_disk() == newest, "{case}");
            }
        }
    }
}

/// Covers COMPARE-109: Cancel at one question after the other, in the well and in a window of its own, keeps the comparison, the text and the steps of Undo.
#[test]
fn close_when_every_question_is_canceled_should_change_nothing() {
    for is_floating in [false, true] {
        // Arrange
        let shell = Changed::new().expect("the comparison opens");
        if is_floating {
            shell.run("window.float-document");
        }

        for command in ASKING {
            // Act
            let asked = shell.run(command);
            let has_answered = shell.answer(&asked, "cancel");

            // Assert
            assert!(has_answered, "{command}, floating: {is_floating}: {asked:?}");
            assert_eq!(
                (shell.document(), shell.compared_text().as_str(), shell.on_disk().as_str()),
                (typed(), TYPED, NOW),
                "{command}, floating: {is_floating}"
            );
            assert_eq!((shell.tabs().len(), shell.without_tab().len()), (1, 1), "{command}, floating: {is_floating}");
        }
        shell.run("edit.undo");
        assert_eq!((shell.compared_text().as_str(), shell.document().map(|(_, is_unsaved)| is_unsaved)), (NOW, Some(false)), "floating: {is_floating}");
    }
}

/// Covers COMPARE-109: two comparisons and a tab of the file close in every order. Only the last one asks, whichever it is, Cancel keeps the text there, and
/// Don't Save gives it up.
#[test]
fn close_when_three_tabs_show_the_document_should_ask_only_at_the_last_one() {
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        // Arrange
        let shell = Changed::new().expect("the comparison opens");
        shell.run_on("file.open-file", &shell.file);
        shell.compare_again().expect("the second comparison opens");
        let paths: Vec<String> =
            shell.state()["documents"].as_array().into_iter().flatten().filter_map(|tab| tab["path"].as_str().map(str::to_owned)).collect();
        assert_eq!(paths.len(), 3, "{order:?}: {paths:?}");
        let last = Path::new(&paths[order[2]]);

        for index in [order[0], order[1]] {
            // Act
            let outcome = shell.run_on(CLOSE, Path::new(&paths[index]));

            // Assert
            assert_eq!((outcome, shell.document()), (CommandOutcome::Completed, typed()), "{order:?}, {}", paths[index]);
        }
        let first_time = shell.run_on(CLOSE, last);
        let was_canceled = shell.answer(&first_time, "cancel");
        assert_eq!((was_canceled, shell.document(), shell.tabs().len()), (true, typed(), 1), "{order:?}: {first_time:?}");
        let second_time = shell.run_on(CLOSE, last);
        let was_given_up = shell.answer(&second_time, "dont-save");
        assert_eq!((was_given_up, shell.document(), shell.tabs().len()), (true, None, 0), "{order:?}: {second_time:?}");
        assert_eq!(shell.on_disk(), NOW, "{order:?}");
    }
}

/// Covers COMPARE-109 with OUTSIDE-030 and OUTSIDE-041: another program deletes or changes the file before the last comparison closes, or while the question is
/// open. "Save" loses neither the unsaved text nor, without another question, what the other program wrote. Cancel keeps the text.
#[test]
fn close_when_another_program_changes_the_file_should_lose_neither_text() {
    let theirs = "written by another program\n";
    for content in [Some(theirs), None] {
        for is_during_the_question in [false, true] {
            for answer in ["cancel", "save"] {
                // Arrange
                let shell = Changed::new().expect("the comparison opens");
                let interfere = || {
                    if let Some(text) = content { fs::write(&shell.file, text) } else { fs::remove_file(&shell.file) }.expect("the file can be changed");
                    shell.fixture.context.update(|app| follow_changed_files(&shell.fixture.documents, slice::from_ref(&shell.file), app));
                    shell.fixture.wait_for_structure();
                };
                if !is_during_the_question {
                    interfere();
                }

                // Act
                let asked = shell.run(CLOSE);
                if is_during_the_question {
                    interfere();
                }
                let has_answered = shell.answer(&asked, answer);

                // Assert
                let case = format!("{content:?}, during the question: {is_during_the_question}, {answer}: {}", shell.question());
                assert!(has_answered, "{case}: {asked:?}");
                assert!(is_kept(&shell, TYPED), "{case}, open: {:?}, on the disk: {:?}", shell.document(), shell.on_disk());
                assert!(content.is_none() || shell.on_disk() == theirs, "{case}: the text of the other program was written over");
                assert!(answer == "save" || shell.document() == typed(), "{case}");
            }
        }
    }
}

/// Covers COMPARE-049 and COMPARE-109: replacing in several files changes a document that only a comparison shows and that had no changes before. It counts as
/// unsaved without a tab, closing asks about it, and one Undo takes the change back.
#[test]
fn change_files_when_the_compared_document_was_unchanged_should_make_it_unsaved_without_a_tab() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (file, comparison) = compare(&fixture, "one\ntwo old\n", NOW).expect("the comparison opens");
    let shell = Changed { fixture, file, comparison };

    // Act
    let is_changed = replace_first_word(&shell, version_of(&shell));

    // Assert
    let replaced = NOW.replace("one", "ONE");
    assert!(is_changed, "{}", status(&shell.fixture));
    assert_eq!((shell.document(), shell.on_disk().as_str()), (Some((replaced.clone(), true)), NOW));
    assert_eq!((shell.tabs().len(), shell.without_tab().len()), (1, 1), "{}", shell.state());
    let asked = shell.run(CLOSE);
    assert!(shell.answer(&asked, "cancel"), "{asked:?}");
    assert_eq!(shell.document(), Some((replaced, true)));
    shell.run("edit.undo");
    assert_eq!(shell.compared_text(), NOW);
}

/// Covers COMPARE-109: edits of several files that were found in an earlier text change nothing, so that what was typed since stays. With the text of now they
/// are made, and one Undo leaves just what was typed.
#[test]
fn change_files_when_more_was_typed_meanwhile_should_keep_what_was_typed() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");
    let earlier = version_of(&shell);
    shell.fixture.type_text("cd");
    shell.fixture.wait_for_structure();

    // Act
    let is_changed = replace_first_word(&shell, earlier);
    let after_the_earlier = shell.document();
    let is_changed_now = replace_first_word(&shell, version_of(&shell));
    let after_the_newer = shell.document();
    shell.run("edit.undo");

    // Assert
    assert_eq!((is_changed, after_the_earlier), (false, Some((TYPED_ON.to_owned(), true))));
    assert_eq!((is_changed_now, after_the_newer), (true, Some((TYPED_ON.replace("one", "ONE"), true))));
    assert_eq!((shell.document(), shell.tabs().len()), (Some((TYPED_ON.to_owned(), true)), 1));
}

/// Covers COMPARE-109: a comparison that floats in a window of its own and that a feature closes without a question leaves the unsaved text in a tab.
#[test]
fn close_when_nobody_is_asked_and_the_comparison_floats_should_give_the_document_a_tab() {
    // Arrange
    let shell = Changed::new().expect("the comparison opens");
    let tab = shell.state()["documents"][0]["path"].as_str().map(str::to_owned).expect("the comparison has a tab");
    shell.run("window.float-document");
    let was_floating = shell.state()["documents"][0]["floating"].clone();

    // Act
    let closed = shell.fixture.context.update(|app| shell.fixture.documents.update(app, |well, context| well.close(Path::new(&tab), context)));
    shell.fixture.wait_for_structure();

    // Assert
    let state = shell.state();
    assert_ne!(was_floating, Value::Null, "the comparison floats");
    assert_eq!(closed, Ok(()));
    assert_eq!((shell.document(), shell.tabs().len(), shell.without_tab().len()), (typed(), 1, 0), "{state}");
    assert_eq!(state["documents"][0]["path"], json!(shell.file.to_string_lossy()), "{state}");
}
