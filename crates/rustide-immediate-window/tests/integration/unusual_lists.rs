//! Integration tests for completion in the last line when something is unusual: where the caret is, what the language service answers, and what becomes of the
//! documents (IMMEDIATE-034 to IMMEDIATE-036).

use rustide_language::{CompletionInsertion, CompletionList};
use rustide_text::{ByteOffset, TextVersion};
use rustide_user_interface::{StatusMessage, active_document};
use serde_json::Value;

use crate::{
    completion_shell::{CompletionShell, PAUSED, garden_items, outlined, place_of},
    immediate_shell::evaluated,
};

/// Covers IMMEDIATE-034: a name that begins while the answer for a space is awaited is asked for by itself, because after the space there may be no list. The
/// letters behind it wait for that answer.
#[test]
fn typing_when_a_name_begins_while_an_answer_is_awaited_should_ask_for_the_name() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.language.hold_input_completions();
    shell.type_text("1 + ");
    let before = shell.asked().len();

    // Act
    shell.type_text("de");
    let asked = shell.asked().split_off(before);
    shell.language.answer_input_completion_with(before.saturating_sub(1), Ok(None));
    shell.language.answer_input_completion(before);
    shell.settle();

    // Assert
    assert_eq!(asked, [("1 + d".to_owned(), 5, place_of(PAUSED))]);
    assert_eq!(shell.marked_row(), Some(outlined("delta")));
}

/// Covers IMMEDIATE-036: the commands say why there is no list where nothing can be completed, and ask nothing.
#[test]
fn list_members_when_the_caret_is_at_no_input_should_say_why() {
    let cases = [("in front of the question mark", "? de", "home"), ("text is selected", "de", "shift-home"), ("above the last line", "de", "ctrl-home")];
    for (case, text, keys) in cases {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.shell.enter("name");
        shell.put(text);
        shell.press(keys);

        // Act
        let reason = shell.shell.refusal("immediate.list-members", &[]);

        // Assert
        assert!(reason.contains("caret"), "{case}: {reason:?}");
        assert_eq!((shell.asked(), shell.list(), shell.shell.last_line().as_str()), (Vec::new(), Value::Null, text), "{case}");
    }
}

/// Covers IMMEDIATE-034: a list whose word is not in the input is dropped, and the line stays.
#[test]
fn typing_when_the_word_of_the_list_is_not_in_the_input_should_open_nothing() {
    for (start, end) in [(3, 2), (0, 9), (9, 9), (1, 2)] {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.language.hold_input_completions();
        shell.type_text("é");
        let span = ByteOffset::new(start)..ByteOffset::new(end);

        // Act
        let list = CompletionList { version: TextVersion::default(), span, items: garden_items(), is_suggestion_mode_required: false };
        shell.language.answer_input_completion_with(0, Ok(Some(list)));
        shell.settle();

        // Assert
        assert_eq!((shell.list(), shell.shell.last_line().as_str()), (Value::Null, "é"), "{start}..{end}");
    }
}

/// Covers IMMEDIATE-035: a row whose text the last line cannot have is not taken, and the reason is told. The line and the list stay.
#[test]
fn taking_a_row_when_the_line_cannot_have_its_text_should_leave_the_line() {
    for insertion in [CompletionInsertion::Text("de\nlta".to_owned()), CompletionInsertion::Text("\u{202e}delta".to_owned()), CompletionInsertion::Complex] {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        let mut items = garden_items();
        for item in &mut items {
            item.insertion = insertion.clone();
        }
        shell.language.offer_completions(items);
        shell.type_text("de");
        let before = shell.list();

        // Act
        let reason = shell.shell.refusal("completion.commit", &[]);

        // Assert
        assert!(!reason.is_empty(), "{insertion:?}");
        assert_eq!((shell.list(), shell.shell.last_line().as_str()), (before, "de"), "{insertion:?}");

        // Act
        shell.press("down");
        shell.type_text(".");
        let status = shell.shell.context.read(StatusMessage::text);

        // Assert
        assert_eq!((status.as_str(), shell.shell.last_line().as_str()), (reason.as_str(), "de."), "{insertion:?}");

        // Act
        shell.put("dep");
        shell.shell.run("immediate.complete-word", &[]);
        shell.settle();

        // Assert
        assert_eq!((shell.shell.last_line().as_str(), evaluated(&shell.program).len()), ("dep", 0), "{insertion:?}");
    }
}

/// Covers IMMEDIATE-035: what is taken is not remembered, so that the lists of the editor, which an agent reads, tell nothing of it.
#[test]
fn taking_a_row_when_done_should_not_change_which_row_later_lists_mark() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.type_text("de");
    shell.press("down down tab");
    let taken = shell.shell.last_line();
    shell.put("");

    // Act
    shell.type_text("de");

    // Assert
    assert_eq!((taken.as_str(), shell.marked_row()), ("depth", Some(outlined("delta"))));
}

/// Covers IMMEDIATE-034: a document that is opened again during the pause has the place in the text that it has then.
#[test]
fn typing_when_the_document_was_closed_and_opened_again_should_ask_at_the_place() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    let path = shell.shell.context.read(active_document).map_or_default(|entry| entry.path().to_string_lossy().into_owned());
    shell.shell.run("file.close", &[]);
    shell.shell.run("file.open-file", &[("path", &path)]);
    shell.shell.run("view.immediate", &[]);

    // Act
    shell.type_text("d");

    // Assert
    assert_eq!(shell.asked(), [("d".to_owned(), 1, place_of(PAUSED))]);
}

/// Covers IMMEDIATE-034 and IMMEDIATE-008: a paste, a cut and an input of the history end the list, as a text of several characters does that is typed at once.
#[test]
fn changing_the_line_in_other_ways_when_the_list_is_open_should_close_it() {
    for (case, keys) in [("paste", "ctrl-v"), ("cut", "ctrl-a ctrl-x")] {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.shell.set_clipboard("ep");
        shell.type_text("d");
        let was_open = !shell.list().is_null();

        // Act
        shell.press(keys);

        // Assert
        assert_eq!((was_open, shell.list()), (true, Value::Null), "{case}");
    }
}
