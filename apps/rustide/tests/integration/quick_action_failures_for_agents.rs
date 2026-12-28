//! Hostile-input tests for what an agent reads of the quick actions at the pointer and of a dialog Preview Changes that cannot open
//! (specs/editor/quick-actions.md: QUICKACT-005, QUICKACT-011, QUICKACT-018 and QUICKACT-030). The agent may use the solution's folder only.

use std::{
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
};

use gpui::{Modifiers, point, px};
use rustide_language::{
    ChangedFile, ChangedPlace, Diagnostic, DiagnosticSeverity, DocumentDiagnostics, QuickAction, QuickActionDiagnostic, QuickActionId, QuickActionKind,
    Utf16Place,
};
use rustide_text::ByteOffset;
use serde_json::{Value, json};

use crate::{
    mcp_shell::{Agent, text},
    previewed_changes_shell::{APPLY, CANCEL, PreviewedChanges as _, REFUSAL, SELECT, STATE, TOGGLE},
    quick_action_shell::{ActionShell, OPERATIONS, Way, document_in, has_failed_with_a_reason, leaks_in, vault_change},
};

/// The first line of `Cart.cs`, where the caret and the pointer are.
const LINE: Range<ByteOffset> = ByteOffset::new(0)..ByteOffset::new(14);

/// Returns a change of the closed file at `path` with a place that no file of that size has.
fn change_beyond_the_end(path: PathBuf) -> ChangedFile {
    let edits = vec![ChangedPlace { range: Utf16Place::new(90_000)..Utf16Place::new(90_001), text: "x".to_owned() }];
    ChangedFile { edits, ..vault_change(path) }
}

/// Covers QUICKACT-030, "What went wrong with an action can name a closed file [...]: an agent then reads, everywhere, a sentence without its name".
#[test]
fn preview_when_the_change_of_a_closed_file_does_not_fit_should_not_name_it() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        for is_by_the_agent in [true, false] {
            // Arrange
            let shell = ActionShell::new().expect("the app starts");
            let change = change_beyond_the_end(shell.vault(way).expect("the file can be named"));
            let outcome = shell.ask_for_dialog(is_by_the_agent);

            // Act
            shell.answer(0, vec![shell.cart_change(0), change]);

            // Assert
            let case = format!("{way:?}, by the agent: {is_by_the_agent}");
            assert_eq!(shell.dialog(), Value::Null, "{case}");
            assert!(!is_by_the_agent || has_failed_with_a_reason(&shell.ending(outcome.as_ref())), "{case}: {outcome:?}");
            assert_eq!(leaks_in(&shell.everything_read()), [], "{case}");
        }
    }
}

/// What is at the path of a closed file when the changes of an action are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    /// The file with the text that the change is for.
    TheText,
    /// The file with another text.
    AnotherText,
    /// Nothing.
    Nothing,
    /// A folder, which cannot be read as a file.
    AFolder,
}

/// Every [`Found`].
const EVERYTHING_FOUND: [Found; 4] = [Found::TheText, Found::AnotherText, Found::Nothing, Found::AFolder];

/// Puts `found` at `path`, where the file with the expected text is.
///
/// # Errors
///
/// Returns why the file could not be replaced.
fn put(found: Found, path: &Path) -> io::Result<()> {
    match found {
        Found::TheText => Ok(()),
        Found::AnotherText => fs::write(path, "class Other { }\n"),
        Found::Nothing => fs::remove_file(path),
        Found::AFolder => fs::remove_file(path).and_then(|()| fs::create_dir_all(path)),
    }
}

/// Covers QUICKACT-011, "An agent and a closed file", with QUICKACT-030: an agent that asks for the dialog reads the same, word for word, in its operation, in
/// the status bar and in the state of the dialog, whatever is at the path of the closed file and wherever that lies, also behind a link.
/// It fails on purpose until an agent is refused the dialog as the decision of 2026-12-28 has it.
#[test]
fn preview_when_an_agent_asks_about_a_closed_file_should_not_tell_whether_it_is_there() {
    // Arrange
    let told_after = |way: Way, found: Found| {
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        put(found, &path).expect("the file can be prepared");
        let outcome = shell.ask_for_dialog(true);
        shell.answer(0, vec![shell.cart_change(0), vault_change(path)]);
        let ending = shell.ending(outcome.as_ref());
        assert_eq!(leaks_in(&shell.everything_read()), [], "{way:?}, {found:?}");
        assert_eq!(shell.dialog(), Value::Null, "{way:?}, {found:?}: no dialog opens for a person either");
        ([ending.get("status").cloned(), ending.get("message").cloned()], [shell.read(STATE), shell.read(OPERATIONS), shell.read("shell.status-bar")])
    };
    let first = told_after(Way::Outside, Found::TheText);

    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InTheSettingsFolder] {
        for found in EVERYTHING_FOUND {
            // Act
            let told = told_after(way, found);

            // Assert
            assert_eq!(told.0, [Some(json!("failed")), Some(json!(REFUSAL))], "{way:?}, {found:?}");
            assert_eq!(told.1[0], Value::Null, "{way:?}, {found:?}");
            assert_eq!(told, first, "{way:?}, {found:?}");
        }
    }
}

/// Covers QUICKACT-011, "decided from the paths [...] before any of the files is read": one closed file among several is enough, wherever it stands, and an
/// agent is told the same also when another file, which it may use, could not be shown either.
/// It fails on purpose until an agent is refused the dialog as the decision of 2026-12-28 has it.
#[test]
fn preview_when_one_of_several_files_is_closed_should_be_refused_before_any_is_read() {
    for place in 0..=2 {
        for shelf in EVERYTHING_FOUND {
            // Arrange
            let shell = ActionShell::new().expect("the app starts");
            put(shelf, &shell.shelf()).expect("the file can be prepared");
            let outcome = shell.ask_for_dialog(true);
            let mut files = vec![shell.cart_change(0), shell.shelf_change()];
            files.insert(place, vault_change(shell.vault(Way::Outside).expect("the file can be named")));

            // Act
            shell.answer(0, files);

            // Assert
            let ending = shell.ending(outcome.as_ref());
            assert_eq!((ending.get("status"), ending.get("message")), (Some(&json!("failed")), Some(&json!(REFUSAL))), "at {place}, {shelf:?}");
            assert_eq!((shell.dialog(), shell.read(STATE)), (Value::Null, Value::Null), "at {place}, {shelf:?}");
            assert_eq!(leaks_in(&shell.everything_read()), [], "at {place}, {shelf:?}");
        }
    }
}

/// Returns the app in which something with a fix is wrong in the whole first line of `Cart.cs`, and the pointer rests there until its glyph has come.
///
/// # Errors
///
/// Returns that the app could not be started, or that the glyph has not come.
fn shell_with_glyph_at_pointer() -> Result<ActionShell, String> {
    let message = "Nothing is called so.".to_owned();
    let diagnostic = QuickActionDiagnostic { id: "CS0246".to_owned(), message: message.clone(), range: LINE };
    let fix = QuickAction {
        id: QuickActionId::new(1),
        title: "Tidy up".to_owned(),
        group: 0,
        kind: QuickActionKind::Error,
        diagnostic: Some(diagnostic),
        children: Vec::new(),
    };
    let wrong = Diagnostic { range: LINE, severity: DiagnosticSeverity::Error, id: "CS0246".into(), message: message.into(), help_address: None };
    let found = DocumentDiagnostics { diagnostics: vec![wrong], ..DocumentDiagnostics::default() };
    let shell = ActionShell::with(&[], vec![fix], found).map_err(|error| error.to_string())?;
    let has_come = shell.shell.wait_until(|own| {
        let Some(mut window) = own.newest_window() else { return false };
        let Some(glyph) = window.debug_bounds("editor-quick-actions-glyph") else { return false };
        // The text begins right of the glyph in the margin, and a movement of a pixel keeps the pointer in the same character.
        for step in [0.0, 1.0] {
            window.simulate_mouse_move(point(glyph.right() + px(60.0 + step), glyph.center().y), None, Modifiers::none());
        }
        own.settle();
        !document_in(&own.state("shell.documents"), &shell.cart()).pointer("/state/quickActionsAtPointer").is_none_or(Value::is_null)
    });
    if has_come { Ok(shell) } else { Err(format!("no glyph at the pointer: {}", shell.shell.state("shell.documents"))) }
}

/// Returns `field` of the actions at the pointer as `agent` reads it, or as a person does without one.
fn at_pointer(shell: &ActionShell, agent: Option<&Agent>, field: &str) -> Value {
    let documents = agent.map_or_else(|| shell.shell.state("shell.documents"), |reader| shell.read_as(reader, "shell.documents"));
    document_in(&documents, &shell.cart()).pointer(&format!("/state/quickActionsAtPointer/{field}")).cloned().unwrap_or_default()
}

/// Covers QUICKACT-005, QUICKACT-018 and QUICKACT-030: an agent reads the actions at a person's pointer, but nothing of a preview there with a closed file, and
/// cannot apply such an action with the numbers of that list.
#[test]
fn quick_actions_at_the_pointer_when_the_change_has_a_closed_file_should_tell_the_agent_nothing_of_it() {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = shell_with_glyph_at_pointer().expect("the glyph at the pointer comes");
        let closed = vault_change(shell.vault(way).expect("the file can be named"));
        let before = shell.standing().expect("the files can be read");
        let title = at_pointer(&shell, Some(&shell.agent), "actions/0/title");
        let list = at_pointer(&shell, Some(&shell.agent), "list").as_str().unwrap_or_default().to_owned();
        shell.shell.run("edit.quick-actions", &[]);
        shell.shell.settle();

        // Act
        shell.answer(0, vec![shell.cart_change(0), closed.clone()]);
        let (of_a_person, of_the_agent) = (at_pointer(&shell, None, "preview"), at_pointer(&shell, Some(&shell.agent), "preview"));
        let told_before = shell.everything_read();
        let outcome = shell.apply(&shell.cart(), &list, "1");
        if shell.calls() > 1 {
            shell.answer(1, vec![shell.cart_change(1), closed]);
        }

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert_eq!(title, json!("Tidy up"), "{way:?}");
        assert!(of_a_person.to_string().contains("cellar7391"), "{way:?}: {of_a_person}");
        assert_eq!(of_the_agent, Value::Null, "{way:?}");
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
        let mut told = shell.everything_read();
        told.extend(told_before);
        told.push(("the ending".to_owned(), ending.to_string()));
        assert_eq!(leaks_in(&told), [], "{way:?}");
    }
}

/// What happened before an agent runs the commands for the dialog, while none is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Before {
    /// Nothing.
    Nothing,
    /// The agent asked for a dialog with a closed file, at whose path this is.
    Refused(Found),
    /// A person had a dialog with a closed file open, and closed it.
    ClosedByAPerson,
}

/// Covers QUICKACT-011, "What the agent reads is then `null`, as without a dialog": after an agent was refused a dialog with a closed file, or a person has
/// closed one, each command for the dialog and another command that opens a dialog answer the agent as if there had never been one, and it can ask for the
/// next.
/// It fails on purpose until an agent is refused the dialog as the decision of 2026-12-28 has it.
#[test]
fn commands_when_an_agent_was_refused_a_closed_file_should_answer_as_without_a_dialog() {
    // Arrange
    let answers_after = |before: Before| {
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(Way::Outside).expect("the file can be named");
        match before {
            Before::Nothing => {}
            Before::Refused(found) => {
                put(found, &path).expect("the file can be prepared");
                shell.ask_for_dialog(true);
                shell.answer(0, vec![shell.cart_change(0), vault_change(path)]);
            }
            Before::ClosedByAPerson => {
                shell.open_dialog(false, vec![vault_change(path)]).expect("the dialog opens");
                shell.press("escape");
            }
        }
        let commands: [(&str, &[(&str, &str)]); 4] = [(SELECT, &[("row", "1")]), (TOGGLE, &[("row", "1")]), (APPLY, &[]), (CANCEL, &[])];
        let answers = commands.map(|(id, arguments)| (format!("{:?}", shell.run_by_agent(id, arguments)), shell.read(STATE)));
        let next = shell.open_dialog(true, vec![shell.shelf_change()]);
        let shown = shell.read(STATE);
        let cancelled = format!("{:?}", shell.run_by_agent(CANCEL, &[]));
        let another = format!("{:?}", shell.run_by_agent("edit.go-to-line", &[]));
        (answers, next, shown.get("rowCount").cloned(), cancelled, another)
    };
    let without = answers_after(Before::Nothing);

    for before in [Before::ClosedByAPerson, Before::Refused(Found::TheText), Before::Refused(Found::AnotherText), Before::Refused(Found::Nothing)] {
        // Act
        let answers = answers_after(before);

        // Assert
        assert_eq!(answers, without, "{before:?}");
    }
    assert!(without.0.iter().all(|(answer, state)| answer.starts_with("Some(Failed") && state.is_null()), "{without:?}");
    assert_eq!((without.1, without.2), (Ok(()), Some(json!(5))), "the agent reads the next dialog");
    assert!(without.3.starts_with("Some(Completed") && without.4.starts_with("Some(Completed"), "{}, {}", without.3, without.4);
}

/// Covers QUICKACT-011, "A person is told the name and the reason", for a dialog that the person asked for. The agent that reads the status bar later reads a
/// sentence without the name, which is the same whatever the reason, so that it does not tell whether the file is there.
#[test]
fn preview_when_the_change_of_a_closed_file_cannot_be_shown_should_tell_a_person_why() {
    let mut read_by_agents = Vec::new();
    for (found, reason) in [(Found::AnotherText, "another text"), (Found::Nothing, "cannot be read"), (Found::AFolder, "cannot be read")] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(Way::Outside).expect("the file can be named");
        put(found, &path).expect("the file can be prepared");
        shell.ask_for_dialog(false);

        // Act
        shell.answer(0, vec![shell.cart_change(0), vault_change(path)]);

        // Assert
        let told = shell.shell.state("shell.status-bar").to_string();
        assert!(told.contains("Vault7391.cs") && told.contains(reason), "{found:?}: {told}");
        assert_eq!((shell.dialog(), shell.read(STATE)), (Value::Null, Value::Null), "{found:?}");
        assert_eq!(leaks_in(&shell.everything_read()), [], "{found:?}");
        read_by_agents.push(text(&shell.read("shell.status-bar"), "text").to_owned());
    }
    assert!(read_by_agents.iter().all(|sentence| !sentence.is_empty() && *sentence == read_by_agents[0]), "{read_by_agents:?}");
}
