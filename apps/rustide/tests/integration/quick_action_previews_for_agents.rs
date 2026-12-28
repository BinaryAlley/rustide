//! Hostile-input tests for the preview of a quick action that an agent reads (specs/editor/quick-actions.md: QUICKACT-010, QUICKACT-018, QUICKACT-026,
//! QUICKACT-027 and QUICKACT-030): it tells nothing of a file that the agent may not use, whoever opened the menu. The agent is attached to the desktop app
//! and may use the solution's folder only. The language service is played by the test.

use std::{fs, io, path::PathBuf};

use rustide_automation::RunOutcome;
use rustide_language::{ChangedFile, ChangedText, LanguageServiceError, QuickActionChanges};
use rustide_testkit::link_folder;
use serde_json::{Value, json};

use crate::{
    mcp_shell::{McpShell, text},
    quick_action_shell::{ADDED, ActionShell, CART, SHELF, VAULT, WAYS, Way, change_at_start, document_in, has_failed_with_a_reason, leaks_in, vault_change},
    workbench::open_solution_in,
};

/// The name of the files that no agent may use.
const VAULT_NAME: &str = "Vault7391.cs";

/// Returns the names of the files that `preview` has.
fn names_in(preview: &Value) -> Vec<String> {
    let files = preview.get("files").and_then(Value::as_array).into_iter().flatten();
    files.map(|file| PathBuf::from(text(file, "path")).file_name().unwrap_or_default().to_string_lossy().into_owned()).collect()
}

/// Returns what the agent reads of the quick actions of `Cart.cs` and in the status bar.
fn told_of_the_actions(shell: &ActionShell) -> (Value, Value) {
    let document = document_in(&shell.read("shell.documents"), &shell.cart());
    (document.pointer("/state/quickActions").cloned().unwrap_or_default(), shell.read("shell.status-bar").get("text").cloned().unwrap_or_default())
}

/// Covers QUICKACT-010, QUICKACT-012 and QUICKACT-018: an agent opens the menu, reads what its selected row would change, file by file, and applies that.
#[test]
fn preview_when_the_agent_may_use_every_file_should_be_read_and_applied() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let before = shell.standing().expect("the files can be read");
    shell.rest_on_the_first_row(true).expect("the changes are asked for");

    // Act
    shell.answer(0, vec![shell.shelf_change(), shell.cart_change(0)]);

    // Assert
    let (read, of_a_person) = (shell.preview_for(Some(&shell.agent)), shell.preview_for(None));
    let shown = shell.standing().expect("the files can be read");
    let outcome = shell.apply_first();
    if shell.calls() > 1 {
        shell.answer(1, vec![shell.shelf_change(), shell.cart_change(1)]);
    }
    let after = shell.standing().expect("the files can be read");
    assert_eq!(read.get("action"), Some(&json!(1)), "{read}");
    assert_eq!(names_in(&read), ["Cart.cs", "Shelf5524.cs"], "the active file is the first: {read}");
    assert_eq!(read.pointer("/files/1/lines/0"), Some(&json!({ "change": "added", "text": "// New." })), "{read}");
    assert_eq!(read.pointer("/files/1/lines/1/text"), Some(&json!("class Shelf5524 { }")), "{read}");
    assert_eq!((read.get("omittedLineCount"), &read), (Some(&json!(0)), &of_a_person));
    assert_eq!(shown, before, "a preview changes and opens nothing");
    assert_eq!(text(&shell.ending(outcome.as_ref()), "status"), "finished", "{outcome:?}");
    assert_eq!(after.document("Cart.cs"), Some((format!("{ADDED}{CART}").as_str(), true)));
    assert_eq!(after.document("Shelf5524.cs"), Some((format!("{ADDED}{SHELF}").as_str(), true)));
}

/// Covers QUICKACT-018 and QUICKACT-030: a change of a file that the agent may not use has no preview for the agent, however the file is named, whether it is
/// alone or among others, and whoever opened the menu. No state names the file or shows its text.
#[test]
fn preview_when_it_has_a_file_closed_to_the_agent_should_tell_the_agent_nothing_of_it() {
    for way in WAYS {
        for is_by_the_agent in [false, true] {
            // Arrange
            let shell = ActionShell::new().expect("the app starts");
            let closed = vault_change(shell.vault(way).expect("the file can be named"));
            let before = shell.standing().expect("the files can be read");
            shell.rest_on_the_first_row(is_by_the_agent).expect("the changes are asked for");
            // Among others when the agent opened the menu, alone when a person did; the next test has the other two.
            let files = if is_by_the_agent { vec![shell.cart_change(0), closed, shell.shelf_change()] } else { vec![closed] };

            // Act
            shell.answer(0, files);

            // Assert
            let told = shell.everything_read();
            assert!(told.iter().any(|(_, value)| value.contains("class Cart { }")), "{way:?}: the agent reads the states");
            assert_eq!(leaks_in(&told), Vec::<(&str, &str)>::new(), "{way:?}, by the agent: {is_by_the_agent}");
            assert_eq!(shell.preview_for(Some(&shell.agent)), Value::Null, "{way:?}, by the agent: {is_by_the_agent}");
            assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}, by the agent: {is_by_the_agent}");
        }
    }
}

/// Covers QUICKACT-010 and QUICKACT-030: a person sees the preview with every file, while an agent reads nothing of it.
#[test]
fn preview_when_a_person_opened_it_should_have_the_closed_file_for_the_person_only() {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InRustidesFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let closed = vault_change(shell.vault(way).expect("the file can be named"));
        shell.rest_on_the_first_row(false).expect("the changes are asked for");

        // Act
        shell.answer(0, vec![shell.cart_change(0), shell.shelf_change(), closed]);

        // Assert
        let of_a_person = shell.preview_for(None);
        assert!(names_in(&of_a_person).contains(&VAULT_NAME.to_owned()), "{way:?}: {of_a_person}");
        assert!(of_a_person.to_string().contains("cellar7391"), "{way:?}: {of_a_person}");
        assert_eq!(shell.preview_for(Some(&shell.agent)), Value::Null, "{way:?}");
        assert_eq!(leaks_in(&shell.everything_read()), Vec::<(&str, &str)>::new(), "{way:?}");
    }
}

/// Covers QUICKACT-030: what an agent reads of the actions and in the status bar is the same whether the closed file has the text that the answer is for, has
/// another one or is not there.
#[test]
fn preview_when_it_has_a_file_closed_to_the_agent_should_not_tell_whether_it_is_there() {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InTheSettingsFolder] {
        for is_by_the_agent in [false, true] {
            // Arrange
            let told_after = |prepare: &dyn Fn(PathBuf) -> io::Result<ChangedFile>| {
                let shell = ActionShell::new().expect("the app starts");
                let change = prepare(shell.vault(way).expect("the file can be named")).expect("the file can be prepared");
                shell.rest_on_the_first_row(is_by_the_agent).expect("the changes are asked for");
                shell.answer(0, vec![shell.cart_change(0), change]);
                assert_eq!(leaks_in(&shell.everything_read()), Vec::<(&str, &str)>::new(), "{way:?}, by the agent: {is_by_the_agent}");
                told_of_the_actions(&shell)
            };

            // Act
            let fitting = told_after(&|path| Ok(vault_change(path)));
            let changed = told_after(&|path| fs::write(&path, "class Other { }\n").map(|()| vault_change(path)));
            let missing = told_after(&|path| fs::remove_file(&path).map(|()| vault_change(path)));

            // Assert
            assert!(fitting.0.get("actions").is_some(), "{way:?}: the agent reads the actions: {fitting:?}");
            assert_eq!(changed, fitting, "{way:?}, by the agent: {is_by_the_agent}: the file has another text");
            assert_eq!(missing, fitting, "{way:?}, by the agent: {is_by_the_agent}: the file is not there");
        }
    }
}

/// Covers QUICKACT-030: a file outside the agent's folders keeps the preview from the agent also while a person has it open, where the answer means the open
/// document.
#[test]
fn preview_when_a_person_has_the_closed_file_open_should_stay_closed_to_the_agent() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        shell.open_as_a_person(&path).expect("a person opens the file");
        shell.open_as_a_person(&shell.cart()).expect("a person goes back to the first file");
        let opened = shell.service.opened_documents().into_iter().find(|(opened, _)| *opened == path);
        let version = opened.map(|(_, snapshot)| snapshot.version()).expect("the language service has the document");
        shell.rest_on_the_first_row(false).expect("the changes are asked for");

        // Act
        shell.answer(0, vec![shell.cart_change(0), change_at_start(path, ChangedText::Open(version))]);

        // Assert
        let of_a_person = shell.preview_for(None);
        assert!(names_in(&of_a_person).contains(&VAULT_NAME.to_owned()), "{way:?}: {of_a_person}");
        assert_eq!(shell.preview_for(Some(&shell.agent)), Value::Null, "{way:?}");
    }
}
/// Covers QUICKACT-030: who reads decides. An agent that was given the folder outside reads the preview, one without it does not, and Rustide's settings stay
/// closed to both.
#[test]
fn preview_when_two_agents_read_it_should_follow_the_folders_of_each() {
    for (way, is_open_to_the_other) in [(Way::Outside, true), (Way::InTheSettingsFolder, false), (Way::InGitsFolder, false)] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        let other = shell.shell.attach_with(vec![path.with_file_name("")]).expect("the other agent is attached with the folder");
        shell.rest_on_the_first_row(false).expect("the changes are asked for");

        // Act
        shell.answer(0, vec![shell.cart_change(0), vault_change(path)]);

        // Assert
        let read = shell.preview_for(Some(&other));
        assert_eq!(names_in(&read).contains(&VAULT_NAME.to_owned()), is_open_to_the_other, "{way:?}: {read}");
        assert_eq!(read.is_null(), !is_open_to_the_other, "{way:?}: {read}");
        assert_eq!(shell.preview_for(Some(&shell.agent)), Value::Null, "{way:?}");
    }
}

/// Covers QUICKACT-026 and QUICKACT-030: an agent that applies the row whose preview a person has open does not come by the changes that the person got.
#[test]
fn apply_when_a_person_has_the_preview_open_should_keep_the_limits_of_the_agent() {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        let before = shell.standing().expect("the files can be read");
        shell.rest_on_the_first_row(false).expect("the changes are asked for");
        shell.answer(0, vec![shell.cart_change(0), vault_change(path.clone())]);

        // Act
        let outcome = shell.apply_first();
        if shell.calls() > 1 {
            shell.answer(1, vec![shell.cart_change(1), vault_change(path)]);
        }

        // Assert
        let (ending, told) = (shell.ending(outcome.as_ref()), shell.everything_read());
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
        assert_eq!(leaks_in(&told), Vec::<(&str, &str)>::new(), "{way:?}: {ending}");
        assert_eq!(leaks_in(&[("answer".to_owned(), format!("{outcome:?}"))]), Vec::<(&str, &str)>::new(), "{way:?}");
    }
}

/// Covers QUICKACT-010, QUICKACT-026 and QUICKACT-030: an answer that comes after the menu has closed, or after another row was selected, shows nothing to
/// anybody and tells the agent nothing.
#[test]
fn preview_when_the_answer_is_late_should_not_show() {
    for keys in ["escape", "down"] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let closed = vault_change(shell.vault(Way::Outside).expect("the file can be named"));
        shell.rest_on_the_first_row(false).expect("the changes are asked for");
        shell.press(keys);

        // Act
        shell.answer(0, vec![shell.cart_change(0), closed]);

        // Assert
        assert!(shell.service.is_quick_action_changes_cancelled(0), "keys: {keys}");
        assert_eq!((shell.preview_for(None), shell.preview_for(Some(&shell.agent))), (Value::Null, Value::Null), "keys: {keys}");
        assert_eq!(leaks_in(&shell.everything_read()), Vec::<(&str, &str)>::new(), "keys: {keys}");
    }
}

/// Covers QUICKACT-030 and MCPOPTIONS-059: when a person opens another solution, before the answer or after it, the agent reads nothing of a file of the old
/// one any more.
#[test]
fn preview_when_a_person_opened_another_solution_should_tell_nothing_of_the_old_one() {
    for is_answered_before in [true, false] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let next = tempfile::tempdir().expect("a folder can be made");
        let welcome = next.path().join("Welcome.txt");
        fs::write(&welcome, "welcome\n").expect("the file can be written");
        shell.rest_on_the_first_row(false).expect("the changes are asked for");
        if is_answered_before {
            shell.answer(0, vec![shell.cart_change(0), shell.shelf_change()]);
        }
        let read_at_first = shell.preview_for(Some(&shell.agent));

        // Act
        open_solution_in(&shell.shell.context, &shell.shell.workbench, next.path()).expect("the other solution opens");
        let is_allowed =
            |own: &McpShell| matches!(own.run_as(&shell.agent, "file.open-file", &[("path", &welcome.to_string_lossy())]), Some(RunOutcome::Completed { .. }));
        let has_changed = shell.shell.wait_until(is_allowed);
        let mut has_gone_on = false;
        if !is_answered_before {
            shell.answer(0, vec![shell.cart_change(0), shell.shelf_change()]);
            // The person goes on in the file of the old solution, which is outside now.
            shell.open_as_a_person(&shell.cart()).expect("a person opens the old file");
            let call = shell.calls();
            shell.rest_on_the_first_row(false).expect("the changes are asked for");
            shell.answer(call, vec![shell.cart_change(call), shell.shelf_change()]);
            has_gone_on = names_in(&shell.preview_for(None)).contains(&"Shelf5524.cs".to_owned());
        }

        // Assert
        let naming: Vec<String> =
            shell.everything_read().into_iter().filter(|(_, value)| value.to_lowercase().contains("shelf5524")).map(|(state, _)| state).collect();
        assert_eq!(read_at_first.is_null(), !is_answered_before, "{read_at_first}");
        assert!(has_changed, "the agent may use the folder of the other solution");
        assert_eq!(has_gone_on, !is_answered_before, "the person reads the preview in the old file");
        assert_eq!(naming, Vec::<String>::new(), "answered before: {is_answered_before}");
    }
}

/// Covers QUICKACT-030, "links resolved first": a preview that was read through a link which led out of the agent's folder stays closed to the agent when the
/// link leads inside afterwards, because it shows the text of the file outside.
#[test]
fn preview_when_its_link_leads_inside_afterwards_should_stay_closed_to_the_agent() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let through_the_link = shell.vault(Way::ThroughALink).expect("the file can be named");
    let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
    fs::create_dir_all(&kept).expect("the folder can be made");
    fs::write(kept.join(VAULT_NAME), "class Open { }\n").expect("the file can be written");
    shell.rest_on_the_first_row(false).expect("the changes are asked for");
    shell.answer(0, vec![shell.cart_change(0), vault_change(through_the_link)]);
    let of_a_person = shell.preview_for(None);

    // Act
    fs::remove_dir(&link).or_else(|_| fs::remove_file(&link)).expect("the link can be removed");
    link_folder(&kept, &link).expect("the link can lead elsewhere");
    shell.shell.settle();

    // Assert
    assert!(of_a_person.to_string().contains(VAULT.trim_end()), "{of_a_person}");
    assert_eq!(shell.preview_for(Some(&shell.agent)), Value::Null);
}

/// Covers QUICKACT-030, "links resolved first": a link that led to a file inside when the changes were asked for, and leads out when the answer comes, gives
/// the agent no preview.
#[test]
fn preview_when_its_link_leads_outside_meanwhile_should_be_closed_to_the_agent() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let target = shell.vault(way).expect("the file can be named").with_file_name("");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        fs::create_dir_all(&kept).expect("the folder can be made");
        fs::write(kept.join(VAULT_NAME), VAULT).expect("the file can be written");
        link_folder(&kept, &link).expect("the folder can be linked");
        shell.rest_on_the_first_row(true).expect("the changes are asked for");
        fs::remove_dir(&link).or_else(|_| fs::remove_file(&link)).expect("the link can be removed");
        link_folder(&target, &link).expect("the link can lead elsewhere");

        // Act
        shell.answer(0, vec![shell.cart_change(0), vault_change(link.join(VAULT_NAME))]);

        // Assert
        assert!(!shell.preview_for(None).is_null(), "{way:?}: a person sees it");
        assert_eq!(shell.preview_for(Some(&shell.agent)), Value::Null, "{way:?}");
        assert_eq!(leaks_in(&shell.everything_read()), Vec::<(&str, &str)>::new(), "{way:?}");
    }
}
/// Covers QUICKACT-030, "The answer names no such file": when the language service fails with words that name a closed file, neither the preview nor what the
/// agent applies tells them to the agent.
#[test]
fn answer_when_the_language_service_fails_over_a_closed_file_should_not_name_it() {
    for (way, is_applied) in [(Way::Outside, false), (Way::InGitsFolder, false), (Way::Outside, true), (Way::InGitsFolder, true)] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        let outcome = if is_applied {
            shell.apply_first()
        } else {
            shell.rest_on_the_first_row(true).expect("the changes are asked for");
            None
        };

        // Act
        let message = format!("'{}' cannot be read near 'cellar7391'", path.display());
        shell.service.answer_quick_action_changes_with(0, Err(LanguageServiceError::Failed { message }));
        shell.shell.settle();

        // Assert
        assert_eq!(leaks_in(&shell.everything_read()), Vec::<(&str, &str)>::new(), "{way:?}, applied: {is_applied}: {outcome:?}");
        assert!(!is_applied || has_failed_with_a_reason(&shell.ending(outcome.as_ref())), "{way:?}: {outcome:?}");
    }
}

/// Covers QUICKACT-010 and QUICKACT-027: an action that is not possible has no preview, and the agent reads why, whoever opened the menu.
#[test]
fn preview_when_the_action_changes_nothing_should_tell_the_agent_so() {
    for is_by_the_agent in [false, true] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.rest_on_the_first_row(is_by_the_agent).expect("the changes are asked for");

        // Act
        shell.answer_with(0, QuickActionChanges::Nothing);

        // Assert
        let (actions, _) = told_of_the_actions(&shell);
        let reason = actions.pointer("/actions/0/notPossible").and_then(Value::as_str).unwrap_or_default();
        assert!(!reason.is_empty(), "by the agent: {is_by_the_agent}: {actions}");
        assert_eq!(shell.preview_for(Some(&shell.agent)), Value::Null, "by the agent: {is_by_the_agent}");
    }
}
