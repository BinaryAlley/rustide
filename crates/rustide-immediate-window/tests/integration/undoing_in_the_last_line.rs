//! Integration tests for Undo and Redo in the last line of the sheet, which has a history of its own, beside a document that has one too (IMMEDIATE-029,
//! UNDOREDO-010).

use std::{collections::BTreeSet, path::Path};

use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, CommandDispatcher, DISCARD_UNSAVED_WORK, FolderPlace, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, StateRegistry};
use serde_json::Value;

use crate::{
    completion_shell::CompletionShell,
    immediate_shell::{ImmediateShell, evaluated, text_in},
};

/// The connection of the agent.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// The two states of the steps.
const STEPS: [&str; 2] = ["shell.undo-steps", "shell.redo-steps"];

/// Returns whether Undo and Redo are enabled.
fn enabled(shell: &ImmediateShell) -> [bool; 2] {
    ["edit.undo", "edit.redo"].map(|id| shell.is_enabled(id))
}

/// Returns what the history in use belongs to, and how many steps can be undone and redone in it.
fn history(shell: &ImmediateShell) -> (String, [Option<u64>; 2]) {
    let [undo, redo] = STEPS.map(|id| shell.read(id));
    let kind = undo.get("history").map_or_default(|owner| text_in(owner, "kind"));
    (kind, [undo, redo].map(|steps| steps.get("stepCount").and_then(Value::as_u64)))
}

/// Returns what [`history`] returns for a tool window with a history of `undo` and `redo` steps.
fn of_the_sheet(undo: u64, redo: u64) -> (String, [Option<u64>; 2]) {
    ("toolWindow".to_owned(), [Some(undo), Some(redo)])
}

/// Returns the name of the step that is undone next.
fn next_name(shell: &ImmediateShell) -> String {
    shell.read("shell.undo-steps").pointer("/steps/0").map_or_default(|step| text_in(step, "name"))
}

/// Runs the command `id` with the arguments `pairs` as an agent for whom `permissions` are on.
fn run_as_an_agent(shell: &ImmediateShell, permissions: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let on: BTreeSet<&'static str> = permissions.iter().copied().collect();
    let outcome = shell
        .context
        .update(|app| CommandDispatcher::run_with_permissions(app, AGENT, on, |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)));
    shell.context.run_until_parked();
    outcome
}

/// Covers IMMEDIATE-029 and UNDOREDO-010 with UNDOREDO-013: a document has been changed, and the person works in the sheet. Undo and Redo, with their keys, go
/// through the changes of the last line and are disabled when there is none. The document keeps its steps, and has them again when the person goes back.
#[test]
fn undo_when_the_person_works_in_the_sheet_should_act_on_the_last_line_and_on_no_document() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    let path = shell.garden_path();
    shell.shell.run("file.open-file", &[("path", &path)]);
    shell.type_text("x");
    let of_document = history(&shell.shell);
    shell.shell.run("view.immediate", &[]);
    let at_first = (history(&shell.shell), enabled(&shell.shell));

    // Act
    shell.press("ctrl-z");
    let nothing_undone = shell.shell.refusal("edit.undo", &[]);
    shell.type_text("a");
    shell.press("left right");
    shell.type_text("b");
    let typed = (shell.shell.last_line(), history(&shell.shell), enabled(&shell.shell));
    shell.press("ctrl-z");
    let undone = (shell.shell.last_line(), history(&shell.shell), shell.list());
    shell.press("alt-backspace");
    let emptied = (shell.shell.last_line(), enabled(&shell.shell));
    shell.press("ctrl-y ctrl-shift-z");
    let redone = (shell.shell.last_line(), enabled(&shell.shell));
    shell.shell.run("file.open-file", &[("path", &path)]);

    // Assert
    assert_eq!(of_document, ("document".to_owned(), [Some(1), Some(0)]));
    assert_eq!(at_first, (of_the_sheet(0, 0), [false, false]));
    assert!(nothing_undone.contains("disabled"), "{nothing_undone}");
    assert_eq!(typed, ("ab".to_owned(), of_the_sheet(2, 0), [true, false]));
    assert_eq!(undone, ("a".to_owned(), of_the_sheet(1, 1), Value::Null));
    assert_eq!((emptied, redone), ((String::new(), [false, true]), ("ab".to_owned(), [true, false])));
    assert_eq!(history(&shell.shell), of_document, "the document was changed");
}

/// Covers IMMEDIATE-029 with UNDOREDO-012: a run of typing is one step, and what is typed after the caret was moved is another.
#[test]
fn undo_when_several_characters_were_typed_should_take_back_the_run() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.type_text("one");
    shell.press("left right");
    shell.type_text("two");
    let typed = (shell.shell.last_line(), history(&shell.shell));

    // Act
    let undone = [(); 2].map(|()| {
        shell.press("ctrl-z");
        shell.shell.last_line()
    });

    // Assert
    assert_eq!(typed, ("onetwo".to_owned(), of_the_sheet(2, 0)));
    assert_eq!(undone, ["one", ""]);
}

/// Covers IMMEDIATE-029 with UNDOREDO-012, UNDOREDO-030 and UNDOREDO-036: whatever changes the last line is one step with a name. Taking it back brings the
/// line back with what was selected, and making it again brings the change back.
#[test]
fn undo_when_the_last_line_was_changed_in_any_way_should_take_that_back() {
    let cases = [
        ("typing over a selection", "home shift-right", "input:q", "qeta tide", "Typing", "b"),
        ("Backspace", "end", "backspace", "beta tid", "Delete", ""),
        ("Ctrl+Backspace", "end", "ctrl-backspace", "beta ", "Delete Word", ""),
        ("Delete", "home", "delete", "eta tide", "Delete", ""),
        ("Ctrl+Delete", "home", "ctrl-delete", "tide", "Delete Word", ""),
        ("Cut", "home shift-right shift-right", "ctrl-x", "ta tide", "Cut", "be"),
        ("Paste", "end", "ctrl-v", "beta tidePASTED", "Paste", ""),
        ("Esc", "end", "escape", "", "Empty Last Line of Immediate Window", ""),
        ("Up", "end", "up", "depth", "Previous Input of Immediate Window", ""),
    ];
    for (case, before, change, expected, name, selected) in cases {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.shell.enter("depth");
        shell.put("beta tide");
        shell.press(before);
        shell.shell.set_clipboard("PASTED");

        // Act
        match change.strip_prefix("input:") {
            Some(text) => shell.type_text(text),
            None => shell.press(change),
        }
        let changed = (shell.shell.last_line(), next_name(&shell.shell), history(&shell.shell));
        shell.press("ctrl-z");
        let undone = shell.shell.last_line();
        shell.shell.set_clipboard("");
        shell.shell.run("immediate.copy", &[]);
        let selection = shell.shell.clipboard();
        shell.press("ctrl-y");

        // Assert
        assert_eq!(changed, (expected.to_owned(), name.to_owned(), of_the_sheet(2, 0)), "{case}");
        assert_eq!((undone.as_str(), selection.as_str()), ("beta tide", selected), "{case}");
        assert_eq!(shell.shell.last_line(), expected, "{case}");
    }
}

/// Covers IMMEDIATE-029 with IMMEDIATE-008 and IMMEDIATE-035: a row of the completion list and an earlier input that is copied by typing on it are steps too,
/// and what replaces the line takes all of it back.
#[test]
fn undo_when_a_row_was_taken_or_an_input_copied_should_bring_the_line_back() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.shell.enter("name");
    shell.type_text("dep");

    // Act
    shell.press("tab");
    let taken = (shell.shell.last_line(), next_name(&shell.shell));
    shell.press("ctrl-z");
    let before_the_row = shell.shell.last_line();
    shell.press("shift-up shift-up right shift-up left end");
    shell.press("ctrl-home end");
    shell.type_text(".");
    let copied = shell.shell.last_line();
    shell.press("ctrl-z");

    // Assert
    assert_eq!(taken, ("depth".to_owned(), "Completion".to_owned()));
    assert_eq!((before_the_row.as_str(), copied.as_str(), shell.shell.last_line().as_str()), ("dep", "name.", "dep"));
}

/// Covers IMMEDIATE-029: the history is empty after the line was run and after Clear All, whoever ran that. A new pause and what an agent runs change nothing
/// of what the person has typed, so they leave it.
#[test]
fn undo_when_the_line_was_run_or_the_sheet_emptied_should_have_nothing_to_do() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.type_text("name");
    let typed = history(&shell.shell);

    // Act
    let evaluated_for = run_as_an_agent(&shell.shell, &[READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name], "debug.evaluate-immediate", &[("text", "depth")]);
    let has_answer = shell.shell.wait_for_the_answer();
    shell.pause().expect("the program pauses again");
    let still = history(&shell.shell);
    let cleared = run_as_an_agent(&shell.shell, &[DISCARD_UNSAVED_WORK.name], "immediate.clear", &[]);
    let after_clearing = (shell.shell.last_line(), history(&shell.shell));
    shell.type_text("s");
    shell.press("backspace");
    let changed = history(&shell.shell);
    shell.press("enter");
    let is_over = shell.shell.wait_for_the_answer();

    // Assert
    assert!(matches!(evaluated_for, CommandOutcome::Started { .. }) && has_answer, "{evaluated_for:?}");
    assert_eq!((&typed, &still), (&of_the_sheet(1, 0), &typed));
    assert_eq!((cleared, after_clearing), (CommandOutcome::Completed, ("name".to_owned(), of_the_sheet(0, 0))));
    assert_eq!((changed, is_over), (of_the_sheet(2, 0), true));
    assert_eq!((history(&shell.shell), enabled(&shell.shell)), (of_the_sheet(0, 0), [false, false]));
    assert_eq!(evaluated(&shell.program), ["depth", "name"]);
}

/// Covers IMMEDIATE-029 with IMMEDIATE-023 and UNDOREDO-061: while the person works in the sheet, an agent undoes nothing there and nothing in the active
/// document, whatever its permissions, and is told the same whether the person has typed or not. With the path of the document it undoes there.
#[test]
fn undo_when_an_agent_runs_it_should_be_refused_unless_it_names_a_document() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    let path = shell.garden_path();
    let folder = Path::new(&path).parent().expect("the file is in a folder");
    shell.shell.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(folder).follow()]));
    shell.shell.run("file.open-file", &[("path", &path)]);
    shell.type_text("xy");
    shell.shell.run("view.immediate", &[]);
    let every = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name, DISCARD_UNSAVED_WORK.name];
    let told = |asked: &ImmediateShell| {
        let refused = [("edit.undo", &[][..]), ("edit.redo", &[]), ("edit.undo-steps", &[("count", "9")]), ("edit.undo-list", &[])]
            .map(|(id, pairs)| run_as_an_agent(asked, &every, id, pairs));
        let on: BTreeSet<&'static str> = every.into_iter().collect();
        let states =
            asked.context.update(|app| CommandDispatcher::run_with_permissions(app, AGENT, on, |agent_app| STEPS.map(|id| StateRegistry::read(agent_app, id))));
        (refused, states)
    };

    // Act
    let of_empty = told(&shell.shell);
    shell.type_text("na");
    let of_typed = told(&shell.shell);
    let in_document = run_as_an_agent(&shell.shell, &every, "edit.undo", &[("path", &path)]);

    // Assert
    assert_eq!(of_empty, of_typed);
    assert!(of_typed.0.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if message.contains("Only the user"))), "{of_typed:?}");
    assert!(of_typed.1.iter().flatten().all(|state| state.get("stepCount").is_none() && state.get("withheld").is_some()), "{of_typed:?}");
    assert_eq!((in_document, shell.shell.last_line(), history(&shell.shell)), (CommandOutcome::Completed, "na".to_owned(), of_the_sheet(1, 0)));
    shell.shell.run("file.open-file", &[("path", &path)]);
    assert_eq!(history(&shell.shell), ("document".to_owned(), [Some(0), Some(1)]));
}
