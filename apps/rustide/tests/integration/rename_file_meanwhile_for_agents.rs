//! Hostile-input tests for what happens while an agent waits for the rename of a type and its file (specs/editor/rename.md: RENAME-032, RENAME-034 and
//! RENAME-037; MCPOPTIONS-041 in specs/options/mcp-page.md): permissions go or come, and files appear, go or are named by a project.

use std::{
    fs::{self, OpenOptions},
    io::Write as _,
};

use rustide_automation::RunOutcome;
use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    quick_action_shell::{ActionShell, CART, OPERATIONS, has_failed_with_a_reason},
    rename_file_shell::{BOTH, CART_NAME, HAMPER_NAME, RenamesTypeFiles as _, named, project_with, start_with_a_project},
    rename_meanwhile_for_agents::{STEP_COUNTS, take_steps},
    rename_shell::{APPLY, CLOSED_FILES, Loss, MOVE_FILES, RENAME, RenameBox as _, Renames as _, SET_NAME, start_renaming},
};

/// The text of a file that another program makes.
const OTHER: &str = "class Other { }\n";

/// The path and the text of an open document, and whether it has unsaved changes.
type ShownDocument = (String, String, bool);

/// Something that comes in the way of renaming the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Obstacle {
    /// Another program makes a file of the new name.
    NewFile,
    /// Another program makes a folder of the new name.
    NewFolder,
    /// Another program deletes the file.
    Gone,
    /// The project gets an entry that names the file.
    Entry,
}

/// Every [`Obstacle`].
const OBSTACLES: [Obstacle; 4] = [Obstacle::NewFile, Obstacle::NewFolder, Obstacle::Gone, Obstacle::Entry];

/// Puts `obstacle` in the way.
///
/// # Panics
///
/// Panics when that is not possible, which makes the test fail.
#[expect(clippy::expect_used, reason = "a file that cannot be prepared must fail the test that needs it")]
fn put(shell: &ActionShell, obstacle: Obstacle) {
    let folder = shell.solution_folder();
    let done = match obstacle {
        Obstacle::NewFile => fs::write(folder.join(HAMPER_NAME), OTHER),
        Obstacle::NewFolder => fs::create_dir_all(folder.join(HAMPER_NAME)),
        Obstacle::Gone => fs::remove_file(shell.cart()),
        Obstacle::Entry => fs::write(folder.join("Shop.csproj"), project_with("<Compile Update=\"Cart.cs\"><Visible>false</Visible></Compile>")),
    };
    done.expect("the file can be prepared");
}

/// Returns the documents, and what is on disk of the class, the file beside it and the new name.
fn standing(shell: &ActionShell) -> (Vec<ShownDocument>, [Option<String>; 3]) {
    let shown = shell.shell.state("shell.documents");
    let documents = shown.get("documents").and_then(Value::as_array).into_iter().flatten().map(|document| {
        let own = document.pointer("/state/text").and_then(Value::as_str).unwrap_or_default().to_owned();
        (text(document, "path").to_owned(), own, document.get("isDirty") == Some(&json!(true)))
    });
    let files = [shell.cart(), shell.shelf(), shell.solution_folder().join(HAMPER_NAME)].map(|path| fs::read_to_string(path).ok());
    (documents.collect(), files)
}

/// Starts `edit.rename` with `renameFile` `true` as the agent, up to where the edits are asked for.
fn begin(shell: &ActionShell) -> Option<RunOutcome> {
    let path = shell.cart().to_string_lossy().into_owned();
    let outcome = shell.run_for_the_agent(RENAME, &[("path", &path), ("newName", "Hamper"), ("renameFile", "true")]);
    shell.find_type_in(&shell.cart(), &[shell.shelf_change()]);
    outcome
}

/// Covers RENAME-032 and RENAME-037, "At Enter all of this is checked again": what comes in the way while the rename of the agent waits for the edits stops it
/// as a whole. The closed file has no change, what is in the way stays, and the message names a file.
#[test]
fn rename_file_when_something_comes_in_the_way_before_the_answer_should_change_nothing() {
    for obstacle in OBSTACLES {
        // Arrange
        let (shell, _) = start_with_a_project(&BOTH, "").expect("the app starts");
        let outcome = begin(&shell);
        put(&shell, obstacle);
        let before = standing(&shell);

        // Act
        shell.answer_type_only(&shell.cart(), "Hamper", &[shell.shelf_change()]);
        shell.let_end();

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert_eq!(standing(&shell), before, "{obstacle:?}: {ending}");
        assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").contains(".cs"), "{obstacle:?}: {ending}");
    }
}

/// Covers RENAME-032 and RENAME-037: what comes in the way between the look, after which the box is on, and Enter stops the rename as a whole for the agent and
/// for a person. The box stays with the new name.
#[test]
fn rename_file_when_something_comes_in_the_way_before_enter_should_change_nothing() {
    for obstacle in OBSTACLES {
        for is_by_the_agent in [true, false] {
            // Arrange
            let (shell, _) = start_with_a_project(&BOTH, "").expect("the app starts");
            shell.open_type_box(is_by_the_agent, &shell.cart(), "Hamper", &[shell.shelf_change()]).expect("the box opens");
            let was_on = shell.file_box(false);
            put(&shell, obstacle);
            let (before, names) = (standing(&shell), shell.names_in_box());

            // Act
            let ending = shell.enter(is_by_the_agent);
            let is_told = if is_by_the_agent { text(&ending, "message").contains("Nothing was renamed") } else { shell.is_told("Nothing was renamed") };

            // Assert
            let case = format!("{obstacle:?}, by the agent: {is_by_the_agent}: {ending}, {}", shell.shell.state("shell.status-bar"));
            assert_eq!(was_on.get("isOn"), Some(&json!(true)), "{case}: {was_on}");
            assert_eq!((standing(&shell), shell.names_in_box()), (before, names), "{case}");
            assert!(is_told, "{case}");
        }
    }
}

/// Covers RENAME-037 and FILEOP-091: a project that names the file in an entry of its own keeps the file's name. The class alone is renamed, and `renameFile`
/// `true` is refused.
#[test]
fn rename_file_when_a_project_names_the_file_should_leave_it_alone_or_fail() {
    for more in [&[][..], &[("renameFile", "true")]] {
        // Arrange
        let (shell, project) = start_with_a_project(&BOTH, "<Compile Update=\"Cart.cs\" />").expect("the app starts");
        let (before, project_text) = (shell.untouched(), fs::read_to_string(&project).ok());

        // Act
        let ending = shell.rename_cart(true, more, &[]);

        // Assert
        if more.is_empty() {
            assert!(shell.is_renamed().0 && named(&shell.now(), CART_NAME) == Some(CART), "{ending}");
        } else {
            assert!(has_failed_with_a_reason(&ending), "{ending}");
            assert_eq!(shell.untouched(), before, "{ending}");
        }
        assert_eq!(fs::read_to_string(&project).ok(), project_text, "{ending}");
    }
}

/// Covers RENAME-037, "A new name never replaces a file, also not one that another program makes at that moment": a file that appears at the new path, whenever
/// that is, keeps its text. Then nothing is renamed, or everything was before it could appear.
#[test]
fn rename_file_when_another_program_makes_the_file_meanwhile_should_never_replace_it() {
    let mut stopped_count = 0;
    for step_count in STEP_COUNTS {
        // Arrange
        let shell = start_renaming(&BOTH).expect("the app starts");
        let before = shell.now();
        begin(&shell);
        shell.answer_type_only(&shell.cart(), "Hamper", &[shell.shelf_change()]);
        take_steps(&shell, step_count);

        // Act
        let new_path = shell.solution_folder().join(HAMPER_NAME);
        let is_made = OpenOptions::new().write(true).create_new(true).open(&new_path).and_then(|mut file| file.write_all(OTHER.as_bytes())).is_ok();
        shell.let_end();

        // Assert
        let (now, case) = (shell.now(), format!("after {step_count} steps, made: {is_made}: {}", shell.read(OPERATIONS)));
        if is_made {
            stopped_count += 1;
            assert_eq!(named(&now, HAMPER_NAME), Some(OTHER), "{case}");
            let own: Vec<_> = now.on_disk.into_iter().filter(|(path, _)| *path != new_path).collect();
            assert_eq!((now.documents, own), (before.documents, before.on_disk), "{case}");
        } else {
            assert!(shell.is_all_renamed(true), "{case}: {now:?}");
        }
    }
    assert!(stopped_count > 0, "the other program never came first");
}

/// Covers RENAME-034, "What counts is what holds when the answer is there": Rename and Move Files that is taken away or given while the agent waits, before
/// Enter or after it, decides.
#[test]
fn rename_file_when_the_permission_changes_meanwhile_should_follow_it() {
    for is_given in [false, true] {
        for has_a_box in [false, true] {
            // Arrange
            let shell = start_renaming(if is_given { &[CLOSED_FILES] } else { &BOTH }).expect("the app starts");
            let outcome = if has_a_box {
                shell.run_for(true, RENAME, &[("path", &shell.cart().to_string_lossy())]);
                shell.find_type_in(&shell.cart(), &[shell.shelf_change()]);
                shell.run_for(true, SET_NAME, &[("name", "Hamper")]);
                shell.run_for(true, APPLY, &[])
            } else {
                begin(&shell)
            };
            let before = shell.untouched();

            // Act
            if is_given {
                shell.allow(&[MOVE_FILES]);
            } else {
                shell.lose(Loss::MovePermission);
            }
            shell.answer_type_only(&shell.cart(), "Hamper", &[shell.shelf_change()]);
            shell.let_end();

            // Assert
            let ending = shell.ending(outcome.as_ref());
            let case = format!("given: {is_given}, with a box: {has_a_box}: {ending}");
            if is_given {
                assert!(shell.is_all_renamed(true), "{case}: {:?}", shell.now());
            } else {
                assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").contains(MOVE_FILES), "{case}");
                assert_eq!(shell.now(), before.0, "{case}");
                assert_eq!(shell.shell.state("shell.undo-steps"), before.1, "{case}");
            }
        }
    }
}

/// Has the agent lose what it was allowed, by `loss`, after various numbers of steps after the answer. The class, its file and the closed file have the change
/// in the end, or none of them has.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn lose_at_many_steps(loss: Loss) {
    let mut given_up_count = 0;
    for step_count in STEP_COUNTS {
        let shell = start_renaming(&BOTH).expect("the app starts");
        let before = shell.now();
        let outcome = begin(&shell);
        shell.answer_type_only(&shell.cart(), "Hamper", &[shell.shelf_change()]);
        take_steps(&shell, step_count);

        shell.lose(loss);
        shell.let_end();

        let case = format!("{loss:?} after {step_count} steps: {}", shell.ending_of(outcome.as_ref()));
        if !shell.is_all_renamed(true) {
            given_up_count += 1;
            assert_eq!(shell.now(), before, "{case}");
        }
    }
    assert!(given_up_count > 0, "{loss:?}: the rename was never given up");
}

/// Covers RENAME-032, RENAME-034 and RENAME-037: whenever Rename and Move Files is taken away, everything has the change or nothing has.
#[test]
fn rename_file_when_the_permission_goes_while_files_are_changed_should_change_all_or_none() {
    lose_at_many_steps(Loss::MovePermission);
}

/// Covers RENAME-034, RENAME-037 and MCPOPTIONS-041: whenever MCP is switched off, everything has the change or nothing has.
#[test]
fn rename_file_when_mcp_is_switched_off_while_files_are_changed_should_change_all_or_none() {
    lose_at_many_steps(Loss::Mcp);
}

/// Covers RENAME-034 and RENAME-037: whenever the connection of the agent ends, everything has the change or nothing has.
#[test]
fn rename_file_when_the_connection_ends_while_files_are_changed_should_change_all_or_none() {
    lose_at_many_steps(Loss::Connection);
}

/// Covers RENAME-035 and RENAME-037: when a person saves the document under another name while the agent waits, the rename is given up, and neither of the two
/// files gets the new name.
#[test]
fn rename_file_when_the_document_is_saved_elsewhere_meanwhile_should_change_nothing() {
    for is_answered_first in [false, true] {
        // Arrange
        let shell = start_renaming(&BOTH).expect("the app starts");
        let outcome = begin(&shell);
        if is_answered_first {
            shell.answer_type_only(&shell.cart(), "Hamper", &[shell.shelf_change()]);
        }
        let elsewhere = shell.solution_folder().join("Elsewhere.cs");
        let saved = shell.shell.run_only("file.save-as", &[("path", &elsewhere.to_string_lossy())]);

        // Act
        if !is_answered_first {
            shell.shell.wait_until(|_| elsewhere.is_file());
            shell.answer_type_only(&shell.cart(), "Hamper", &[shell.shelf_change()]);
        }
        shell.let_end();

        // Assert
        let (now, ending) = (shell.now(), shell.ending(outcome.as_ref()));
        let case = format!("answered first: {is_answered_first}: {ending}, {saved:?}, {now:?}");
        if is_answered_first && named(&now, HAMPER_NAME).is_some() {
            // The rename came first, and then all of it is done.
            assert!(shell.is_renamed().1 && named(&now, CART_NAME).is_none(), "{case}");
        } else {
            assert_eq!((named(&now, CART_NAME), named(&now, HAMPER_NAME)), (Some(CART), None), "{case}");
            assert!(!shell.is_renamed().1 && has_failed_with_a_reason(&ending), "{case}");
        }
    }
}
