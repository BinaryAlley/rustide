//! Hostile-input tests for what an agent may change with the box in which a symbol gets another name, what a refusal tells, and what the state of the open
//! rename shows (specs/editor/rename.md: RENAME-023, RENAME-034 and RENAME-035). The agent may use the solution's folder only.

use std::fs;

use rustide_language::{ChangedFile, ChangedText, RenameChanges, RenameConflict, RenameObstacle, RenamePlaces, Utf16Place};
use rustide_text::TextVersion;
use serde_json::{Value, json};

use crate::{
    mcp_shell::{PERMISSIONS, text},
    quick_action_shell::{ActionShell, CART, OPERATIONS, SHELF, WAYS, Way, change_at_start, has_failed_with_a_reason, leaks_in, vault_change},
    rename_shell::{
        APPLY, BOX, CANCEL, CLOSED_FILES, EVERY_PRESENT, Present, RENAME, RenameBox as _, Renames as _, SET_NAME, SHELF_NAME, conflict_in, place,
        start_renaming, without_folders,
    },
};

/// What a refusal says about a name that is used already.
const TAKEN: &str = "already used";

/// Returns what of the files that no agent may use is in the state of the open rename, as the agent reads it.
fn leaks_in_box(shell: &ActionShell) -> usize {
    leaks_in(&[(BOX.to_owned(), shell.read(BOX).to_string())]).len()
}

/// Returns the states in which the agent reads something of the files that no agent may use.
fn states_that_leak(shell: &ActionShell) -> Vec<String> {
    leaks_in(&shell.everything_read()).into_iter().map(|(state, _)| state.to_owned()).collect()
}

/// Returns the names of the files in the list `name` of `state`, in the order of the letters.
fn files_in(state: &Value, name: &str) -> Vec<String> {
    let listed = without_folders(state.get(name).unwrap_or(&Value::Null));
    let mut names: Vec<String> = listed.as_array().into_iter().flatten().map(|file| text(file, "path").to_owned()).collect();
    names.sort();
    names
}

/// Covers RENAME-034 and RENAME-035: the box of an agent or of a person renames for an agent in a file that is not open only with Change Closed Files. Every
/// other permission together is not enough. A refusal names the permission, changes nothing and leaves the box, with which a person then renames.
#[test]
fn apply_rename_when_a_file_is_not_open_should_need_the_permission() {
    let others: Vec<&str> = PERMISSIONS.iter().map(|permission| permission.name).filter(|name| *name != CLOSED_FILES).collect();
    for is_opened_by_the_agent in [true, false] {
        for permissions in [&[][..], &others, &[CLOSED_FILES]] {
            // Arrange
            let shell = start_renaming(permissions).expect("the app starts");
            shell.open_answered_box(is_opened_by_the_agent, &[shell.shelf_change()], Vec::new()).expect("the box opens");
            let (before, steps, names) = (shell.now(), shell.shell.state("shell.undo-steps"), shell.names_in_box());

            // Act
            let outcome = shell.apply_box(true);

            // Assert
            let case = format!("opened by the agent: {is_opened_by_the_agent}, {permissions:?}");
            let ending = shell.ending(outcome.as_ref());
            if permissions == [CLOSED_FILES] {
                assert_eq!((shell.is_renamed(), shell.open_rename()), ((true, true), Value::Null), "{case}: {ending}");
            } else {
                assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").contains(CLOSED_FILES), "{case}: {ending}");
                assert_eq!((shell.now(), shell.shell.state("shell.undo-steps"), shell.names_in_box()), (before, steps, names), "{case}");
                // A rename that stopped asks for the places and the edits again (RENAME-032).
                shell.find_places_in(&[shell.shelf_change()]);
                shell.answer_box(&[shell.shelf_change()], Vec::new());
                shell.apply_box(false);
                assert!(shell.shell.wait_until(|_| shell.is_renamed() == (true, true)), "{case}: a person renames with the same box");
            }
        }
    }
}

/// Covers RENAME-034: open documents alone need no permission in the box either. The document is unsaved then, and nothing is written.
#[test]
fn apply_rename_when_only_open_documents_change_should_need_no_permission() {
    for is_opened_by_the_agent in [true, false] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        shell.open_answered_box(is_opened_by_the_agent, &[], Vec::new()).expect("the box opens");
        let on_disk = shell.now().on_disk;

        // Act
        let outcome = shell.apply_box(true);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert_eq!(shell.now().document("Cart.cs"), Some((CART.replace("Cart", "Hamper").as_str(), true)), "{ending}");
        assert_eq!((shell.now().on_disk, shell.open_rename()), (on_disk, Value::Null));
    }
}

/// Has the box of an agent, or of a person, change a file that the agent may not use in every [`Way`], and has the agent press Enter in it, although it has the
/// permission Change Closed Files. Nothing is changed, the box stays, and nothing that the agent reads before and after names the file.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn apply_in_closed_files(is_opened_by_the_agent: bool) {
    for way in WAYS {
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let closed = vault_change(shell.vault(way).expect("the file can be named"));
        shell.open_answered_box(is_opened_by_the_agent, &[shell.shelf_change(), closed], Vec::new()).expect("the box opens");
        let (before, steps, names) = (shell.now(), shell.shell.state("shell.undo-steps"), shell.names_in_box());
        let case = format!("{way:?}, opened by the agent: {is_opened_by_the_agent}");
        assert_eq!(leaks_in(&shell.everything_read()), [], "{case}, before Enter");

        let outcome = shell.apply_box(true);

        let ending = shell.ending(outcome.as_ref());
        assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").contains("1 file "), "{case}: {ending}");
        assert_eq!((shell.now(), shell.shell.state("shell.undo-steps"), shell.names_in_box()), (before, steps, names), "{case}");
        assert_eq!(leaks_in(&shell.everything_read()), [], "{case}, after Enter");
    }
}

/// Covers RENAME-034 and RENAME-035: a file that the agent may not use, however it is named, stops the rename in the agent's own box as a whole.
#[test]
fn apply_rename_when_the_box_of_the_agent_has_a_closed_file_should_change_nothing_and_not_name_it() {
    apply_in_closed_files(true);
}

/// Covers RENAME-034 and RENAME-035: a box that a person has opened gives the agent no right to a file that it may not use.
#[test]
fn apply_rename_when_the_box_of_a_person_has_a_closed_file_should_change_nothing_and_not_name_it() {
    apply_in_closed_files(false);
}

/// Covers RENAME-034 and MCPOPTIONS-062: the state of the open rename, the refusal and the status bar are the same for the agent, word for word, whatever is at
/// the path of a file that it may not use.
#[test]
fn apply_rename_when_a_file_is_closed_to_the_agent_should_not_tell_whether_it_is_there() {
    let read_with = |way: Way, present: Present, permissions: &[&str]| {
        let shell = start_renaming(permissions).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        place(present, &path).expect("the file can be prepared");
        shell.open_answered_box(true, &[vault_change(path)], Vec::new()).expect("the box opens");
        let open = without_folders(&shell.read(BOX));
        let ending = shell.ending(shell.apply_box(true).as_ref());
        [open, ending.get("message").cloned().unwrap_or_default(), without_folders(&shell.read(BOX)), shell.read(OPERATIONS), shell.read("shell.status-bar")]
    };

    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InTheSettingsFolder] {
        for permissions in [&[][..], &[CLOSED_FILES]] {
            // Act
            let read = EVERY_PRESENT.map(|present| read_with(way, present, permissions));

            // Assert
            assert!(read[0][0].is_object() && read[0][1].as_str().is_some_and(|message| !message.is_empty()), "{way:?}: {read:?}");
            assert!(read.iter().all(|own| *own == read[0]), "{way:?}, {permissions:?}: {read:?}");
        }
    }
}

/// Covers RENAME-034 and RENAME-035: the state leaves out the places in a file that the agent may not read, however it is named, counts only those that it
/// lists, and says that some are missing. A person reads all of them.
#[test]
fn state_when_places_are_in_a_closed_file_should_leave_them_out_and_say_so() {
    for way in WAYS {
        for is_by_the_agent in [true, false] {
            // Arrange
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            let closed = vault_change(shell.vault(way).expect("the file can be named"));
            shell.open_box(is_by_the_agent);
            shell.find_places_in(&[shell.shelf_change(), closed]);

            // Act
            let (of_the_agent, of_a_person) = (shell.read(BOX), shell.open_rename());

            // Assert
            let case = format!("{way:?}, opened by the agent: {is_by_the_agent}: {of_the_agent}");
            assert_eq!(files_in(&of_the_agent, "places"), ["Cart.cs", SHELF_NAME], "{case}");
            assert_eq!((of_the_agent.get("placeCount"), of_the_agent.get("hasOmittedPlaces")), (Some(&json!(2)), Some(&json!(true))), "{case}");
            assert_eq!((of_a_person.get("placeCount"), of_a_person.get("hasOmittedPlaces")), (Some(&json!(3)), Some(&json!(false))), "{case}");
            assert_eq!(leaks_in_box(&shell), 0, "{case}");
        }
    }
}

/// Covers RENAME-035: `drawnIn` has a document that a person has open and that is closed to the agent for the person only, also when it has a conflict.
#[test]
fn state_when_a_closed_file_is_drawn_should_leave_it_out() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        shell.open_as_a_person(&path).expect("the file opens");
        let version = shell.service.opened_documents().last().map_or(TextVersion::new(0), |(_, snapshot)| snapshot.version());
        shell.shell.run("window.activate-document", &[("path", &shell.cart().to_string_lossy())]);
        shell.shell.settle();
        let closed = change_at_start(path.clone(), ChangedText::Open(version));
        shell.open_answered_box(false, &[closed], vec![conflict_in(&path)]).expect("the box opens");

        // Act
        let (of_the_agent, of_a_person) = (shell.read(BOX), shell.open_rename());

        // Assert
        assert_eq!(files_in(&of_a_person, "drawnIn"), ["Cart.cs", "Vault7391.cs"], "{way:?}: {of_a_person}");
        assert_eq!(files_in(&of_the_agent, "drawnIn"), ["Cart.cs"], "{way:?}: {of_the_agent}");
        assert_eq!(files_in(&of_the_agent, "places"), ["Cart.cs"], "{way:?}: {of_the_agent}");
        assert_eq!(leaks_in_box(&shell), 0, "{way:?}: {of_the_agent}");
    }
}

/// Covers RENAME-034 and MCPOPTIONS-054, "Words that come from such a file are withheld elsewhere too": the box that a person has open in a file of a closed
/// folder shows the agent neither the path nor the name there, and no command of the agent changes that file.
#[test]
fn state_when_a_person_renames_in_a_closed_file_should_tell_the_agent_no_word_of_it() {
    let mut told_to_the_agent = Vec::new();
    for way in [Way::InGitsFolder, Way::InTheSettingsFolder, Way::InRustidesFolder] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        shell.open_as_a_person(&path).expect("the file opens");
        // Other states tell the agent which documents are open; the box must add nothing to that.
        let telling_without_the_box = states_that_leak(&shell);
        shell.run_for(false, RENAME, &[("path", &path.to_string_lossy())]);
        let old_name = text(&shell.open_rename(), "oldName").to_owned();
        let before = shell.now();
        let telling_with_the_box = states_that_leak(&shell);

        // Act
        let outcomes = [(SET_NAME, &[("name", "Hamper")][..]), (APPLY, &[])].map(|(id, arguments)| shell.run_for(true, id, arguments));
        if let Some((snapshot, ..)) = shell.service.rename_calls().last() {
            let change = change_at_start(path, ChangedText::Open(snapshot.version()));
            shell.answer_rename(RenameChanges::Renamed { files: vec![change], conflicts: Vec::new(), has_more_conflicts: false });
        }

        // Assert
        assert_eq!(old_name, "Vault7391", "{way:?}: a person has the box");
        assert_eq!(shell.now(), before, "{way:?}: {outcomes:?}");
        if telling_with_the_box != telling_without_the_box || leaks_in_box(&shell) + leaks_in(&[(String::new(), format!("{outcomes:?}"))]).len() > 0 {
            told_to_the_agent.push(way);
        }
    }
    assert_eq!(told_to_the_agent, []);
}

/// Covers RENAME-034, "What went wrong with a rename can name a file that the agent may not use": when a person's Enter fails for a closed file, the person
/// reads its name, and the agent reads it nowhere, the open box included, and the same sentence whatever the reason.
#[test]
fn apply_rename_when_that_of_a_person_fails_for_a_closed_file_should_not_name_it_to_the_agent() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        let read_by_the_agent = [Present::AnotherText, Present::Nothing].map(|present| {
            // Arrange
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            let path = shell.vault(way).expect("the file can be named");
            place(present, &path).expect("the file can be prepared");
            shell.open_answered_box(false, &[shell.shelf_change(), vault_change(path)], Vec::new()).expect("the box opens");
            let before = shell.now();

            // Act
            shell.apply_box(false);
            let is_told = shell.shell.wait_until(|own| text(&own.state("shell.status-bar"), "text").contains("Vault7391.cs"));

            // Assert
            assert!(is_told, "{way:?}, {present:?}: a person reads the name: {}", shell.shell.state("shell.status-bar"));
            assert_eq!(shell.now(), before, "{way:?}, {present:?}");
            assert_eq!(leaks_in(&shell.everything_read()), [], "{way:?}, {present:?}");
            text(&shell.read("shell.status-bar"), "text").to_owned()
        });
        assert_eq!(read_by_the_agent[0], read_by_the_agent[1], "{way:?}");
    }
}

/// Covers RENAME-003, RENAME-034 and MCPOPTIONS-054: the name of a library's symbol in a file of a closed folder, for which the box of a person closes, is
/// told to the person only.
#[test]
fn rename_when_the_box_of_a_person_closes_in_a_closed_file_should_tell_the_agent_no_word_of_it() {
    let mut told_to_the_agent = Vec::new();
    for way in [Way::InGitsFolder, Way::InTheSettingsFolder, Way::InRustidesFolder] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        shell.open_as_a_person(&path).expect("the file opens");
        shell.run_for(false, RENAME, &[("path", &path.to_string_lossy())]);

        // Act
        shell.service.answer_rename_places_with(0, Ok(RenamePlaces::NotRenamable(RenameObstacle::Library("Cellar7391".to_owned()))));
        shell.shell.settle();

        // Assert
        let told = shell.shell.state("shell.status-bar").to_string();
        assert!(told.contains("Cellar7391") && shell.open_rename().is_null(), "{way:?}: a person reads it: {told}");
        if !leaks_in(&[(String::new(), shell.read("shell.status-bar").to_string())]).is_empty() {
            told_to_the_agent.push(way);
        }
    }
    assert_eq!(told_to_the_agent, []);
}

/// Covers RENAME-016, RENAME-023 and RENAME-035: a conflict stops the Enter of an agent, with the place in its message and with every permission, whoever has
/// opened the box. The box stays, and the Enter of a person then renames in spite of it.
#[test]
fn apply_rename_when_the_name_is_taken_should_rename_for_a_person_only() {
    for (is_opened_by_the_agent, has_the_key) in [(true, false), (false, false), (false, true)] {
        // Arrange
        let shell = start_renaming(&PERMISSIONS.map(|permission| permission.name)).expect("the app starts");
        shell.open_answered_box(is_opened_by_the_agent, &[shell.shelf_change()], vec![conflict_in(&shell.shelf())]).expect("the box opens");
        let (before, names) = (shell.now(), shell.names_in_box());

        // Act
        let outcome = shell.apply_box(true);
        let (after, names_after) = (shell.now(), shell.names_in_box());
        // A rename that stopped asks for the places and the edits again (RENAME-032).
        shell.find_places_in(&[shell.shelf_change()]);
        shell.answer_box(&[shell.shelf_change()], vec![conflict_in(&shell.shelf())]);
        if has_the_key {
            shell.press("enter");
            shell.let_end();
        } else {
            shell.apply_box(false);
        }

        // Assert
        let case = format!("opened by the agent: {is_opened_by_the_agent}, by the key: {has_the_key}");
        let ending = shell.ending(outcome.as_ref());
        assert!(has_failed_with_a_reason(&ending), "{case}: {ending}");
        assert!(text(&ending, "message").contains(TAKEN) && text(&ending, "message").contains(SHELF_NAME), "{case}: {ending}");
        assert_eq!((after, names_after), (before, names), "{case}");
        assert!(shell.shell.wait_until(|_| shell.is_renamed() == (true, true)), "{case}: a person renames");
        assert_eq!(shell.open_rename(), Value::Null, "{case}");
    }
}

/// Covers RENAME-034, "The first two points come first, so that a conflict tells nothing about other files": without the permission, or with a file that the
/// agent may not use, the refusal says that and nothing of the conflict.
#[test]
fn apply_rename_when_more_than_a_conflict_is_in_the_way_should_not_tell_of_the_conflict() {
    for way in [None, Some(Way::Outside), Some(Way::InGitsFolder)] {
        // Arrange
        let shell = start_renaming(if way.is_some() { &[CLOSED_FILES] } else { &[] }).expect("the app starts");
        let other = way.map_or_else(|| shell.shelf_change(), |closed| vault_change(shell.vault(closed).expect("the file can be named")));
        shell.open_answered_box(true, &[other], vec![conflict_in(&shell.shelf())]).expect("the box opens");
        let before = shell.now();

        // Act
        let outcome = shell.apply_box(true);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        let message = text(&ending, "message");
        assert!(message.contains(if way.is_some() { "1 file " } else { CLOSED_FILES }), "{way:?}: {ending}");
        assert!(!message.contains(TAKEN) && !message.contains(SHELF_NAME), "{way:?}: {ending}");
        assert_eq!(shell.now(), before, "{way:?}");
    }
}

/// Has the Enter of the agent, in its own box or in that of a person, meet a conflict in a file that the agent may not use. Nothing changes, and the box, the
/// refusal and the status bar name no such file and are the same whatever is at its path. The Enter of a person then goes through.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn collide_in_closed_files(is_opened_by_the_agent: bool) {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InRustidesFolder, Way::InTheSettingsFolder] {
        let read_by_the_agent = EVERY_PRESENT.map(|present| {
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            let path = shell.vault(way).expect("the file can be named");
            place(present, &path).expect("the file can be prepared");
            shell.open_answered_box(is_opened_by_the_agent, &[], vec![conflict_in(&path)]).expect("the box opens");
            let (before, open) = (shell.now(), without_folders(&shell.read(BOX)));

            let outcome = shell.apply_box(true);

            let case = format!("{way:?}, {present:?}, opened by the agent: {is_opened_by_the_agent}");
            assert!(has_failed_with_a_reason(&shell.ending(outcome.as_ref())), "{case}: {outcome:?}");
            assert_eq!(shell.now(), before, "{case}");
            assert_eq!(leaks_in(&shell.everything_read()), [], "{case}");
            let read = [open, without_folders(&shell.read(BOX)), shell.read(OPERATIONS), shell.read("shell.status-bar")];
            // A rename that stopped asks for the places and the edits again (RENAME-032).
            shell.find_places_in(&[]);
            shell.answer_box(&[], vec![conflict_in(&path)]);
            shell.apply_box(false);
            assert!(shell.shell.wait_until(|_| shell.is_renamed().0), "{case}: a person renames");
            read
        });
        assert!(read_by_the_agent.iter().all(|own| *own == read_by_the_agent[0]), "{way:?}: {read_by_the_agent:?}");
    }
}

/// Covers RENAME-034: a conflict in a file that the agent may not use stops the Enter in its own box without telling where.
#[test]
fn apply_rename_when_the_box_of_the_agent_collides_in_a_closed_file_should_not_tell_it_where() {
    collide_in_closed_files(true);
}

/// Covers RENAME-034: a conflict in a file that the agent may not use stops its Enter in the box of a person without telling where.
#[test]
fn apply_rename_when_the_box_of_a_person_collides_in_a_closed_file_should_not_tell_the_agent_where() {
    collide_in_closed_files(false);
}

/// Covers RENAME-034, "naming up to 10 places inside the folders": of many conflicts the refusal names ten at the most, and none of those outside.
#[test]
fn apply_rename_when_there_are_many_conflicts_should_name_ten_at_the_most() {
    // Arrange
    let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
    let closed = shell.vault(Way::Outside).expect("the file can be named");
    fs::write(shell.solution_folder().join("Many.cs"), "x\n".repeat(200)).expect("the file can be written");
    let many = (0..200).map(|line| RenameConflict {
        path: if line % 2 == 0 { closed.clone() } else { shell.solution_folder().join("Many.cs") },
        range: Utf16Place::new(line * 2)..Utf16Place::new(line * 2 + 1),
    });
    shell.open_answered_box(true, &[], many.collect()).expect("the box opens");
    let before = shell.now();

    // Act
    let outcome = shell.apply_box(true);

    // Assert
    let ending = shell.ending(outcome.as_ref());
    let named_count = text(&ending, "message").matches("line ").count();
    assert!(has_failed_with_a_reason(&ending) && (1..=10).contains(&named_count), "{named_count}: {ending}");
    assert_eq!((shell.now(), leaks_in(&shell.everything_read())), (before, Vec::new()), "{ending}");
}

/// Covers RENAME-035: without an open rename the commands of the box fail for an agent and change nothing, also right after one was given up.
#[test]
fn commands_of_the_box_when_no_rename_is_open_should_fail_for_the_agent() {
    for was_open in [false, true] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        if was_open {
            shell.open_answered_box(true, &[shell.shelf_change()], Vec::new()).expect("the box opens");
            shell.run_for(true, CANCEL, &[]);
        }
        let before = shell.now();

        // Act
        let outcomes = [(SET_NAME, &[("name", "Hamper")][..]), (APPLY, &[]), (CANCEL, &[])].map(|(id, arguments)| shell.run_for(true, id, arguments));

        // Assert
        assert!(outcomes.iter().all(|outcome| text(&shell.ending(outcome.as_ref()), "message") == "No rename is open."), "{was_open}: {outcomes:?}");
        assert_eq!((shell.now(), shell.read(BOX)), (before, Value::Null), "{was_open}");
    }
}

/// Covers RENAME-032 and RENAME-034: an answer that calls an open document closed does not have the box of the agent write its file on disk.
#[test]
fn apply_rename_when_an_open_document_is_called_closed_should_not_write_its_file() {
    // Arrange
    let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
    shell.shell.run("file.open-file", &[("path", &shell.shelf().to_string_lossy())]);
    let is_open = shell.shell.wait_until(|_| shell.now().document(SHELF_NAME) == Some((SHELF, false)));
    shell.shell.run("window.activate-document", &[("path", &shell.cart().to_string_lossy())]);
    let on_disk = shell.now().on_disk;
    let others: [ChangedFile; 1] = [shell.shelf_change()];
    shell.open_answered_box(true, &others, Vec::new()).expect("the box opens");

    // Act
    let outcome = shell.apply_box(true);

    // Assert
    assert!(is_open);
    assert_eq!(shell.now().on_disk, on_disk, "{}", shell.ending(outcome.as_ref()));
}
