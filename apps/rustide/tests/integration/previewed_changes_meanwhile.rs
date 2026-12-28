//! Hostile-input tests for what happens while the dialog Preview Changes waits or is open (specs/editor/quick-actions.md: QUICKACT-011, QUICKACT-012,
//! QUICKACT-028 and QUICKACT-030; specs/options/mcp-page.md: MCPOPTIONS-041 and MCPOPTIONS-059): agents lose what they were allowed, files and links change,
//! and a second dialog is asked for.

use std::{fs, path::Path, thread, time::Duration};

use rustide_automation::RunOutcome;
use rustide_language::ChangedFile;
use serde_json::{Value, json};

use crate::{
    mcp_shell::{McpShell, text},
    previewed_changes_shell::{APPLY, CANCEL, End, PREVIEW, PreviewedChanges, REFUSAL, SELECT, STATE, is_refused, is_refused_to_a_person, lead},
    quick_action_shell::{ADDED, ActionShell, CART, SHELF, Way, leaks_in, vault_change},
    workbench::open_solution_in,
};

/// More steps than any change needs until its files are open.
const MANY_STEPS: usize = 20_000;

/// The name of a file that is reached through a link.
const LINKED: &str = "Crate6120.cs";

/// Returns whether the file beside the active one is open and not changed.
fn is_shelf_open_and_unchanged(shell: &ActionShell) -> bool {
    let documents = shell.shell.state("shell.documents");
    let all = documents.get("documents").and_then(Value::as_array).into_iter().flatten();
    all.into_iter().any(|document| text(document, "path").ends_with("Shelf5524.cs") && document.get("isDirty") != Some(&json!(true)))
}

/// Opens another solution as a person, and returns whether the agent may use its folder then.
fn open_another_solution(shell: &ActionShell, folder: &Path) -> bool {
    let welcome = folder.join("Welcome.txt");
    if fs::write(&welcome, "welcome\n").is_err() || open_solution_in(&shell.shell.context, &shell.shell.workbench, folder).is_err() {
        return false;
    }
    let is_allowed =
        |own: &McpShell| matches!(own.run_as(&shell.agent, "file.open-file", &[("path", &welcome.to_string_lossy())]), Some(RunOutcome::Completed { .. }));
    shell.shell.wait_until(is_allowed)
}

/// Covers QUICKACT-011, QUICKACT-030 and MCPOPTIONS-041: a dialog that an agent has asked for does not open when the agent is gone before the changes are
/// there.
#[test]
fn preview_when_the_agent_is_gone_before_the_answer_should_open_no_dialog() {
    let mut opened = Vec::new();
    for end in [End::SwitchedOff, End::Disconnected] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let before = shell.standing().expect("the files can be read");
        let outcome = shell.ask_for_dialog(true);
        let has_ended = shell.end(end);

        // Act
        shell.answer(0, vec![shell.cart_change(0), shell.shelf_change()]);

        // Assert
        let ending = shell.ending_for_a_person(outcome.as_ref());
        assert!(has_ended && matches!(outcome, Some(RunOutcome::Started { .. })), "{end:?}: {outcome:?}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{end:?}");
        if !shell.dialog().is_null() || text(&ending, "status") == "finished" {
            opened.push((end, ending));
        }
    }
    assert_eq!(opened, [], "the dialog has opened after the agent had gone");
}

/// Covers QUICKACT-011: a dialog that a person has asked for opens whatever happens to agents meanwhile.
#[test]
fn preview_when_a_person_waits_and_agents_are_gone_should_open_the_dialog() {
    for end in [End::SwitchedOff, End::Disconnected] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.ask_for_dialog(false);
        let has_ended = shell.end(end);

        // Act
        shell.answer(0, vec![shell.cart_change(0), shell.shelf_change()]);

        // Assert
        assert!(has_ended, "{end:?}");
        assert_eq!(shell.dialog().get("rowCount"), Some(&json!(5)), "{end:?}: {}", shell.dialog());
    }
}

/// Covers QUICKACT-011: the dialog that an agent has opened stays when the agent is gone, and a person applies it.
#[test]
fn apply_when_the_agent_that_opened_the_dialog_is_gone_should_work_for_a_person() {
    for end in [End::SwitchedOff, End::Disconnected] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.open_dialog(true, vec![shell.shelf_change()]).expect("the dialog opens");
        let shown = shell.dialog();
        let has_ended = shell.end(end);
        let shown_afterwards = shell.dialog();

        // Act
        let outcome = shell.shell.run(APPLY, &[]);
        shell.shell.settle();

        // Assert
        let after = shell.standing().expect("the files can be read");
        assert!(has_ended, "{end:?}");
        assert_eq!(shown_afterwards, shown, "{end:?}: the dialog stays");
        assert_eq!(after.document("Cart.cs"), Some((format!("{ADDED}{CART}").as_str(), true)), "{end:?}: {outcome:?}");
        assert_eq!(after.document("Shelf5524.cs"), Some((format!("{ADDED}{SHELF}").as_str(), true)), "{end:?}: {outcome:?}");
    }
}

/// Covers QUICKACT-030 and MCPOPTIONS-041: when the agent that applies is gone while the files are opened for the change, nothing is changed and nothing stays
/// open, whoever opened the dialog.
#[test]
fn apply_when_the_connection_ends_while_the_files_are_opened_should_change_nothing() {
    for is_by_the_agent in [true, false] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.open_dialog(is_by_the_agent, vec![shell.shelf_change()]).expect("the dialog opens");
        let before = shell.standing().expect("the files can be read");
        let executor = shell.shell.context.executor();
        let answer = McpShell::send_only(&shell.agent, APPLY);
        let is_being_made_ready = (0..MANY_STEPS).any(|_| {
            if !executor.tick() {
                thread::park_timeout(Duration::from_millis(1));
            }
            is_shelf_open_and_unchanged(&shell)
        });

        // Act
        let has_ended = shell.end(End::Disconnected);
        shell.shell.settle();

        // Assert
        drop(answer);
        assert!(is_being_made_ready && has_ended, "by the agent: {is_by_the_agent}: the connection ends while the file is open and unchanged");
        assert_eq!(shell.standing().expect("the files can be read"), before, "by the agent: {is_by_the_agent}");
    }
}

/// Covers QUICKACT-011, "An agent and a closed file", QUICKACT-030 and MCPOPTIONS-059: when a person opens another solution, the files of the old one are
/// closed to the agent. A dialog that it waits for does not open any more, and one that is open is closed to it.
#[test]
fn dialog_when_a_person_opened_another_solution_should_be_closed_to_the_agent() {
    for is_open_before in [true, false] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let next = tempfile::tempdir().expect("a folder can be made");
        let asked = if is_open_before {
            shell.open_dialog(true, vec![shell.shelf_change()]).expect("the dialog opens");
            None
        } else {
            shell.ask_for_dialog(true)
        };
        let has_changed = open_another_solution(&shell, next.path());

        // Act
        if !is_open_before {
            shell.answer(0, vec![shell.cart_change(0), shell.shelf_change()]);
        }
        let (read, of_a_person) = (shell.everything_read(), shell.dialog());
        let ending = shell.ending_for_a_person(asked.as_ref());
        let before = shell.standing().expect("the files can be read");
        let applied = shell.run_by_agent(APPLY, &[]);

        // Assert
        let naming: Vec<&String> = read.iter().filter(|(_, value)| value.to_lowercase().contains("shelf5524")).map(|(state, _)| state).collect();
        assert!(has_changed, "the agent may use the folder of the other solution");
        assert_eq!(naming, Vec::<&String>::new(), "open before: {is_open_before}");
        assert_eq!(of_a_person.is_null(), !is_open_before, "{ending}");
        assert!(is_open_before || text(&ending, "status") == "failed", "{ending}");
        assert_ne!(text(&shell.ending(applied.as_ref()), "status"), "finished", "open before: {is_open_before}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "open before: {is_open_before}: {applied:?}");
    }
}

/// Covers QUICKACT-030, "links resolved first": a file of the dialog whose link leads to a closed folder by the time of Apply is not opened or changed for the
/// agent, although it has the very text that the change is for.
#[test]
fn apply_when_a_link_leads_to_a_closed_folder_meanwhile_should_change_nothing() {
    for (way, is_by_the_agent) in
        [(None, true), (Some(Way::Outside), true), (Some(Way::Outside), false), (Some(Way::InGitsFolder), true), (Some(Way::InTheSettingsFolder), false)]
    {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        // Without a way the link stays as it is, which shows that nothing else keeps the agent from the file.
        let target = way.map_or_else(|| kept.clone(), |closed| shell.vault(closed).expect("the file can be named").with_file_name(""));
        fs::create_dir_all(&kept).expect("the folder can be made");
        for folder in [&kept, &target] {
            fs::write(folder.join(LINKED), SHELF).expect("the file can be written");
        }
        lead(&link, &kept).expect("the folder can be linked");
        shell.open_dialog(is_by_the_agent, vec![ChangedFile { path: link.join(LINKED), ..shell.shelf_change() }]).expect("the dialog opens");
        let read_at_first = shell.read(STATE);
        let before = shell.standing().expect("the files can be read");
        lead(&link, &target).expect("the link can lead elsewhere");

        // Act
        let ending = shell.ending(shell.run_by_agent(APPLY, &[]).as_ref());

        // Assert
        let case = format!("{way:?}, by the agent: {is_by_the_agent}");
        assert!(read_at_first.get("rows").is_some(), "{case}: the agent may read it at first: {read_at_first}");
        assert_eq!(text(&ending, "status"), if way.is_some() { "failed" } else { "finished" }, "{case}: {ending}");
        assert_eq!(shell.standing().expect("the files can be read") == before, way.is_some(), "{case}");
        assert_eq!(leaks_in(&[("ending".to_owned(), ending.to_string())]), [], "{case}");
    }
}

/// Covers QUICKACT-011, "An agent and a closed file": the limits count when the changes are there, not when the agent asked. A link that leads to a closed
/// folder by then opens no dialog, and one that has come to lead inside opens it for the agent too.
/// It fails on purpose until an agent is refused the dialog as the decision of 2026-12-28 has it.
#[test]
fn preview_when_a_link_leads_elsewhere_before_the_answer_should_follow_it() {
    for (way, leads_out) in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder].into_iter().flat_map(|way| [(way, false), (way, true)]) {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let closed_folder = shell.vault(way).expect("the file can be named").with_file_name("");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        fs::create_dir_all(&kept).expect("the folder can be made");
        for folder in [&kept, &closed_folder] {
            fs::write(folder.join(LINKED), SHELF).expect("the file can be written");
        }
        let (first, then) = if leads_out { (&kept, &closed_folder) } else { (&closed_folder, &kept) };
        lead(&link, first).expect("the folder can be linked");
        let outcome = shell.ask_for_dialog(true);
        lead(&link, then).expect("the link can lead elsewhere");

        // Act
        shell.answer(0, vec![shell.cart_change(0), ChangedFile { path: link.join(LINKED), ..shell.shelf_change() }]);

        // Assert
        let (ending, read) = (shell.ending(outcome.as_ref()), shell.read(STATE));
        assert_eq!(read, shell.dialog(), "{way:?}, leads out: {leads_out}: both read the same");
        if leads_out {
            assert_eq!((text(&ending, "status"), text(&ending, "message")), ("failed", REFUSAL), "{way:?}");
            assert_eq!(read, Value::Null, "{way:?}");
        } else {
            assert_eq!(text(&ending, "status"), "finished", "{way:?}: {ending}");
            assert_eq!(read.get("rowCount"), Some(&json!(5)), "{way:?}: {read}");
        }
    }
}

/// Covers QUICKACT-030, "links resolved first": a dialog that shows the text of a closed file, read through a link, stays closed to the agent when the link
/// leads inside afterwards.
#[test]
fn dialog_when_its_link_leads_inside_afterwards_should_stay_closed_to_the_agent() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let through_the_link = shell.vault(Way::ThroughALink).expect("the file can be named");
    let kept = shell.solution_folder().join("Kept");
    fs::create_dir_all(&kept).expect("the folder can be made");
    fs::write(kept.join("Vault7391.cs"), "class Open { }\n").expect("the file can be written");
    shell.open_dialog(false, vec![vault_change(through_the_link)]).expect("the dialog opens");
    shell.shell.run(SELECT, &[("row", "4")]);
    let of_a_person = shell.dialog();

    // Act
    lead(&shell.solution_folder().join("passage"), &kept).expect("the link can lead elsewhere");
    shell.shell.settle();

    // Assert
    assert!(of_a_person.to_string().contains("cellar7391"), "{of_a_person}");
    assert_eq!(shell.read(STATE), json!({ "title": "Preview Changes", "isClosedToYou": true }));
}

/// Covers QUICKACT-011, QUICKACT-012 and QUICKACT-028: when a file that is not open was replaced, or is gone, by the time of Apply, no file is changed, none
/// stays open and the dialog closes, for an agent and for a person. The agent is told why, and the person in the status bar.
#[test]
fn apply_when_a_file_was_replaced_meanwhile_should_change_nothing() {
    for (is_gone, is_by_the_agent) in [(false, true), (false, false), (true, true), (true, false)] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.open_dialog(true, vec![shell.shelf_change()]).expect("the dialog opens");
        if is_gone { fs::remove_file(shell.shelf()) } else { fs::write(shell.shelf(), "class Other { }\n") }.expect("the file can be replaced");
        let before = shell.standing().expect("the files can be read");

        // Act
        let told = if is_by_the_agent {
            shell.ending(shell.run_by_agent(APPLY, &[]).as_ref()).to_string()
        } else {
            shell.press("enter");
            shell.shell.state("shell.status-bar").to_string()
        };

        // Assert
        let case = format!("gone: {is_gone}, by the agent: {is_by_the_agent}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{case}");
        assert_eq!(shell.dialog(), Value::Null, "{case}: the dialog closes");
        assert!(told.contains("Shelf5524.cs"), "{case}: it is said why: {told}");
    }
}

/// Covers QUICKACT-011, "nothing is changed and the status bar says why": the dialog closes on the person's screen also when it was an agent that applied.
#[test]
fn apply_when_it_fails_for_an_agent_should_say_why_in_the_status_bar() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    shell.open_dialog(false, vec![shell.shelf_change()]).expect("the dialog opens");
    fs::write(shell.shelf(), "class Other { }\n").expect("the file can be replaced");

    // Act
    let outcome = shell.run_by_agent(APPLY, &[]);

    // Assert
    let told = shell.shell.state("shell.status-bar");
    assert_eq!(shell.dialog(), Value::Null, "{outcome:?}");
    assert!(told.to_string().contains("Shelf5524.cs"), "{told}");
}
/// Covers QUICKACT-011, "Another one": while the dialog is open, neither an agent nor a person opens it for another action. What is on the screen stays.
#[test]
fn preview_when_the_dialog_is_open_should_be_refused() {
    for (is_first_by_the_agent, is_second_by_the_agent) in [(false, true), (true, false), (true, true)] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.open_dialog(is_first_by_the_agent, vec![shell.shelf_change()]).expect("the dialog opens");
        shell.shell.run(SELECT, &[("row", "4")]);
        let (shown, calls) = (shell.dialog(), shell.calls());
        let (path, list) = (shell.cart().to_string_lossy().into_owned(), shell.list_of(&shell.cart()));
        let arguments = [("path", path.as_str()), ("list", list.as_str()), ("action", "3")];

        // Act
        let has_been_refused = if is_second_by_the_agent {
            is_refused(shell.run_by_agent(PREVIEW, &arguments).as_ref())
        } else {
            is_refused_to_a_person(&shell.shell.run(PREVIEW, &arguments))
        };
        if shell.calls() > calls {
            shell.answer(calls, vec![shell.cart_change(calls)]);
        }

        // Assert
        let case = format!("by the agent: {is_first_by_the_agent}, {is_second_by_the_agent}");
        assert_eq!(shell.dialog(), shown, "{case}: the first dialog stays as it is");
        assert!(has_been_refused, "{case}");
    }
}

/// Covers QUICKACT-011, "Another one": what an agent asked for before a person opened the dialog does not take its place when its changes come.
#[test]
fn answer_when_a_person_opened_the_dialog_meanwhile_should_not_replace_it() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let of_the_agent = shell.ask_for_dialog(true);
    shell.open_dialog(false, vec![shell.shelf_change()]).expect("the dialog of the person opens");
    let shown = shell.dialog();

    // Act
    shell.answer(0, vec![shell.cart_change(0)]);

    // Assert
    let ending = shell.ending(of_the_agent.as_ref());
    assert_eq!(shell.dialog(), shown, "{ending}");
    assert_ne!(text(&ending, "status"), "finished", "{ending}");
}

/// Covers QUICKACT-011 and QUICKACT-018: a dialog that is answered once is gone, so a second Apply or Cancel of an agent does nothing more.
#[test]
fn apply_when_the_dialog_was_answered_already_should_be_refused() {
    for first in [APPLY, CANCEL] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.open_dialog(false, vec![shell.shelf_change()]).expect("the dialog opens");
        shell.shell.run(first, &[]);
        shell.shell.settle();
        let before = shell.standing().expect("the files can be read");

        // Act
        let outcomes = [APPLY, CANCEL].map(|id| shell.run_by_agent(id, &[]));

        // Assert
        assert!(outcomes.iter().all(|outcome| is_refused(outcome.as_ref())), "{first}: {outcomes:?}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{first}");
    }
}
