//! Integration tests for saving a file that another program changed: Rustide looks before it writes (specs/shell/changes-outside.md, OUTSIDE-040 to
//! OUTSIDE-042, with OUTSIDE-004, OUTSIDE-023 to OUTSIDE-025, OUTSIDE-030 and OUTSIDE-031), whatever saves the file. Each test looks at the whole file
//! afterwards.

use std::{
    fs,
    time::{Duration, SystemTime},
};

use rustide_commands::CommandOutcome;
use rustide_user_interface::StatusMessage;
use serde_json::{Value, json};

use crate::saving_shell::{CHANGED_ON_DISK, FIRST, Noticed, OPENED, SAVE_OVER_CHANGES, SECOND, SavingShell, Seen, THEIRS, THEIRS_AGAIN, THIRD, Way, mine};

/// Covers OUTSIDE-040 and OUTSIDE-041: whatever saves the file, it asks first, although nothing has told Rustide of the change. Nothing is written, and what
/// was to come after saving has not begun.
#[test]
fn saving_when_another_program_changed_the_file_should_ask_and_write_nothing() {
    // Every way is tried before the test fails, so that a failure names all of them.
    let mut wrong = Vec::new();
    for way in Way::ALL {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let before = shell.everything_on_disk();

        // Act
        let asked = shell.save_by(way);

        let seen = shell.seen(FIRST);
        let has_asked = asked.is_some_and(|question| question.is_about_saving_over(&[FIRST]));
        let is_untouched = seen == Seen::unsaved_over(THEIRS) && shell.everything_on_disk() == before;
        if !has_asked || !is_untouched || shell.has_gone_on(way) {
            wrong.push(format!("{way:?}: asked: {has_asked}, went on: {}, {seen:?}", shell.has_gone_on(way)));
        }
    }

    // Assert
    assert!(wrong.is_empty(), "these did not ask, or did something before the answer:\n{}", wrong.join("\n"));
}

/// Covers OUTSIDE-022, OUTSIDE-023 and OUTSIDE-040: it is the same when Rustide has learned of the change already, as long as the user has not decided.
#[test]
fn save_when_the_user_has_not_decided_about_a_noticed_change_should_ask_and_write_nothing() {
    for noticed in [Noticed::Never, Noticed::QuestionWaits, Noticed::KeptByAnAgent] {
        for way in [Way::Save, Way::SaveAll] {
            // Arrange
            let shell = SavingShell::new(way).expect("the workbench opens");
            shell.open_and_type(FIRST);
            shell.write(FIRST, THEIRS);
            shell.notice(noticed, &[FIRST]);

            // Act
            let asked = shell.save_by(way);

            // Assert
            assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "{way:?}, {noticed:?}");
            assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "{way:?}, {noticed:?} asked: {asked:?}");
        }
    }
}

/// Covers OUTSIDE-040 with FILECMD-005: Ctrl+S is the same command.
#[test]
fn simulate_keystrokes_when_ctrl_s_is_pressed_after_another_program_changed_the_file_should_ask_and_write_nothing() {
    // Arrange
    let mut shell = SavingShell::new(Way::Save).expect("the workbench opens");
    shell.open_and_type(FIRST);
    shell.write(FIRST, THEIRS);

    // Act
    shell.press("ctrl-s");

    // Assert
    let asked = shell.question();
    assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS));
    assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
}

/// Covers OUTSIDE-040 and QUESTION-067: without a window nothing else is different: the question is asked, and its answers are carried out.
#[test]
fn save_when_rustide_runs_without_a_window_should_ask_too() {
    for (answer, expected) in [("cancel", Seen::unsaved_over(THEIRS)), ("save-mine", Seen::saved(&mine())), ("load", Seen::saved(THEIRS))] {
        // Arrange
        let shell = SavingShell::without_a_window(Way::Save).expect("the workbench is created");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);

        // Act
        let asked = shell.save_by(Way::Save);

        // Assert
        assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "before the answer {answer}");
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
        shell.answer(answer);
        assert_eq!((shell.seen(FIRST), shell.question()), (expected, None), "after the answer {answer}");
    }
}

/// Covers OUTSIDE-040 and OUTSIDE-103: the texts, the files with their folders, and the answers, of which Cancel is the default and the way out.
#[test]
fn save_all_when_it_asks_should_show_the_texts_of_the_specification() {
    let one = "Another program changed this file after you opened or last saved it. Saving replaces that version with yours, and it cannot be brought back.";
    let several =
        "Another program changed these files after you opened or last saved them. Saving replaces those versions with yours, and they cannot be brought back.";
    for (names, text) in [(vec![FIRST], one), (vec![FIRST, SECOND], several)] {
        // Arrange
        let shell = SavingShell::new(Way::SaveAll).expect("the workbench opens");
        for name in &names {
            shell.open_and_type(name);
            shell.write(name, THEIRS);
        }

        // Act
        shell.save_by(Way::SaveAll);

        // Assert
        let question = shell.state("shell.question");
        let answers: Vec<[Value; 4]> = question["answers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|answer| ["id", "label", "isDefault", "isWayOut"].map(|field| answer.get(field).cloned().unwrap_or_default()))
            .collect();
        let expected = [
            [json!("save-mine"), json!("Save My Version"), json!(false), json!(false)],
            [json!("load"), json!("Load from Disk"), json!(false), json!(false)],
            [json!("cancel"), json!("Cancel"), json!(true), json!(true)],
        ];
        assert_eq!(question["kind"], json!(SAVE_OVER_CHANGES), "{names:?}: {question}");
        assert_eq!((&question["title"], &question["question"]), (&json!("Save Changed Files"), &json!(text)), "{names:?}");
        assert_eq!(answers, expected, "{names:?}");
        let has_folder = |item: &Value| item["detail"].as_str().is_some_and(|detail| detail.contains("work"));
        let has_folders = question["items"].as_array().is_some_and(|items| items.len() == names.len() && items.iter().all(has_folder));
        assert!(has_folders, "{names:?}: a file is listed without its folder: {question}");
    }
}

/// Covers OUTSIDE-040 and OUTSIDE-041: Cancel leaves the text, the unsaved mark and the file as they were, stops what was to come after saving, and decides
/// nothing, so the next save asks again.
#[test]
fn answer_cancel_when_saving_asked_should_leave_everything_and_ask_again_the_next_time() {
    for way in Way::ALL {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let before = shell.everything_on_disk();
        let asked = shell.save_by(way);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "{way:?} asked: {asked:?}");

        // Act
        let outcome = shell.answer("cancel");

        // Assert
        assert_eq!((outcome, shell.question()), (CommandOutcome::Completed, None), "{way:?}");
        assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "{way:?}");
        assert_eq!(shell.everything_on_disk(), before, "{way:?}: something was written");
        assert!(!shell.has_gone_on(way), "{way:?} went on after Cancel");
        let asked_again = shell.save_by(Way::Save);
        assert!(asked_again.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "{way:?}, saving again asked: {asked_again:?}");
        assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "{way:?}, saving again");
    }
}

/// Covers OUTSIDE-040 and OUTSIDE-041: Save My Version writes the text of the document, the whole of it and nothing else, and then what was started goes on.
#[test]
fn answer_save_my_version_when_saving_asked_should_write_the_document_and_go_on() {
    for way in Way::ALL {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let mut expected = shell.everything_on_disk();
        expected.insert(shell.path(FIRST), mine().into_bytes());
        let asked = shell.save_by(way);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "{way:?} asked: {asked:?}");

        // Act
        let outcome = shell.answer("save-mine");

        // Assert
        assert_eq!((outcome, shell.question()), (CommandOutcome::Completed, None), "{way:?}");
        assert!(shell.goes_on(way), "{way:?} does not go on");
        assert_eq!(shell.everything_on_disk(), expected, "{way:?}");
        assert_ne!(shell.seen(FIRST).is_unsaved, Some(true), "{way:?}: the document still counts as unsaved");
    }
}

/// Covers OUTSIDE-024, OUTSIDE-040 and OUTSIDE-041: Load from Disk writes nothing and shows the other program's version, and then what was started goes on,
/// since nothing is unsaved.
#[test]
fn answer_load_from_disk_when_saving_asked_should_take_the_version_on_disk_and_go_on() {
    for way in Way::ALL {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let before = shell.everything_on_disk();
        let asked = shell.save_by(way);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "{way:?} asked: {asked:?}");

        // Act
        let outcome = shell.answer("load");

        // Assert
        assert_eq!((outcome, shell.question()), (CommandOutcome::Completed, None), "{way:?}");
        assert!(shell.goes_on(way), "{way:?} does not go on");
        assert_eq!(shell.everything_on_disk(), before, "{way:?}: something was written");
        let seen = shell.seen(FIRST);
        assert!(seen.text.is_none() || seen == Seen::saved(THEIRS), "{way:?}: {seen:?}");
    }
}

/// Covers OUTSIDE-013, OUTSIDE-024 and OUTSIDE-040: after Load from Disk, Undo brings the edits back. The user has decided about the version on disk, so saving
/// them writes over it without asking.
#[test]
fn undo_when_the_version_on_disk_was_loaded_while_saving_should_bring_the_edits_back() {
    // Arrange
    let shell = SavingShell::new(Way::Save).expect("the workbench opens");
    shell.open_and_type(FIRST);
    shell.write(FIRST, THEIRS);
    shell.save_by(Way::Save);
    shell.answer("load");
    let loaded = shell.seen(FIRST);

    // Act
    shell.run("edit.undo", &[]);

    // Assert
    assert_eq!(loaded, Seen::saved(THEIRS), "the version on disk was not loaded");
    assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "the edits are back");
    assert_eq!((shell.save_by(Way::Save), shell.seen(FIRST)), (None, Seen::saved(&mine())), "saving them");
}

/// Covers OUTSIDE-023 and OUTSIDE-040: after the user's Keep My Edits, saving writes over that very version without asking, whatever saves.
#[test]
fn saving_when_the_user_has_kept_the_edits_should_ask_nothing() {
    for way in Way::ALL {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let by_itself = shell.follow(&[FIRST]);
        shell.answer("keep");
        let kept = shell.seen(FIRST);

        // Act
        let asked = shell.save_by(way);

        // Assert
        assert_eq!(by_itself.map(|question| question.kind).as_deref(), Some(CHANGED_ON_DISK), "{way:?}");
        assert_eq!(kept, Seen::unsaved_over(THEIRS), "{way:?}: the answer itself writes nothing");
        assert_eq!(asked, None, "{way:?} asked about a version that the user has decided about");
        assert!(shell.goes_on(way), "{way:?} does not go on");
        assert_eq!(shell.seen(FIRST).on_disk, Some(mine().into_bytes()), "{way:?}");
    }
}

/// Covers OUTSIDE-023 and OUTSIDE-040: the decision holds for one version. After yet another change, saving asks again.
#[test]
fn saving_when_the_file_changed_again_after_the_edits_were_kept_should_ask_again() {
    for way in Way::ALL {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        shell.follow(&[FIRST]);
        shell.answer("keep");
        shell.write(FIRST, THEIRS_AGAIN);

        // Act
        let asked = shell.save_by(way);

        // Assert
        assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS_AGAIN), "{way:?}");
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "{way:?} asked: {asked:?}");
        assert!(!shell.has_gone_on(way), "{way:?} went on before the answer");
    }
}

/// Covers OUTSIDE-004 and OUTSIDE-040: what Rustide has written is the new base. The next save asks nothing, until another program changes the file again.
#[test]
fn save_when_the_users_version_was_saved_before_should_ask_only_after_another_change() {
    // Arrange
    let shell = SavingShell::new(Way::Save).expect("the workbench opens");
    shell.open_and_type(FIRST);
    shell.write(FIRST, THEIRS);
    shell.save_by(Way::Save);
    shell.answer("save-mine");
    let first = shell.seen(FIRST);
    shell.open_and_type(FIRST);

    // Act
    let asked = shell.save_by(Way::Save);

    // Assert
    let second = shell.seen(FIRST);
    assert_eq!(first, Seen::saved(&mine()), "the first save");
    assert_eq!((asked, second.is_unsaved), (None, Some(false)), "the second save");
    assert_eq!(second.on_disk, second.text.map(String::into_bytes), "the second save");
    shell.open_and_type(FIRST);
    shell.write(FIRST, THEIRS_AGAIN);
    let asked_again = shell.save_by(Way::Save);
    assert!(asked_again.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "the third save asked: {asked_again:?}");
    assert_eq!(shell.seen(FIRST).on_disk, Some(THEIRS_AGAIN.as_bytes().to_vec()), "the third save");
}

/// Covers OUTSIDE-004 and OUTSIDE-040: the same bytes written anew by another program are no change, whatever time the file has then. Saving asks nothing.
#[test]
fn saving_when_another_program_wrote_the_same_bytes_should_ask_nothing() {
    for way in Way::ALL {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write_the_same_again(FIRST, SystemTime::now() + Duration::from_mins(1));

        // Act
        let asked = shell.save_by(way);

        // Assert
        assert_eq!(asked, None, "{way:?} asked about a file that has not changed");
        assert!(shell.goes_on(way), "{way:?} does not go on");
        assert_eq!(shell.seen(FIRST).on_disk, Some(mine().into_bytes()), "{way:?}");
    }
}

/// Covers OUTSIDE-004: a file that has an earlier time than before, as after it was brought back from a copy, has changed when its bytes have, and only then.
#[test]
fn save_when_the_file_has_an_earlier_time_should_go_by_its_bytes() {
    for (content, expected) in [(OPENED, Seen::saved(&mine())), (THEIRS, Seen::unsaved_over(THEIRS))] {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, content);
        shell.write_the_same_again(FIRST, SystemTime::now() - Duration::from_hours(48));

        // Act
        let asked = shell.save_by(Way::Save);

        // Assert
        assert_eq!(shell.seen(FIRST), expected, "{content:?}");
        assert_eq!(asked.is_some_and(|question| question.is_about_saving_over(&[FIRST])), content == THEIRS, "{content:?}");
    }
}

/// Covers OUTSIDE-025: when the other program wrote exactly what the document holds, there is nothing to decide. The document counts as saved.
#[test]
fn save_when_the_file_already_holds_the_text_of_the_document_should_ask_nothing() {
    for way in [Way::Save, Way::SaveAll, Way::Exit] {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, mine());

        // Act
        let asked = shell.save_by(way);

        // Assert
        assert_eq!(asked, None, "{way:?}");
        assert!(shell.goes_on(way), "{way:?} does not go on");
        let seen = shell.seen(FIRST);
        assert!(seen.is_unsaved != Some(true) && seen.on_disk == Some(mine().into_bytes()), "{way:?}: {seen:?}");
    }
}

/// Covers OUTSIDE-040 with OUTSIDE-016: a file whose line breaks or encoding another program changed is another version too, although its text looks the same.
#[test]
fn save_when_only_the_line_breaks_or_the_encoding_changed_should_ask_and_write_nothing() {
    let wide: Vec<u8> = "\u{FEFF}".encode_utf16().chain(OPENED.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    let cases = [("line breaks", OPENED.replace('\n', "\r\n").into_bytes()), ("a signature", format!("\u{FEFF}{OPENED}").into_bytes()), ("UTF-16", wide)];
    for (case, content) in cases {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, &content);

        // Act
        let asked = shell.save_by(Way::Save);

        // Assert
        let expected = Seen { on_disk: Some(content), ..Seen::unsaved_over(THEIRS) };
        assert_eq!(shell.seen(FIRST), expected, "case: {case}");
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "case: {case}, asked: {asked:?}");
    }
}

/// Covers FILECMD-024 and FILECMD-030: a document without unsaved changes is not written, so it needs no question, and the other program's version stays.
#[test]
fn saving_when_the_document_is_unchanged_should_leave_the_changed_file_alone() {
    for way in [Way::Save, Way::SaveAll, Way::Build] {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_file(FIRST);
        shell.write(FIRST, THEIRS);

        // Act
        let asked = shell.save_by(way);

        // Assert
        let seen = shell.seen(FIRST);
        assert_eq!(asked, None, "{way:?}");
        assert_eq!((seen.on_disk, seen.is_unsaved), (Some(THEIRS.as_bytes().to_vec()), Some(false)), "{way:?}");
    }
}

/// Covers OUTSIDE-030 and OUTSIDE-031: a file that is gone holds no other version. Saving writes it again without asking, with its folder if that is gone too.
#[test]
fn saving_when_the_file_was_deleted_should_write_it_again_without_asking() {
    let nested = "work/Deep/Down/Fourth.txt";
    for is_folder_gone in [false, true] {
        for way in [Way::Save, Way::SaveAll, Way::Exit] {
            // Arrange
            let shell = SavingShell::new(way).expect("the workbench opens");
            fs::create_dir_all(shell.path("work/Deep/Down")).expect("the folder can be created");
            shell.write(nested, OPENED);
            shell.open_and_type(nested);
            fs::remove_file(shell.path(nested)).expect("the file can be deleted");
            if is_folder_gone {
                fs::remove_dir_all(shell.path("work/Deep")).expect("the folder can be deleted");
            }

            // Act
            let asked = shell.save_by(way);

            // Assert
            assert_eq!(asked, None, "{way:?}, the folder is gone: {is_folder_gone}");
            assert!(shell.goes_on(way), "{way:?}, the folder is gone: {is_folder_gone}");
            let seen = shell.seen(nested);
            assert_eq!(seen.on_disk, Some(mine().into_bytes()), "{way:?}, the folder is gone: {is_folder_gone}, status: {}", shell.status());
            assert_ne!(seen.is_unsaved, Some(true), "{way:?}, the folder is gone: {is_folder_gone}");
        }
    }
}

/// Covers OUTSIDE-040 and FILECMD-035: a folder that another program put in the place of the file stays with everything in it. The document keeps its edits,
/// nothing goes on, and the user is told which file was not saved.
#[test]
fn saving_when_a_folder_has_taken_the_place_of_the_file_should_leave_it_and_say_so() {
    // Every way is tried before the test fails, so that a failure names all of them.
    let mut untold = Vec::new();
    for way in Way::ALL {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.replace_by_a_folder(FIRST);
        let before = shell.everything_on_disk();
        shell.context.update(|app| StatusMessage::set(app, "nothing yet".to_owned()));

        // Act
        let asked = shell.save_by(way);
        // Git and a build say it in their own windows too, whose states hold the message (GITBASE-050, BUILD-021).
        let messages = [shell.state("git.repository")["message"].take(), shell.state("build.status")];
        let told = format!("{} {asked:?} {messages:?}", shell.status());

        // Assert
        if asked.is_some() {
            shell.answer("save-mine");
        }
        assert_eq!(shell.everything_on_disk(), before, "{way:?}");
        assert_eq!(shell.seen(FIRST), Seen { on_disk: None, ..Seen::unsaved_over(THEIRS) }, "{way:?}");
        assert!(!shell.has_gone_on(way), "{way:?} went on without the file");
        if !told.contains("First.txt") {
            untold.push(format!("{way:?}: {told}"));
        }
    }
    assert!(untold.is_empty(), "the user is not told which file was not saved:\n{}", untold.join("\n"));
}

/// Covers OUTSIDE-005 and OUTSIDE-040: a changed file that cannot be read, because the other program holds it, is not written over unseen, neither at once nor
/// after Save My Version. Only Windows lets a program hold a file like that.
#[test]
fn saving_when_the_changed_file_cannot_be_read_should_not_write_over_it() {
    for way in Way::ALL {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let held = shell.hold(FIRST).expect("the other program can hold its file");
        let can_be_read = fs::read(shell.path(FIRST)).is_ok();
        assert_eq!(can_be_read, !cfg!(windows), "whether the file can still be read");
        if can_be_read {
            return;
        }

        // Act
        shell.save_by(way);

        // Assert
        assert!(!shell.has_gone_on(way), "{way:?} went on without the file");
        drop(held);
        assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "{way:?}, status: {}", shell.status());
    }
}

/// Covers OUTSIDE-040 and QUESTION-022: when the file changes once more while the question is open, the answer was about another version. No answer writes over
/// the new one or takes the text of the one that is gone; Save My Version asks again, and then holds.
#[test]
fn answer_when_the_file_changed_again_meanwhile_should_not_write_over_the_newest_version() {
    for answer in ["save-mine", "load", "cancel"] {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let asked = shell.save_by(Way::Save);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
        shell.write(FIRST, THEIRS_AGAIN);

        // Act
        shell.answer(answer);

        // Assert
        let seen = shell.seen(FIRST);
        let asked_again = shell.question();
        assert_eq!(seen.on_disk, Some(THEIRS_AGAIN.as_bytes().to_vec()), "{answer}");
        if answer == "load" {
            assert!(seen == Seen::saved(THEIRS_AGAIN) || seen == Seen::unsaved_over(THEIRS_AGAIN), "{answer}: {seen:?}");
            continue;
        }
        assert_eq!(seen, Seen::unsaved_over(THEIRS_AGAIN), "{answer}");
        assert_eq!(asked_again.is_some_and(|question| question.is_about_saving_over(&[FIRST])), answer == "save-mine", "{answer}");
        if answer == "save-mine" {
            shell.answer("save-mine");
            assert_eq!((shell.seen(FIRST), shell.question()), (Seen::saved(&mine()), None), "the second answer");
        }
    }
}

/// Covers OUTSIDE-030, OUTSIDE-040 and QUESTION-022: when the file is deleted while the question is open, Save My Version writes it again, and the other
/// answers lose neither the text nor the unsaved mark and create no file.
#[test]
fn answer_when_the_file_was_deleted_meanwhile_should_lose_no_edit() {
    for answer in ["save-mine", "load", "cancel"] {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let asked = shell.save_by(Way::Save);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
        fs::remove_file(shell.path(FIRST)).expect("the file can be deleted");

        // Act
        shell.answer(answer);

        // Assert
        let expected = if answer == "save-mine" { Seen::saved(&mine()) } else { Seen { on_disk: None, ..Seen::unsaved_over(THEIRS) } };
        assert_eq!(shell.seen(FIRST), expected, "{answer}, status: {}", shell.status());
    }
}

/// Covers OUTSIDE-005, OUTSIDE-040 and FILECMD-035: when the other program holds the file while the question is open, no answer writes over it, and the
/// document keeps its edits. Only Windows lets a program hold a file like that.
#[test]
fn answer_when_the_file_can_no_longer_be_read_should_not_write_over_it() {
    for answer in ["save-mine", "load", "cancel"] {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let asked = shell.save_by(Way::Save);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
        let held = shell.hold(FIRST).expect("the other program can hold its file");
        let can_be_read = fs::read(shell.path(FIRST)).is_ok();
        assert_eq!(can_be_read, !cfg!(windows), "whether the file can still be read");
        if can_be_read {
            return;
        }

        // Act
        shell.answer(answer);

        // Assert
        drop(held);
        assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "{answer}, status: {}", shell.status());
    }
}

/// Covers OUTSIDE-040 and FILECMD-035: when a folder takes the place of the file while the question is open, no answer destroys anything: the folder stays with
/// what is in it, and the document keeps its edits.
#[test]
fn answer_when_a_folder_has_taken_the_place_of_the_file_should_destroy_nothing() {
    for answer in ["save-mine", "load", "cancel"] {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let asked = shell.save_by(Way::Save);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
        shell.replace_by_a_folder(FIRST);
        let before = shell.everything_on_disk();

        // Act
        shell.answer(answer);

        // Assert
        assert_eq!(shell.everything_on_disk(), before, "{answer}");
        assert_eq!(shell.seen(FIRST), Seen { on_disk: None, ..Seen::unsaved_over(THEIRS) }, "{answer}");
    }
}

/// Covers OUTSIDE-040 and QUESTION-022: when the other program has taken its change back while the question is open, Save My Version simply saves.
#[test]
fn answer_save_my_version_when_the_change_was_taken_back_meanwhile_should_save() {
    // Arrange
    let shell = SavingShell::new(Way::Save).expect("the workbench opens");
    shell.open_and_type(FIRST);
    shell.write(FIRST, THEIRS);
    let asked = shell.save_by(Way::Save);
    assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
    shell.write(FIRST, OPENED);

    // Act
    shell.answer("save-mine");

    // Assert
    assert_eq!((shell.seen(FIRST), shell.question()), (Seen::saved(&mine()), None));
}

/// Covers QUESTION-036: while the question is open, another command that saves writes nothing and asks no second question.
#[test]
fn save_when_the_question_is_open_already_should_write_nothing_and_leave_it() {
    for way in [Way::Save, Way::SaveAll, Way::Build] {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let asked = shell.save_by(Way::Save);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");

        // Act
        let still_asked = shell.save_by(way);

        // Assert
        assert_eq!(still_asked, asked, "{way:?}");
        assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "{way:?}");
        assert!(!shell.has_gone_on(way), "{way:?} went on");
    }
}

/// Opens three files with unsaved edits, the first and the third of which another program has changed since.
fn change_three(shell: &SavingShell) {
    for name in [FIRST, SECOND, THIRD] {
        shell.open_and_type(name);
    }
    for name in [FIRST, THIRD] {
        shell.write(name, THEIRS);
    }
}

/// Covers OUTSIDE-041: of several files, those that nobody else has changed are saved first, then one question lists the others. Cancel leaves these as they
/// are and stops the rest; the documents stay open.
#[test]
fn saving_when_some_of_several_files_were_changed_should_save_the_others_first_and_ask_once() {
    for way in Way::ALL_DOCUMENTS {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        change_three(&shell);

        // Act
        let asked = shell.save_by(way);

        // Assert
        let expected = [Seen::unsaved_over(THEIRS), Seen::saved(&mine()), Seen::unsaved_over(THEIRS)];
        assert_eq!([FIRST, SECOND, THIRD].map(|name| shell.seen(name)), expected, "{way:?}, while it asks");
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST, THIRD])), "{way:?} asked: {asked:?}");
        assert!(!shell.has_gone_on(way), "{way:?} went on before the answer");
        shell.answer("cancel");
        assert_eq!([FIRST, SECOND, THIRD].map(|name| shell.seen(name)), expected, "{way:?}, after Cancel");
        assert_eq!((shell.question(), shell.has_gone_on(way)), (None, false), "{way:?}, after Cancel");
    }
}

/// Covers OUTSIDE-024, OUTSIDE-040 and OUTSIDE-041: the other answers hold for all files of the question.
#[test]
fn answer_when_several_files_were_changed_should_hold_for_all_of_them() {
    for way in Way::ALL_DOCUMENTS {
        for (answer, on_disk) in [("save-mine", mine()), ("load", THEIRS.to_owned())] {
            // Arrange
            let shell = SavingShell::new(way).expect("the workbench opens");
            change_three(&shell);
            let asked = shell.save_by(way);
            assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST, THIRD])), "{way:?} asked: {asked:?}");

            // Act
            shell.answer(answer);

            // Assert
            assert!(shell.goes_on(way), "{way:?} does not go on after {answer}");
            for (name, expected) in [(FIRST, on_disk.clone()), (SECOND, mine()), (THIRD, on_disk)] {
                let seen = shell.seen(name);
                assert_eq!(seen.on_disk, Some(expected.clone().into_bytes()), "{way:?}, {answer}, {name}");
                assert!(seen.text.is_none() || seen == Seen::saved(&expected), "{way:?}, {answer}, {name}: {seen:?}");
            }
        }
    }
}

/// Covers OUTSIDE-040, OUTSIDE-041 and QUESTION-022: when one of several files changes once more while the question is open, its newest version is not written
/// over, and nothing goes on before the user has decided about it.
#[test]
fn answer_save_my_version_when_one_of_several_files_changed_again_should_ask_about_it() {
    for way in Way::ALL_DOCUMENTS {
        // Arrange
        let shell = SavingShell::new(way).expect("the workbench opens");
        change_three(&shell);
        let asked = shell.save_by(way);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST, THIRD])), "{way:?} asked: {asked:?}");
        shell.write(THIRD, THEIRS_AGAIN);

        // Act
        shell.answer("save-mine");

        // Assert
        let asked_again = shell.question();
        assert_eq!(shell.seen(THIRD), Seen::unsaved_over(THEIRS_AGAIN), "{way:?}");
        let is_listed =
            asked_again.as_ref().is_some_and(|question| question.kind.starts_with(SAVE_OVER_CHANGES) && question.files.contains(&"Third.txt".into()));
        assert!(is_listed, "{way:?} asked again: {asked_again:?}");
        assert!(!shell.has_gone_on(way), "{way:?} went on");
    }
}

/// Covers FINDFILES-052 and OUTSIDE-040: Replace in Files changes an open document in the editor only, so the version of another program stays on the disk, and
/// saving the document afterwards asks.
#[test]
fn replace_all_when_another_program_changed_an_open_file_should_not_write_over_it() {
    for is_edited in [true, false] {
        // Arrange
        let shell = SavingShell::new(Way::SaveAll).expect("the workbench opens");
        if is_edited {
            shell.open_and_type(FIRST);
        } else {
            shell.open_file(FIRST);
        }
        shell.write(FIRST, THEIRS);
        let options = [("matchCase", "true"), ("matchWholeWord", "false"), ("useRegularExpressions", "false"), ("lookIn", "all-open-documents")];
        let texts = [("text", "second"), ("newText", "replaced")];

        // Act
        let outcome = shell.run("find-in-files.replace-all", &[&texts[..], &options[..]].concat());

        // Assert
        let after = shell.seen(FIRST);
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "edited: {is_edited}: {outcome:?}");
        assert!(after.text.as_ref().is_some_and(|text| text.contains("replaced line")), "edited: {is_edited}: nothing was replaced: {after:?}");
        assert_eq!((after.is_unsaved, after.on_disk.as_deref()), (Some(true), Some(THEIRS.as_bytes())), "edited: {is_edited}, after replacing");
        let asked = shell.save_by(Way::SaveAll);
        assert_eq!(shell.seen(FIRST), after, "edited: {is_edited}, after saving");
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "edited: {is_edited}, saving asked: {asked:?}");
    }
}
