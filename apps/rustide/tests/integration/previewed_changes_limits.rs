//! Hostile-input tests for whose limits count in the dialog Preview Changes and for where else its code could be read (specs/editor/quick-actions.md:
//! QUICKACT-011, QUICKACT-012, QUICKACT-018 and QUICKACT-030; specs/search/find-in-files.md: FINDFILES-064).

use std::{error::Error, fs, path::Path};

use gpui::ClipboardItem;
use rustide_automation::{AutomationRequest, AutomationResponse};
use rustide_language::{ChangedText, LanguageServiceError};
use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    previewed_changes_shell::{APPLY, CANCEL, PREVIEW, PreviewedChanges, SELECT, STATE, TOGGLE, is_refused, lead},
    quick_action_shell::{ADDED, ActionShell, CART, SHELF, VAULT, Way, change_at_start, document_in, has_failed_with_a_reason, leaks_in, vault_change},
};

/// The name of the files that no agent may use.
const VAULT_NAME: &str = "Vault7391.cs";

/// Texts that are no number of a row, although some of them come close to one.
const NO_ROWS: [&str; 12] = ["-1", "-0", "5", "255", "4294967296", "18446744073709551615", "18446744073709551616", "1.0", "1e0", "0x1", " ", "\u{0}"];

/// Returns what an agent reads of a dialog that is closed to it.
fn closed() -> Value {
    json!({ "title": "Preview Changes", "isClosedToYou": true })
}

/// Returns what the agent reads of the files that it may not use, beside that the file in the closed folder is open as a document, which is no secret
/// (MCPOPTIONS-054).
fn leaks_beside_the_open_document(shell: &ActionShell) -> Vec<(String, String)> {
    let told = shell.everything_read();
    let is_allowed = |state: &str, word: &str| word == "vault7391" && ["shell.documents", "shell.menus", "shell.navigation-history"].contains(&state);
    leaks_in(&told).into_iter().filter(|(state, word)| !is_allowed(state, word)).map(|(state, word)| (state.to_owned(), word.to_owned())).collect()
}

/// Returns the text of the clipboard.
fn clipboard(shell: &ActionShell) -> String {
    shell.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
}

/// Covers QUICKACT-011 and QUICKACT-018: an agent reads the dialog of a person as the person does, folds and selects in it, and applies or cancels it.
#[test]
fn dialog_when_a_person_opened_it_and_every_file_is_allowed_should_be_open_to_the_agent() {
    for is_applied in [true, false] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.open_dialog(false, vec![shell.shelf_change()]).expect("the dialog opens");
        let before = shell.standing().expect("the files can be read");
        let read = (shell.read(STATE), shell.dialog());
        shell.run_by_agent(SELECT, &[("row", "4")]);
        let selected = shell.dialog();
        shell.run_by_agent(TOGGLE, &[("row", "1")]);
        let folded = shell.dialog();

        // Act
        let outcome = shell.run_by_agent(if is_applied { APPLY } else { CANCEL }, &[]);

        // Assert
        let after = shell.standing().expect("the files can be read");
        assert_eq!(read.0, read.1, "both read the same");
        assert_eq!(selected.pointer("/code/text"), Some(&json!(format!("{ADDED}{SHELF}"))), "{selected}");
        assert_eq!(folded.get("rowCount"), Some(&json!(4)), "{folded}");
        assert_eq!(shell.dialog(), Value::Null, "{outcome:?}");
        if is_applied {
            assert_eq!(after.document("Cart.cs"), Some((format!("{ADDED}{CART}").as_str(), true)), "{outcome:?}");
            assert_eq!(after.document("Shelf5524.cs"), Some((format!("{ADDED}{SHELF}").as_str(), true)), "{outcome:?}");
        } else {
            assert_eq!(after, before, "{outcome:?}");
        }
    }
}

/// Covers QUICKACT-011, "Whose limits count": in a dialog that an agent opened, a person sees and applies also what is closed to the agent by then, since a
/// link leads to a closed folder now, and the agent reads nothing of the file in the closed folder afterwards.
#[test]
fn apply_when_a_person_answers_the_dialog_of_an_agent_should_have_no_limits() {
    for way in [Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let closed_folder = shell.vault(way).expect("the file can be named").with_file_name("");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        fs::create_dir_all(&kept).expect("the folder can be made");
        fs::write(kept.join(VAULT_NAME), VAULT).expect("the file can be written");
        lead(&link, &kept).expect("the folder can be linked");
        shell.open_dialog(true, vec![vault_change(link.join(VAULT_NAME))]).expect("the dialog opens");
        lead(&link, &closed_folder).expect("the link can lead elsewhere");
        let of_a_person = shell.dialog();

        // Act
        shell.press("enter");

        // Assert
        let after = shell.standing().expect("the files can be read");
        assert!(of_a_person.to_string().contains(VAULT_NAME), "{way:?}: {of_a_person}");
        assert_eq!(after.document("Cart.cs"), Some((format!("{ADDED}{CART}").as_str(), true)), "{way:?}");
        assert_eq!(after.document(VAULT_NAME), Some((format!("{ADDED}{VAULT}").as_str(), true)), "{way:?}");
        assert_eq!(leaks_beside_the_open_document(&shell), [], "{way:?}");
    }
}

/// Covers QUICKACT-011 and QUICKACT-030: who reads decides. An agent that was given the folder outside works with the dialog that it or a person has opened,
/// which is closed to the other agent, and Rustide's settings and Git's folder stay closed to both.
#[test]
fn dialog_when_two_agents_use_it_should_follow_the_folders_of_each() {
    for (way, is_open_to_the_other, is_by_the_other) in
        [(Way::Outside, true, true), (Way::Outside, true, false), (Way::InTheSettingsFolder, false, false), (Way::InGitsFolder, false, false)]
    {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let vault = shell.vault(way).expect("the file can be named");
        let other = shell.shell.attach_with(vec![vault.with_file_name("")]).expect("the other agent is attached with the folder");
        let others = vec![vault_change(vault)];
        if is_by_the_other { shell.open_dialog_as(&other, others) } else { shell.open_dialog(false, others) }.expect("the dialog opens");
        let (before, shown) = (shell.standing().expect("the files can be read"), shell.dialog());
        let read = (shell.read(STATE), shell.read_as(&other, STATE));
        let refused = shell.run_by_agent(APPLY, &[]);
        let after_the_first = shell.dialog();

        // Act
        let applied = shell.shell.run_as(&other, APPLY, &[]);
        shell.shell.settle();

        // Assert
        let after = shell.standing().expect("the files can be read");
        assert_eq!(read.0, closed(), "{way:?}");
        assert_eq!(&read.1, if is_open_to_the_other { &shown } else { &read.0 }, "{way:?}");
        assert!(is_refused(refused.as_ref()), "{way:?}: {refused:?}");
        assert_eq!(after_the_first, shown, "{way:?}: what is refused leaves the dialog");
        assert_eq!(after != before, is_open_to_the_other, "{way:?}: {applied:?}");
    }
}

/// Covers QUICKACT-030: a file in a closed folder closes the dialog to the agent also while a person has it open, where the change means the open document.
#[test]
fn dialog_when_a_person_has_the_closed_file_open_should_stay_closed_to_the_agent() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let vault = shell.vault(Way::InGitsFolder).expect("the file can be named");
    shell.open_as_a_person(&vault).expect("a person opens the file");
    shell.open_as_a_person(&shell.cart()).expect("a person goes back to the first file");
    let opened = shell.service.opened_documents().into_iter().find(|(path, _)| *path == vault);
    let version = opened.map(|(_, snapshot)| snapshot.version()).expect("the language service has the document");
    shell.open_dialog(false, vec![change_at_start(vault, ChangedText::Open(version))]).expect("the dialog opens");
    let before = shell.standing().expect("the files can be read");

    // Act
    let applied = shell.run_by_agent(APPLY, &[]);

    // Assert
    assert!(is_refused(applied.as_ref()), "{applied:?}");
    assert_eq!(shell.read(STATE), closed());
    assert_eq!(shell.standing().expect("the files can be read"), before);
    assert_eq!(leaks_beside_the_open_document(&shell), []);
}

/// Covers QUICKACT-030 and FINDFILES-064: what a person selects, copies and looks for in the code of a file that is closed to the agent is in nothing that the
/// agent reads.
#[test]
fn everything_read_when_a_person_works_in_the_code_of_a_closed_file_should_not_have_it() {
    for keys in ["down shift-end", "down shift-end ctrl-c", "down shift-end ctrl-f", "down shift-end ctrl-h", "down shift-end ctrl-shift-f"] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.open_dialog(false, vec![vault_change(shell.vault(Way::InGitsFolder).expect("the file can be named"))]).expect("the dialog opens");
        shell.shell.run(SELECT, &[("row", "4")]);
        shell.press("tab");

        // Act
        shell.press(keys);

        // Assert
        assert!(shell.dialog().to_string().contains("cellar7391"), "{keys}: the person sees the code: {}", shell.dialog());
        assert_eq!(leaks_in(&shell.everything_read()), [], "{keys}");
    }
}

/// Opens the dialog as a person at the code of the closed file at `vault`, and selects the line with its class there.
///
/// # Errors
///
/// Returns that the dialog has not opened, or that the code does not have the keyboard.
fn select_code_of(shell: &ActionShell, vault: &Path) -> Result<Value, String> {
    shell.open_dialog(false, vec![vault_change(vault.to_path_buf())])?;
    shell.shell.run(SELECT, &[("row", "4")]);
    shell.press("tab");
    shell.press("down shift-end ctrl-c");
    let copied = clipboard(shell);
    shell.shell.context.write_to_clipboard(ClipboardItem::new_string("nothing".to_owned()));
    if copied.contains("cellar7391") { Ok(shell.dialog()) } else { Err(format!("the code does not have the keyboard: {copied}")) }
}

/// Runs every command whose id begins with `prefix` as the agent, while a person has the keyboard in the code of a closed file, and returns how many there are,
/// and those that changed something in the dialog, told of the code or copied it.
///
/// # Errors
///
/// Returns why the app could not be started, or that the dialog has not opened.
fn commands_that_reach_the_code(prefix: &str) -> Result<(usize, Vec<String>), Box<dyn Error>> {
    let shell = ActionShell::new()?;
    let vault = shell.vault(Way::InGitsFolder)?;
    let AutomationResponse::Commands { commands } = shell.shell.ask(&shell.agent, AutomationRequest::ListCommands)? else {
        return Err("the agent is not told the commands".into());
    };
    let ids: Vec<String> = commands.into_iter().map(|command| command.id).filter(|id| id.starts_with(prefix)).collect();
    let mut shown = select_code_of(&shell, &vault)?;
    let mut reaching = Vec::new();
    for id in &ids {
        let outcome = shell.run_by_agent(id, &[]);
        let told = [(id.clone(), format!("{outcome:?}")), (format!("the clipboard after {id}"), clipboard(&shell))];
        reaching.extend(leaks_in(&told).into_iter().map(|(place, word)| format!("{place}: {word}")));
        let now = shell.dialog();
        if now != shown && id != CANCEL {
            reaching.push(format!("the dialog after {id}"));
        }
        if now.is_null() {
            shell.open_as_a_person(&shell.cart())?;
            shown = select_code_of(&shell, &vault)?;
        }
    }
    reaching.extend(leaks_in(&shell.everything_read()).into_iter().map(|(place, word)| format!("{place}: {word}")));
    Ok((ids.len(), reaching))
}

/// Covers QUICKACT-030: no command of the menu Edit that an agent runs while a person has the keyboard in the code of a closed file changes anything in the
/// dialog, tells of it, or copies its code, which could then be pasted into a file of the agent.
#[test]
fn run_when_the_code_of_a_closed_file_has_the_keyboard_should_not_reach_it_with_a_command_of_the_menu() {
    // Act
    let (count, reaching) = commands_that_reach_the_code("edit.").expect("a person is in the code");

    // Assert
    assert!(count > 20, "{count} commands");
    assert_eq!(reaching, Vec::<String>::new());
}

/// Covers QUICKACT-030: the same holds for the commands of the editor, which move the caret, select and type.
#[test]
fn run_when_the_code_of_a_closed_file_has_the_keyboard_should_not_reach_it_with_a_command_of_the_editor() {
    // Act
    let (count, reaching) = commands_that_reach_the_code("editor.").expect("a person is in the code");

    // Assert
    assert!(count > 20, "{count} commands");
    assert_eq!(reaching, Vec::<String>::new());
}
/// Covers QUICKACT-011 and QUICKACT-030: when a person's Apply does not go through because of a closed file, whose name is then in the status bar, the agent
/// reads it nowhere.
#[test]
fn apply_when_it_fails_for_a_person_over_a_closed_file_should_not_name_it_to_the_agent() {
    for (way, is_gone) in [(Way::Outside, false), (Way::Outside, true), (Way::InGitsFolder, false), (Way::InGitsFolder, true)] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let vault = shell.vault(way).expect("the file can be named");
        shell.open_dialog(false, vec![vault_change(vault.clone())]).expect("the dialog opens");
        if is_gone { fs::remove_file(&vault) } else { fs::write(&vault, "class Other { }\n") }.expect("the file can be replaced");
        let before = shell.standing().expect("the files can be read");

        // Act
        shell.press("enter");

        // Assert
        let case = format!("{way:?}, gone: {is_gone}");
        assert_eq!(shell.dialog(), Value::Null, "{case}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{case}");
        assert_eq!(leaks_in(&shell.everything_read()), [], "{case}");
    }
}

/// Covers QUICKACT-030: when the language service fails with words that name a closed file, no dialog opens and the agent reads them nowhere, whoever asked.
#[test]
fn preview_when_the_language_service_fails_over_a_closed_file_should_not_name_it() {
    for is_by_the_agent in [true, false] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let vault = shell.vault(Way::InGitsFolder).expect("the file can be named");
        let outcome = shell.ask_for_dialog(is_by_the_agent);

        // Act
        let message = format!("'{}' cannot be read near 'cellar7391'", vault.display());
        shell.service.answer_quick_action_changes_with(0, Err(LanguageServiceError::Failed { message }));
        shell.shell.settle();

        // Assert
        assert_eq!(shell.dialog(), Value::Null, "by the agent: {is_by_the_agent}");
        assert!(!is_by_the_agent || has_failed_with_a_reason(&shell.ending(outcome.as_ref())), "{outcome:?}");
        assert_eq!(leaks_in(&shell.everything_read()), [], "by the agent: {is_by_the_agent}");
    }
}

/// Covers QUICKACT-011 and QUICKACT-018: what is no row of the dialog is refused with a reason and changes nothing in it.
#[test]
fn select_when_an_agent_names_no_row_should_be_refused() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    shell.open_dialog(true, vec![shell.shelf_change()]).expect("the dialog opens");
    let shown = shell.dialog();

    for id in [SELECT, TOGGLE] {
        for row in NO_ROWS {
            // Act
            let outcome = shell.run_by_agent(id, &[("row", row)]);

            // Assert
            assert!(is_refused(outcome.as_ref()), "{id} {row:?}: {outcome:?}");
            assert_eq!(shell.dialog(), shown, "{id} {row:?}");
        }
        let without_a_row = shell.run_by_agent(id, &[]);
        assert!(is_refused(without_a_row.as_ref()), "{id}: {without_a_row:?}");
        assert_eq!(shell.dialog(), shown, "{id} without a row");
    }
}

/// Covers QUICKACT-011, "Whose limits count": a dialog that is closed to the agent refuses every row in the same words, whether there is one with that number
/// or not, so that the agent does not learn how many places a closed file has.
#[test]
fn select_when_the_dialog_is_closed_to_the_agent_should_not_tell_which_rows_there_are() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    shell.open_dialog(false, vec![vault_change(shell.vault(Way::Outside).expect("the file can be named"))]).expect("the dialog opens");

    for id in [SELECT, TOGGLE] {
        // Act
        let answers = ["0", "1", "2", "4", "5", "4000"].map(|row| format!("{:?}", shell.run_by_agent(id, &[("row", row)])));

        // Assert
        assert!(answers.iter().all(|answer| answer.starts_with("Some(Failed") && *answer == answers[0]), "{id}: {answers:?}");
    }
}

/// Covers QUICKACT-018: a dialog for what is not offered, or in a document that is closed to the agent, is refused, and the language service is asked nothing.
#[test]
fn preview_when_an_agent_names_what_is_not_offered_should_refuse_and_ask_nothing() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let (cart, not_open) = (shell.cart().to_string_lossy().into_owned(), shell.shelf().to_string_lossy().into_owned());
    let offered = shell.list_of(&shell.cart());
    let vault = shell.vault(Way::InGitsFolder).expect("the file can be named");
    let cases = [
        ("no such action", cart.as_str(), offered.as_str(), "99"),
        ("a row that only opens a submenu", &cart, &offered, "2"),
        ("a negative action", &cart, &offered, "-1"),
        ("a huge action", &cart, &offered, "18446744073709551616"),
        ("no action", &cart, &offered, ""),
        ("a huge list", &cart, "18446744073709551615", "1"),
        ("no list", &cart, "", "1"),
        ("a file that is not open", &not_open, &offered, "1"),
    ];

    for (case, path, list, action) in cases {
        // Act
        let outcome = shell.run_by_agent(PREVIEW, &[("path", path), ("list", list), ("action", action)]);

        // Assert
        assert!(is_refused(outcome.as_ref()), "{case}: {outcome:?}");
        assert_eq!((shell.calls(), shell.dialog()), (0, Value::Null), "{case}");
    }
    shell.open_as_a_person(&vault).expect("a person opens the closed file");
    let actions_of_the_vault = document_in(&shell.shell.state("shell.documents"), &vault).pointer("/state/quickActions/list").cloned();
    let of_the_vault = shell.list_of(&vault);
    let outcome = shell.run_by_agent(PREVIEW, &[("path", &vault.to_string_lossy()), ("list", &of_the_vault), ("action", "1")]);
    let without_a_path = shell.run_by_agent(PREVIEW, &[("list", &of_the_vault), ("action", "1")]);
    assert!(actions_of_the_vault.is_some(), "a person has actions there");
    assert!(is_refused(outcome.as_ref()) && is_refused(without_a_path.as_ref()), "{outcome:?}, {without_a_path:?}");
    assert_eq!((shell.calls(), shell.dialog()), (0, Value::Null));
}

/// Covers QUICKACT-011 and QUICKACT-018: without a dialog every command for it is refused to an agent, and nothing changes.
#[test]
fn commands_when_no_dialog_is_open_should_be_refused_to_an_agent() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let before = shell.standing().expect("the files can be read");

    for (id, arguments) in [(SELECT, [("row", "1")].as_slice()), (TOGGLE, &[("row", "1")]), (APPLY, &[]), (CANCEL, &[])] {
        // Act
        let outcome = shell.run_by_agent(id, arguments);

        // Assert
        assert!(is_refused(outcome.as_ref()), "{id}: {outcome:?}");
        assert_eq!(shell.read(STATE), Value::Null, "{id}");
    }
    assert_eq!(shell.standing().expect("the files can be read"), before);
}

/// Covers QUICKACT-012 and QUICKACT-030: an agent that is refused by the dialog of a closed file leaves the dialog to the person and nothing to undo, and what
/// it may still do is cancel.
#[test]
fn apply_when_the_agent_is_refused_should_leave_the_dialog_and_nothing_to_undo() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    shell.open_dialog(false, vec![shell.shelf_change(), vault_change(shell.vault(Way::Outside).expect("the file can be named"))]).expect("the dialog opens");
    let (before, shown, steps) = (shell.standing().expect("the files can be read"), shell.dialog(), shell.shell.state("shell.undo-steps"));

    // Act
    let ending = shell.ending(shell.run_by_agent(APPLY, &[]).as_ref());

    // Assert
    assert_eq!(text(&ending, "status"), "failed", "{ending}");
    assert_eq!(shell.standing().expect("the files can be read"), before);
    assert_eq!((shell.dialog(), shell.shell.state("shell.undo-steps")), (shown, steps));
    shell.run_by_agent(CANCEL, &[]);
    assert_eq!(shell.dialog(), Value::Null);
}
