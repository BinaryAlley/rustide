//! Integration tests for the completion list in the box of a watch's name and in that of Quick Watch (VARIABLES-137, with IMMEDIATE-027 and IMMEDIATE-034).

use gpui::{Bounds, ClipboardItem, MouseButton, Pixels, Window, px};
use rustide_commands::CommandOutcome;
use rustide_language::LanguageServiceError;
use rustide_user_interface::{DebugService, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, Setting, SettingsRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    completion_shell::{CompletionShell, place_of_pause},
    variables_shell::{failure, press_on},
    watch_shell::{QUICK_WATCH, SECOND_WATCH, WATCH, count_of, evaluated, run_as_agent},
    watch_typing::bounds_of,
};

/// The commands that ask for a list.
const COMMANDS: [&str; 2] = ["watch.complete-word", "watch.list-members"];

/// The commands of an open list that agents may run in the editor.
const LIST_COMMANDS: [&str; 5] = ["completion.select-next", "completion.commit", "completion.commit-or-new-line", "completion.close", "completion.scroll"];

/// Something that a person does with the shell, which tells what of it did not work.
type Step = fn(&mut CompletionShell) -> Result<(), String>;

/// What ends a list that is open or awaited, each with a name and with whether the box is still there then.
const ENDS: [(&str, bool, Step); 7] = [
    ("the caret leaves the word", true, |shell| {
        shell.press("home");
        Ok(())
    }),
    ("a text is pasted", true, |shell| {
        shell.watched.shell.context.write_to_clipboard(ClipboardItem::new_string("th".to_owned()));
        shell.press("ctrl-v");
        Ok(())
    }),
    ("typing is taken back", true, |shell| {
        shell.press("ctrl-z");
        Ok(())
    }),
    ("the box loses the keyboard", true, |shell| {
        shell.window.update(Window::blur);
        shell.settle();
        Ok(())
    }),
    ("another call is chosen", true, |shell| shell.watched.shell.choose_frame(1).map_err(|error| error.to_string())),
    ("the box is closed", false, |shell| {
        shell.watched.shell.run("watch.cancel-edit", &[("window", "watch-1")]);
        Ok(())
    }),
    ("the program runs on", false, |shell| {
        shell.watched.shell.context.update(|app| DebugService::global(app).update(app, DebugService::resume)).map_err(|error| error.to_string())?;
        let is_running = shell.watched.shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("running")));
        if is_running { Ok(()) } else { Err("the program does not run on".to_owned()) }
    }),
];

/// Returns the shell with a paused program and the box to type in: that of the empty row of Watch 1, or that of Quick Watch.
///
/// # Errors
///
/// Returns what could not be set up.
fn opened(state: &str) -> Result<CompletionShell, String> {
    let mut shell = CompletionShell::paused()?;
    if state == QUICK_WATCH {
        shell.open_quick_watch("")?;
    }
    Ok(shell)
}

/// Returns what the status bar says.
fn status(shell: &CompletionShell) -> String {
    shell.watched.shell.context.read(StatusMessage::text).to_string()
}

/// Covers VARIABLES-137 with IMMEDIATE-030 and IMMEDIATE-034: the first letter, which also opens the box of the empty row, asks once at the place of the pause,
/// further ones filter, and a period asks for the members. The debugger is asked nothing.
#[test]
fn typing_when_paused_should_open_the_list_and_run_nothing() {
    for state in [WATCH, QUICK_WATCH] {
        // Arrange
        let mut shell = opened(state).expect("the box can be typed in");
        let before = shell.watched.shell.state(state).get("completionList").cloned();

        // Act
        shell.type_text("d");
        let of_letter = shell.marked_row(state);
        shell.type_text("ep");
        let of_word = (shell.marked_row(state), shell.list_in(state).get("span").cloned());
        shell.type_text(".");

        // Assert
        let place = place_of_pause();
        assert_eq!(before, Some(Value::Null), "{state}: the state says that no list is open");
        assert_eq!(of_letter, Some(("delta".to_owned(), false)), "{state}");
        assert_eq!(of_word, (Some(("depth".to_owned(), false)), Some(json!({"start": 0, "end": 3}))), "{state}");
        assert_eq!(shell.asked(), [("d".to_owned(), 1, place), ("dep.".to_owned(), 4, place)], "{state}");
        assert_eq!(shell.text_in_box(state).as_deref(), Some("dep."), "{state}");
        assert_eq!(evaluated(&shell.program), Vec::<String>::new(), "{state}");
    }
}

/// Covers VARIABLES-137: Tab takes the outlined row in place of the word at the caret and leaves the box open with the keyboard, and one step of Undo takes
/// that back.
#[test]
fn tab_when_the_list_is_open_should_take_the_row_as_one_step() {
    for state in [WATCH, QUICK_WATCH] {
        // Arrange
        let mut shell = opened(state).expect("the box can be typed in");
        shell.type_text("1+dep");

        // Act
        shell.press("tab");
        let taken = (shell.text_in_box(state), shell.list_in(state));
        shell.press("ctrl-z");
        let taken_back = shell.text_in_box(state);
        shell.press("ctrl-y");
        shell.type_text("!");

        // Assert
        assert_eq!(taken, (Some("1+depth".to_owned()), Value::Null), "{state}");
        assert_eq!(taken_back.as_deref(), Some("1+dep"), "{state}");
        assert_eq!(shell.text_in_box(state).as_deref(), Some("1+depth!"), "{state}: the caret is behind what was taken");
        assert_eq!(evaluated(&shell.program), Vec::<String>::new(), "{state}");
    }
}

/// Covers VARIABLES-137: Enter takes a row that was chosen and leaves the box open. Without a chosen row it adds the watch, once.
#[test]
fn enter_when_the_list_is_open_should_take_a_chosen_row_or_else_add_the_watch_once() {
    // Arrange
    let mut shell = opened(WATCH).expect("the box can be typed in");
    shell.type_text("de");

    // Act
    shell.press("down down up down");
    let chosen = shell.marked_row(WATCH);
    shell.press("enter");
    let taken = (shell.typed(), shell.watched.names());
    shell.press("enter");
    let added = (shell.typed(), shell.watched.names());
    shell.type_text("am");
    let is_open = !shell.list_in(WATCH).is_null();
    shell.press("enter");

    // Assert
    assert_eq!(chosen, Some(("depth".to_owned(), true)));
    assert_eq!(taken, (Some("depth".to_owned()), Vec::new()));
    assert_eq!(added, (None, vec!["depth".to_owned()]));
    assert!(is_open && shell.list_in(WATCH).is_null());
    assert_eq!((shell.typed(), shell.watched.names()), (None, vec!["depth".to_owned(), "am".to_owned()]));
}

/// Covers VARIABLES-137 with VARIABLES-123: in Quick Watch Enter without a chosen row evaluates once, and the dialog stays open.
#[test]
fn enter_when_the_list_is_open_in_quick_watch_should_evaluate_once() {
    // Arrange
    let mut shell = opened(QUICK_WATCH).expect("the dialog opens");
    shell.watched.knows_variable("depth", &["4", "5"]);
    shell.type_text("depth");
    let is_open = !shell.list_in(QUICK_WATCH).is_null();

    // Act
    shell.press("enter");
    shell.watched.settle();

    // Assert
    assert!(is_open && shell.list_in(QUICK_WATCH).is_null());
    assert_eq!(count_of(&shell.program, "depth"), 1);
    assert_eq!(shell.watched.shell.names(QUICK_WATCH), ["depth"]);
}

/// Covers VARIABLES-137 with VARIABLES-112 and VARIABLES-123: the first Esc closes the list, or gives up the one that is awaited, and only the next one the box
/// or the dialog.
#[test]
fn escape_when_a_list_is_open_or_awaited_should_leave_the_box_the_first_time() {
    for (state, is_awaited) in [(WATCH, false), (WATCH, true), (QUICK_WATCH, false), (QUICK_WATCH, true)] {
        // Arrange
        let mut shell = opened(state).expect("the box can be typed in");
        if is_awaited {
            shell.language.hold_input_completions();
        }
        shell.type_text("de");

        // Act
        shell.press("escape");
        let after_first = (shell.text_in_box(state), shell.list_in(state));
        if is_awaited {
            shell.language.answer_input_completion(0);
            shell.settle();
        }
        let late = shell.list_in(state);
        shell.press("escape");

        // Assert
        assert_eq!(after_first, (Some("de".to_owned()), Value::Null), "{state}, {is_awaited}");
        assert_eq!(late, Value::Null, "{state}, {is_awaited}: the late answer opens a list");
        assert_eq!(shell.text_in_box(state), None, "{state}, {is_awaited}");
    }
}

/// Covers VARIABLES-137 with IMMEDIATE-035: punctuation takes a row that was chosen, and nothing when it only has the outline.
#[test]
fn typing_punctuation_when_a_row_was_chosen_should_take_it_first() {
    for (keys, expected) in [("down", "depth."), ("", "dep.")] {
        // Arrange
        let mut shell = opened(WATCH).expect("the box can be typed in");
        shell.type_text("dep");
        shell.press(keys);

        // Act
        shell.type_text(".");

        // Assert
        assert_eq!(shell.typed().as_deref(), Some(expected));
        assert_eq!(shell.asked().last().map(|(input, _, _)| input.as_str()), Some(expected));
    }
}

/// Covers VARIABLES-137: a click on a row chooses it and a double click takes it. The box keeps the keyboard.
#[test]
fn click_when_the_list_is_open_should_leave_the_box_open_with_the_keyboard() {
    for state in [WATCH, QUICK_WATCH] {
        // Arrange
        let mut shell = opened(state).expect("the box can be typed in");
        shell.type_text("de");

        // Act
        press_on(&mut shell.window, "completion-row-1", MouseButton::Left, 1);
        shell.settle();
        let clicked = (shell.marked_row(state), shell.text_in_box(state));
        press_on(&mut shell.window, "completion-row-1", MouseButton::Left, 2);
        shell.settle();
        let taken = shell.text_in_box(state);
        shell.type_text("+");

        // Assert
        assert_eq!(clicked, (Some(("depth".to_owned(), true)), Some("de".to_owned())), "{state}");
        assert_eq!((taken.as_deref(), shell.text_in_box(state).as_deref()), (Some("depth"), Some("depth+")), "{state}");
    }
}

/// Covers VARIABLES-137 with IMMEDIATE-034: the list closes, and the request for one ends, with the box, the keyboard, the call and the pause. An answer that
/// comes afterwards opens nothing.
#[test]
fn list_when_something_ends_it_should_close_and_take_no_late_answer() {
    for (case, keeps_box, end) in ENDS {
        for is_awaited in [false, true] {
            // Arrange
            let mut shell = opened(WATCH).expect("the box can be typed in");
            if is_awaited {
                shell.language.hold_input_completions();
            }
            shell.type_text("1+dep");
            let was_open = !shell.list_in(WATCH).is_null();

            // Act
            end(&mut shell).expect(case);
            let after = shell.list_in(WATCH);
            if is_awaited {
                shell.language.answer_input_completion(0);
            }
            shell.settle();

            // Assert
            assert_eq!(was_open, !is_awaited, "{case}");
            assert_eq!((after, shell.list_in(WATCH)), (Value::Null, Value::Null), "{case}, awaited: {is_awaited}");
            assert_eq!(shell.typed().is_some(), keeps_box, "{case}, awaited: {is_awaited}");
        }
    }
}

/// Covers VARIABLES-137: an answer for the box of one row does not come into that of another one in the same window.
#[test]
fn late_answer_when_the_box_is_in_another_row_should_open_nothing() {
    // Arrange
    let mut shell = opened(WATCH).expect("the box can be typed in");
    shell.watched.knows_variable("delta", &["2"]);
    shell.watched.add("delta");
    shell.language.hold_input_completions();
    shell.type_text("de");
    let row = shell.watched.id_of("delta");

    // Act
    shell.watched.shell.run("watch.edit", &[("row", &row), ("window", "watch-1")]);
    shell.language.answer_input_completion(0);
    shell.settle();

    // Assert
    assert_eq!((shell.typed().as_deref(), shell.list_in(WATCH)), (Some("delta"), Value::Null));
}

/// Covers VARIABLES-137: with a box in two windows the list is that of the one with the keyboard, also after a click into the other one.
#[test]
fn typing_when_two_windows_have_a_box_should_complete_in_the_one_with_the_keyboard() {
    // Arrange
    let mut shell = opened(WATCH).expect("the box can be typed in");
    shell.type_text("de");
    shell.watched.shell.run("view.watch-2", &[]);
    shell.settle();

    // Act
    shell.type_text("am");
    let lists = [WATCH, SECOND_WATCH].map(|state| !shell.list_in(state).is_null());
    shell.press("tab");

    // Assert
    assert_eq!(lists, [false, true]);
    assert_eq!((shell.typed().as_deref(), shell.text_in_box(SECOND_WATCH).as_deref()), (Some("de"), Some("amount")));
}

/// Covers VARIABLES-137 with COMPLETION-010 and COMPLETION-011: Ctrl+Space finishes the word when one name fits, and Ctrl+J lists all names.
#[test]
fn keys_that_ask_when_a_word_is_begun_should_finish_it_or_open_the_list() {
    for state in [WATCH, QUICK_WATCH] {
        // Arrange
        let mut shell = opened(state).expect("the box can be typed in");
        shell.type_text("dep");
        shell.press("escape ctrl-j");
        let listed = shell.marked_row(state);
        shell.press("escape");

        // Act
        shell.press("ctrl-space");

        // Assert
        assert_eq!(listed, Some(("depth".to_owned(), false)), "{state}");
        assert_eq!((shell.text_in_box(state).as_deref(), shell.list_in(state)), (Some("depth"), Value::Null), "{state}");
    }
}

/// Covers VARIABLES-137 with IMMEDIATE-034: without a paused program typing goes on as before and says nothing, and the commands say why there is no list.
#[test]
fn typing_when_the_program_is_not_paused_should_open_no_list() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.program.exit(0);
    let is_over = shell.watched.shell.wait_until(|waiting| waiting.state("debug.session").get("state") != Some(&json!("paused")));
    shell.watched.shell.run("view.watch-1", &[]);
    shell.settle();
    let before = status(&shell);

    // Act
    shell.type_text("de");
    let said_by_typing = status(&shell);
    let refusals = COMMANDS.map(|command| shell.watched.shell.refusal(command, &[("window", "watch-1")]));

    // Assert
    assert!(is_over);
    assert_eq!((shell.typed().as_deref(), shell.asked().len(), shell.list_in(WATCH)), (Some("de"), 0, Value::Null));
    assert_eq!(said_by_typing, before);
    assert!(refusals.iter().all(|reason| reason.contains("not paused")), "{refusals:?}");
}

/// Covers VARIABLES-137: the commands refuse where there is no box of an expression, and that of a value has no list.
#[test]
fn asking_when_there_is_no_box_of_an_expression_should_say_so() {
    // Arrange
    let mut shell = opened(WATCH).expect("the box can be typed in");
    shell.watched.knows_settable("depth", "int", &["4"]);
    shell.watched.add("depth");
    let without_box = COMMANDS.map(|command| shell.watched.shell.refusal(command, &[("window", "watch-1")]));

    // Act
    shell.watched.run_on_row("variables.edit-value", "depth");
    shell.type_text("de");
    let in_value = COMMANDS.map(|command| shell.watched.shell.refusal(command, &[("window", "watch-1")]));

    // Assert
    assert!(without_box.iter().chain(&in_value).all(|reason| !reason.is_empty()), "{without_box:?} {in_value:?}");
    assert_eq!((shell.typed().as_deref(), shell.asked().len()), (Some("de"), 0));
}

/// Covers VARIABLES-137 with COMPLETION-012: deleting filters the open list, and opens one only when the user wants that.
#[test]
fn backspace_when_no_list_is_open_should_follow_the_setting() {
    for wants_list in [false, true] {
        // Arrange
        let mut shell = opened(WATCH).expect("the box can be typed in");
        let setting = Setting { name: "completion-list.show-after-deleting", default: Value::Null, description: "" };
        shell.watched.shell.context.update(|app| SettingsRegistry::set(app, &setting, json!(wants_list)));
        shell.type_text("dept");
        shell.press("backspace backspace");
        let filtered = shell.list_in(WATCH).get("filterText").cloned();

        // Act
        shell.press("escape backspace");

        // Assert
        assert_eq!(filtered, Some(json!("de")), "{wants_list}");
        assert_eq!((shell.typed().as_deref(), !shell.list_in(WATCH).is_null()), (Some("d"), wants_list));
    }
}

/// Covers VARIABLES-137 with IMMEDIATE-027: no state tells an agent of the list, or that there is none, and no command acts on it for one, with every
/// permission that it could need.
#[test]
fn agent_when_a_person_has_a_list_open_should_neither_read_nor_use_it() {
    for state in [WATCH, QUICK_WATCH] {
        // Arrange
        let mut shell = opened(state).expect("the box can be typed in");
        let permissions = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name];
        shell.watched.shell.connect_agent(&permissions);
        let without_list = shell.watched.shell.state_for_agent(state);
        shell.type_text("de");
        let before = (shell.marked_row(state), shell.text_in_box(state));

        // Act
        let read = shell.watched.shell.state_for_agent(state);
        let everything = shell.watched.shell.states_for_agent();
        for command in LIST_COMMANDS {
            run_as_agent(&shell.watched, &permissions, command, &[("rows", "1")]);
        }
        let asked = COMMANDS.map(|command| failure(&run_as_agent(&shell.watched, &permissions, command, &[])));
        shell.settle();

        // Assert
        assert!(before.0.is_some(), "{state}: no list is open");
        assert_eq!((without_list.get("completionList"), read.get("completionList")), (None, None), "{state}");
        assert!(!everything.values().any(|told| told.contains("delta")), "{state}: a state tells what is in the list");
        assert!(asked.iter().all(|reason| reason.contains("Only the user")), "{state}: {asked:?}");
        assert_eq!((shell.marked_row(state), shell.text_in_box(state)), before, "{state}: an agent changed something");
    }
}

/// Covers VARIABLES-137 with VARIABLES-131: a box that an agent opens and fills opens no list.
#[test]
fn edit_when_an_agent_opens_the_box_should_open_no_list() {
    // Arrange
    let shell = opened(WATCH).expect("the box can be typed in");
    let permissions = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name];

    // Act
    let outcome = run_as_agent(&shell.watched, &permissions, "watch.edit", &[("row", "new"), ("text", "d"), ("window", "watch-1")]);
    shell.settle();

    // Assert
    assert_eq!((outcome, shell.typed().as_deref()), (CommandOutcome::Completed, Some("d")));
    assert_eq!((shell.asked().len(), shell.list_in(WATCH)), (0, Value::Null));
}

/// Returns where the list and the element `beside`, which is as high as the box or a part of it, are in the window of `shell`.
fn places(shell: &mut CompletionShell, beside: &'static str) -> (Bounds<Pixels>, Bounds<Pixels>) {
    (bounds_of(&mut shell.window, "completion-list"), bounds_of(&mut shell.window, beside))
}

/// Covers VARIABLES-137 with COMPLETION-101: the list opens below the box where there is room, and else above it, whole in the window. It stands at the word,
/// and at the edge of the box while the word begins further to the left than can be seen.
#[test]
fn list_when_it_opens_should_stand_at_the_word_beside_the_box() {
    // Arrange
    let mut in_dialog = opened(QUICK_WATCH).expect("the dialog opens");
    let mut in_window = opened(WATCH).expect("the box can be typed in");
    let area = in_window.window.update(|window, _| window.viewport_size());

    // Act
    in_dialog.type_text("d");
    let (dialog_list, arrow) = places(&mut in_dialog, "quick-watch-arrow");
    let values = bounds_of(&mut in_dialog.window, "quick-watch-list");
    in_window.type_text("1 + d");
    let (list, text_box) = places(&mut in_window, "watch-1-row-0-text-box");
    in_dialog.press("escape");
    in_dialog.type_text(&" + 1".repeat(60));
    in_dialog.type_text(" + d");
    let (at_the_end, _) = places(&mut in_dialog, "quick-watch-arrow");

    // Assert
    assert!(dialog_list.top() >= arrow.bottom() - px(1.0), "{dialog_list:?} is not below {arrow:?}");
    assert!(dialog_list.left() < values.left() + px(20.0), "{dialog_list:?} {values:?}");
    assert!(at_the_end.left() > values.center().x && at_the_end.left() < arrow.right(), "{at_the_end:?} {arrow:?}");
    let is_beside = list.top() >= text_box.bottom() - px(1.0) || list.bottom() <= text_box.top() + px(1.0);
    assert!(is_beside && list.bottom() <= area.height && list.left() > text_box.left(), "{list:?} {text_box:?}");
}

/// Covers VARIABLES-137 with COMPLETION-101: in a row near the lower edge of the window the list opens above the box.
#[test]
fn list_when_the_box_is_at_the_lower_edge_should_open_above_it() {
    // Arrange
    let mut shell = opened(WATCH).expect("the box can be typed in");
    for number in 0..15 {
        let name = format!("own{number}");
        shell.watched.knows_variable(&name, &["1"]);
        shell.type_text(&name);
        shell.press("enter");
        shell.watched.settle();
    }

    // Act
    shell.type_text("d");
    let (list, text_box) = places(&mut shell, "watch-1-row-15-text-box");

    // Assert
    assert!(list.bottom() <= text_box.top() + px(1.0) && list.top() >= px(0.0), "{list:?} is not above {text_box:?}");
}

/// Covers VARIABLES-137 with VARIABLES-030 of the docking: in a Watch that has a window of its own the list opens there, and its keys work.
#[test]
fn typing_when_the_watch_is_undocked_should_open_the_list_in_its_window() {
    // Arrange
    let mut shell = opened(WATCH).expect("the box can be typed in");
    let place = [("toolWindow", "watch-1"), ("x", "2100"), ("y", "40"), ("width", "500"), ("height", "400")];
    let floated = shell.watched.shell.run("window.float", &place);
    shell.type_in_last_window().expect("the Watch has a window");
    shell.watched.shell.run("view.watch-1", &[]);
    shell.settle();

    // Act
    shell.type_text("dep");
    let is_drawn = shell.window.debug_bounds("completion-list").is_some();
    shell.press("tab");

    // Assert
    assert_eq!((floated, is_drawn), (CommandOutcome::Completed, true));
    assert_eq!((shell.typed().as_deref(), shell.list_in(WATCH)), (Some("depth"), Value::Null));
}

/// Covers VARIABLES-137 with IMMEDIATE-033 and COMPLETION-186: when the language service fails or is gone, typing goes on and says nothing.
#[test]
fn typing_when_the_language_service_is_gone_should_go_on_without_a_list() {
    // Arrange
    let mut shell = opened(WATCH).expect("the box can be typed in");
    shell.language.hold_input_completions();
    let before = status(&shell);
    shell.type_text("d");

    // Act
    shell.language.answer_input_completion_with(0, Err(LanguageServiceError::Unavailable { reason: "the host is gone".to_owned() }));
    shell.settle();
    shell.press("enter");

    // Assert
    assert_eq!((status(&shell), shell.list_in(WATCH)), (before, Value::Null));
    assert_eq!((shell.typed(), shell.watched.names()), (None, vec!["d".to_owned()]));
}
