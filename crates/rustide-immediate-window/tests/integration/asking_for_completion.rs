//! Integration tests for when the last line asks for a completion list, with what, and when the request ends (IMMEDIATE-007, IMMEDIATE-030, IMMEDIATE-034 and
//! IMMEDIATE-036).

use gpui::Window;
use rustide_commands::{CommandId, CommandOutcome, shortcut_keystrokes};
use rustide_language::{CompletionTrigger, LanguageServiceError};
use rustide_user_interface::{CommandDispatcher, DebugService, StatusMessage};
use serde_json::{Value, json};

use crate::{
    completion_shell::{CALLER, Calls, CompletionShell, GARDEN, PAUSED, outlined, place_of},
    immediate_shell::evaluated,
};

/// The setting that decides whether deleting a character opens a list (COMPLETION-012).
const SHOW_AFTER_DELETING: &str = "completion-list.show-after-deleting";

/// The two commands that ask for a list.
const COMMANDS: [&str; 2] = ["immediate.complete-word", "immediate.list-members"];

/// Something that a person does with the shell, which tells what of it did not work.
type Step = fn(&mut CompletionShell) -> Result<(), String>;

/// What a person does while a list is open or awaited that ends it, each with a name.
const ENDS: [(&str, Step); 8] = [
    ("Esc", |shell| {
        shell.press("escape");
        Ok(())
    }),
    ("Enter without a chosen row", |shell| {
        shell.press("enter");
        Ok(())
    }),
    ("the line is emptied", |shell| {
        shell.shell.run("immediate.clear-last-line", &[]);
        Ok(())
    }),
    ("the line is replaced", |shell| {
        shell.put("Water");
        Ok(())
    }),
    ("the caret leaves the word", |shell| {
        shell.press("home");
        Ok(())
    }),
    ("another call is chosen", |shell| shell.choose_call(1)),
    ("the program runs on", |shell| {
        shell.shell.context.update(|app| DebugService::global(app).update(app, DebugService::resume)).map_err(|error| error.to_string())?;
        if shell.shell.wait_for_session("running") { Ok(()) } else { Err("the program does not run on".to_owned()) }
    }),
    ("the window loses the keyboard", |shell| {
        shell.window.update(Window::blur);
        shell.settle();
        Ok(())
    }),
];

/// Covers IMMEDIATE-007, IMMEDIATE-030 and IMMEDIATE-034: the first letter asks once, for the text of the document as it is and the place of the pause, and
/// the list opens below the word. The debugger is asked nothing.
#[test]
fn typing_when_paused_should_ask_at_the_place_of_the_pause_and_open_the_list() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    let before = shell.shell.sheet().get("completionList").cloned();

    // Act
    shell.type_text("d");

    // Assert
    let calls = shell.language.input_completions();
    let [call] = calls.as_slice() else { panic!("the window asks once: {calls:?}") };
    assert_eq!((call.snapshot.to_text().as_str(), call.place.get()), (GARDEN, place_of(PAUSED)));
    assert_eq!((call.input.to_text().as_str(), call.caret.get(), call.trigger), ("d", 1, CompletionTrigger::Typed('d')));
    assert_eq!(before, Some(Value::Null), "the state says that no list is open");
    assert_eq!((shell.list().get("filterText"), shell.list().get("span")), (Some(&json!("d")), Some(&json!({"start": 0, "end": 1}))));
    assert_eq!((shell.shell.last_line().as_str(), evaluated(&shell.program)), ("d", Vec::new()));
}

/// Covers IMMEDIATE-007 and IMMEDIATE-034: further letters filter the open list, and a period asks for the members of what is before it.
#[test]
fn typing_when_a_name_and_a_period_are_typed_should_ask_for_the_name_and_for_its_members() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");

    // Act
    shell.type_text("name");
    let of_name = shell.asked();
    shell.type_text(".");

    // Assert
    let place = place_of(PAUSED);
    assert_eq!(of_name, [("n".to_owned(), 1, place)]);
    assert_eq!(shell.asked(), [("n".to_owned(), 1, place), ("name.".to_owned(), 5, place)]);
    assert_eq!(shell.language.input_completions().last().map(|call| call.trigger), Some(CompletionTrigger::Typed('.')));
    assert_eq!((shell.shell.last_line().as_str(), shell.list().get("filterText")), ("name.", Some(&json!(""))));
    assert!(shell.rows().contains(&"Length".to_owned()), "{:?}", shell.rows());
    assert_eq!(evaluated(&shell.program), Vec::<String>::new());
}

/// Covers IMMEDIATE-034 with IMMEDIATE-003: the language gets what the debugger would get, and the list still stands at the word in the last line.
#[test]
fn typing_when_the_line_has_a_question_mark_should_ask_without_it() {
    for (line, input) in [("? ", "d"), ("  ", "d"), (" ?  é + ", "é + d")] {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.put(line);

        // Act
        shell.type_text("d");

        // Assert
        assert_eq!(shell.asked(), [(input.to_owned(), input.len(), place_of(PAUSED))], "{line:?}");
        assert_eq!(shell.list().get("span"), Some(&json!({"start": line.len(), "end": line.len() + 1})), "{line:?}");
        shell.press("tab");
        assert_eq!(shell.shell.last_line(), format!("{line}delta"), "{line:?}");
    }
}

/// Covers IMMEDIATE-034 with VARIABLES-060: the place is that of the call that was chosen in the call stack.
#[test]
fn typing_when_a_call_further_up_is_chosen_should_ask_at_its_place() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.choose_call(1).expect("the call has a source");
    shell.shell.run("view.immediate", &[]);

    // Act
    shell.type_text("d");

    // Assert
    assert_eq!(shell.asked(), [("d".to_owned(), 1, place_of(CALLER))]);
}

/// Covers IMMEDIATE-034 with AGENTS.md rule 25: after an edit the place has gone with its text, and the request is for the text as it is now.
#[test]
fn typing_when_the_document_was_edited_since_the_pause_should_ask_at_the_moved_place() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    let inserted = "// 𝄞 more\n";
    shell.shell.run("editor.set-selection", &[("anchor", "0")]);
    let edited = shell.shell.run("editor.insert-text", &[("text", inserted)]);
    shell.shell.run("view.immediate", &[]);

    // Act
    shell.type_text("d");

    // Assert
    assert_eq!(edited, CommandOutcome::Completed);
    let asked: Vec<_> = shell.language.input_completions().into_iter().map(|call| (call.snapshot.to_text(), call.place.get())).collect();
    assert_eq!(asked, [(format!("{inserted}{GARDEN}"), inserted.len() + place_of(PAUSED))]);
}

/// Covers IMMEDIATE-034: without a place nothing is asked. Typing says nothing of it, and the commands say why there is no list.
#[test]
fn typing_when_there_is_no_place_should_ask_nothing_and_only_the_commands_should_say_why() {
    let cases: [(&str, Calls, Step); 3] = [
        ("the program runs", Calls::InGarden, |_| Ok(())),
        ("the call has no source", Calls::WithoutSource, |shell| shell.pause()),
        ("the document is not open", Calls::InGarden, |shell| {
            shell.pause()?;
            let closed = shell.shell.run("file.close", &[]);
            shell.shell.run("view.immediate", &[]);
            if closed == CommandOutcome::Completed { Ok(()) } else { Err(format!("{closed:?}")) }
        }),
    ];

    for (case, calls, prepare) in cases {
        // Arrange
        let mut shell = CompletionShell::running(calls).expect("the program runs");
        prepare(&mut shell).expect("the shell gets there");
        let status = shell.shell.context.read(StatusMessage::text);

        // Act
        shell.type_text("d");
        let after_typing = (shell.shell.last_line(), shell.shell.context.read(StatusMessage::text));
        let reasons = COMMANDS.map(|id| shell.shell.refusal(id, &[]));

        // Assert
        assert_eq!(after_typing, ("d".to_owned(), status), "{case}");
        assert!(reasons.iter().all(|reason| !reason.is_empty()), "{case}: the commands do not say why there is no list: {reasons:?}");
        assert_eq!((shell.asked(), shell.list()), (Vec::new(), Value::Null), "{case}");
    }
}

/// Covers IMMEDIATE-034: what ends an awaited request cancels it, and an answer that comes nevertheless opens nothing.
#[test]
fn typing_when_the_answer_is_no_longer_wanted_should_cancel_the_request() {
    for (case, end) in ENDS {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.language.hold_input_completions();
        shell.put("1 + ");
        shell.type_text("d");
        assert_eq!((shell.asked().len(), shell.language.is_input_completion_cancelled(0)), (1, false), "{case}: a request is awaited");

        // Act
        end(&mut shell).expect("the person does it");
        let is_cancelled = shell.language.is_input_completion_cancelled(0);
        shell.language.answer_input_completion(0);
        shell.settle();

        // Assert
        assert!(is_cancelled, "{case}: the request goes on");
        assert_eq!(shell.list(), Value::Null, "{case}");
    }
}

/// Covers IMMEDIATE-034 and IMMEDIATE-035: the same closes a list that is open.
#[test]
fn typing_when_the_list_is_no_longer_wanted_should_close_it() {
    for (case, end) in ENDS {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.put("1 + ");
        shell.type_text("d");
        assert_eq!(shell.marked_row(), Some(outlined("delta")), "{case}: the list is open");

        // Act
        end(&mut shell).expect("the person does it");

        // Assert
        assert_eq!(shell.list(), Value::Null, "{case}");
    }
}

/// Covers IMMEDIATE-034 with AGENTS.md rule 25: an answer for a line that has changed is taken for the word as it is now, or dropped when the word is over.
#[test]
fn typing_when_the_list_arrives_late_should_filter_it_by_the_word_as_it_is_now_or_drop_it() {
    for (typed_meanwhile, expected) in [("ep", vec!["depth".to_owned()]), ("e ", Vec::new())] {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.language.hold_input_completions();
        shell.type_text("d");
        shell.type_text(typed_meanwhile);
        assert_eq!(shell.asked().first(), Some(&("d".to_owned(), 1, place_of(PAUSED))), "a list is asked for");

        // Act
        shell.language.answer_input_completion(0);
        shell.settle();

        // Assert
        assert_eq!((shell.rows(), shell.shell.last_line()), (expected, format!("d{typed_meanwhile}")), "{typed_meanwhile:?}");
    }
}

/// Covers IMMEDIATE-034 with COMPLETION-186: a failure that typing meets with is not told, and typing goes on. The command tells it.
#[test]
fn typing_when_the_language_fails_should_say_nothing_and_go_on() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.language.hold_input_completions();
    let status = shell.shell.context.read(StatusMessage::text);
    let failed = || Err(LanguageServiceError::Failed { message: "no compilation".to_owned() });

    // Act
    shell.type_text("d");
    shell.language.answer_input_completion_with(0, failed());
    shell.type_text("e");
    let after_typing = (shell.shell.last_line(), shell.shell.lines(), shell.shell.context.read(StatusMessage::text));
    let asked = shell.asked().len();
    shell.shell.run("immediate.complete-word", &[]);
    shell.language.answer_input_completion_with(asked, failed());
    shell.settle();

    // Assert
    assert!(asked > 0, "the window asks nothing");
    assert_eq!(after_typing, ("de".to_owned(), Vec::new(), status));
    assert_eq!(shell.asked().len(), asked + 1, "the command asks");
    let told = shell.shell.context.read(StatusMessage::text);
    assert!(told.contains("no compilation"), "{told:?}");
}

/// Covers IMMEDIATE-034 with COMPLETION-012: deleting opens a list only when the user chose so.
#[test]
fn deleting_when_lists_open_after_deleting_or_not_should_follow_the_setting() {
    for (is_on, expected) in [(true, vec![("de".to_owned(), 2, place_of(PAUSED))]), (false, Vec::new())] {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.choose_setting(SHOW_AFTER_DELETING, json!(is_on));
        shell.put("dep");

        // Act
        shell.press("backspace");

        // Assert
        assert_eq!((shell.asked(), shell.shell.last_line().as_str()), (expected, "de"), "{is_on}");
        assert_eq!(shell.list().is_null(), !is_on, "{is_on}");
    }
}

/// Covers IMMEDIATE-036 with COMPLETION-010 and COMPLETION-011: Complete Word finishes the word when one name fits, and opens the list otherwise. List Members
/// lists everything. The keys do the same as the commands, and a command says that the list was asked for.
#[test]
fn complete_word_and_list_members_when_run_should_do_what_they_do_in_the_editor() {
    let cases = [
        ("immediate.complete-word", "ctrl-space", "dep", "depth", None),
        ("immediate.complete-word", "ctrl-space", "de", "de", Some(outlined("delta"))),
        ("immediate.list-members", "ctrl-j", "dep", "dep", Some(outlined("depth"))),
    ];

    for (id, keys, line, expected, row) in cases {
        for is_key in [false, true] {
            // Arrange
            let mut shell = CompletionShell::paused().expect("the program pauses");
            shell.put(line);

            // Act
            if is_key {
                shell.press(keys);
            } else {
                shell.shell.run(id, &[]);
                shell.settle();
            }

            // Assert
            let case = format!("{id} on {line}, with the key: {is_key}");
            let triggers: Vec<_> = shell.language.input_completions().into_iter().map(|call| call.trigger).collect();
            assert_eq!((triggers, shell.asked()), (vec![CompletionTrigger::Invoked], vec![(line.to_owned(), line.len(), place_of(PAUSED))]), "{case}");
            assert_eq!((shell.shell.last_line().as_str(), shell.marked_row()), (expected, row.clone()), "{case}");
            assert_eq!((shell.shell.lines(), evaluated(&shell.program)), (Vec::new(), Vec::new()), "{case}");
        }
    }
}

/// Covers IMMEDIATE-036: the two commands have their keys in the sheet alone.
#[test]
fn commands_when_the_window_is_registered_should_include_those_of_the_list_with_their_keys() {
    // Arrange
    let shell = CompletionShell::paused().expect("the program pauses");
    let of_sheet = shell.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new("immediate.cut"))).and_then(|cut| cut.shortcut_context);

    for (id, keys) in COMMANDS.into_iter().zip(["ctrl-space", "ctrl-j"]) {
        // Act
        let command = shell.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        let command = command.unwrap_or_else(|| panic!("{id} is registered"));
        assert_eq!((command.shortcut.and_then(shortcut_keystrokes).as_deref(), command.shortcut_context), (Some(keys), of_sheet), "{id}");
    }
}
