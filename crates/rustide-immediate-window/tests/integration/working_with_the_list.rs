//! Integration tests for the open completion list of the last line: its rows, the keys, the mouse, taking a row, and what an agent has of it (IMMEDIATE-007,
//! IMMEDIATE-027 and IMMEDIATE-035 to IMMEDIATE-037).

use std::collections::BTreeSet;

use gpui::Modifiers;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin};
use rustide_language::{CompletionDescription, CompletionInsertion, CompletionItem, CompletionItemId, DescriptionPart};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{
    completion_shell::{CompletionShell, chosen, garden_items, outlined},
    immediate_shell::{SHEET, evaluated, line},
};

/// The setting of the mode that lists open in (COMPLETION-080).
const DEFAULT_MODE: &str = "completion-list.default-mode";

/// Covers IMMEDIATE-035: whatever mode the user chose, no row is chosen after a typed or a deleted character, and punctuation takes nothing.
#[test]
fn typing_when_the_list_is_open_should_only_outline_a_row_in_every_mode() {
    for mode in ["automatic", "tab-only"] {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.choose_setting(DEFAULT_MODE, json!(mode));

        // Act
        let marked = ["d", "e", "p"].map(|typed| {
            shell.type_text(typed);
            shell.marked_row()
        });
        shell.press("down backspace");
        let after_deleting = shell.marked_row();
        shell.type_text("(");

        // Assert
        assert_eq!(marked, [Some(outlined("delta")), Some(outlined("delta")), Some(outlined("depth"))], "{mode}");
        assert_eq!(after_deleting.map(|(_, is_outlined)| is_outlined), Some(true), "{mode}");
        assert_eq!(shell.shell.last_line(), "de(", "{mode}");
    }
}

/// Covers IMMEDIATE-035 with COMPLETION-066: punctuation takes a row that was chosen, and a period then opens the next list.
#[test]
fn typing_punctuation_when_a_row_was_chosen_should_take_it() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.type_text("dep");
    shell.press("down");

    // Act
    shell.type_text(".");

    // Assert
    assert_eq!(shell.shell.last_line(), "depth.");
    assert_eq!(shell.asked().last().map(|(input, caret, _)| (input.as_str(), *caret)), Some(("depth.", 6)));
    assert_eq!(evaluated(&shell.program), Vec::<String>::new());
}

/// Covers IMMEDIATE-035 with IMMEDIATE-006: Down and Up belong to the open list, whose outlined row the first of them chooses. Without a list they are the
/// history.
#[test]
fn down_and_up_when_the_list_is_open_should_choose_rows_and_leave_the_history_alone() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.shell.enter("name");
    shell.type_text("de");

    // Act
    let marked = ["down", "down", "up"].map(|key| {
        shell.press(key);
        shell.marked_row()
    });
    let while_open = shell.shell.last_line();
    shell.press("escape");
    shell.press("up");

    // Assert
    assert_eq!(marked, [Some(chosen("delta")), Some(chosen("depth")), Some(chosen("delta"))]);
    assert_eq!((while_open.as_str(), shell.shell.last_line().as_str()), ("de", "name"));
}

/// Covers IMMEDIATE-035 with COMPLETION-061: Page Down and Page Up go through a long list by more than a row, and the first shown row follows.
#[test]
fn page_down_and_page_up_when_the_list_is_long_should_move_by_pages() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    let template = garden_items().into_iter().next().expect("there are items");
    let long = (0_u32..40).map(|number| {
        let text = format!("item{number:02}");
        CompletionItem {
            id: CompletionItemId::new(number),
            display_text: text.clone(),
            filter_text: text.clone(),
            sort_text: text.clone(),
            insertion: CompletionInsertion::Text(text),
            ..template.clone()
        }
    });
    shell.language.offer_completions(long.collect());
    shell.type_text("i");
    let position = |open: &CompletionShell| {
        let list = open.list();
        let index = list.pointer("/selection/index").and_then(Value::as_u64);
        (index, list.get("firstVisibleRow").and_then(Value::as_u64))
    };

    // Act
    shell.press("down");
    let first = position(&shell);
    shell.press("pagedown pagedown");
    let further = position(&shell);
    shell.press("pageup pageup");

    // Assert
    assert_eq!(first, (Some(0), Some(0)));
    assert!(further.0 > Some(2) && further.1 > first.1, "{further:?}");
    assert_eq!((position(&shell).0, shell.shell.last_line().as_str()), (Some(0), "i"));
}

/// Covers IMMEDIATE-035: Tab takes the outlined or the chosen row in place of the whole word, with the caret behind it. Nothing is run and the history stays.
#[test]
fn tab_when_the_list_is_open_should_put_the_row_in_place_of_the_word() {
    let cases = [
        ("the outlined row", "", "dep", "tab", "depth!"),
        ("a chosen row", "", "de", "down down tab", "depth!"),
        ("behind other text", "1 + ", "dep", "tab", "1 + depth!"),
        ("a name of a namespace that is not imported", "", "deb", "tab", "System.Diagnostics.Debug!"),
    ];

    for (case, before, typed, keys, expected) in cases {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        shell.shell.enter("name");
        shell.put(before);
        shell.type_text(typed);

        // Act
        shell.press(keys);
        let is_closed = shell.list().is_null();
        shell.type_text("!");

        // Assert
        assert_eq!((shell.shell.last_line().as_str(), is_closed), (expected, true), "{case}");
        assert_eq!((evaluated(&shell.program), shell.shell.lines().len()), (vec!["name".to_owned()], 2), "{case}: taking a row runs something");
        shell.put("");
        shell.press("up");
        assert_eq!(shell.shell.last_line(), "name", "{case}: the row is in the history");
    }
}

/// Covers IMMEDIATE-035 with COMPLETION-065: a word that goes on behind the caret is replaced as a whole.
#[test]
fn tab_when_the_caret_is_inside_the_word_should_replace_the_whole_word() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.put("depot + 1");
    shell.press("home right right right ctrl-j");

    // Act
    shell.press("down");
    let marked = shell.marked_row();
    shell.shell.run("completion.select-item", &[("index", &shell.rows().iter().position(|row| row == "depth").unwrap_or_default().to_string())]);
    shell.press("tab");
    shell.type_text("!");

    // Assert
    assert!(marked.is_some(), "no list is open");
    assert_eq!(shell.shell.last_line(), "depth! + 1");
}

/// Covers IMMEDIATE-007 and IMMEDIATE-035: one Enter runs the line while no row was chosen, and the list is gone.
#[test]
fn enter_when_no_row_was_chosen_should_close_the_list_and_run_the_line_as_typed() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.type_text("depth");
    let marked = shell.marked_row();

    // Act
    shell.press("enter");
    let has_answer = shell.shell.wait_for_the_answer();

    // Assert
    assert_eq!((marked, has_answer), (Some(outlined("depth")), true));
    assert_eq!((shell.shell.lines(), shell.list()), (vec![line("depth", "input"), line("4", "answer")], Value::Null));
}

/// Covers IMMEDIATE-035: Enter takes a chosen row and does not run the line. The next one runs it.
#[test]
fn enter_when_a_row_was_chosen_should_take_it_and_run_the_line_only_the_next_time() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.type_text("dep");
    shell.press("down");

    // Act
    shell.press("enter");
    let after_first = (shell.shell.last_line(), shell.list(), evaluated(&shell.program));
    shell.press("enter");
    let has_answer = shell.shell.wait_for_the_answer();

    // Assert
    assert_eq!((after_first, has_answer), (("depth".to_owned(), Value::Null, Vec::new()), true));
    assert_eq!(evaluated(&shell.program), ["depth"]);
}

/// Covers IMMEDIATE-035 with IMMEDIATE-006: the first Esc closes the list, or gives up the one that is awaited, and leaves the text. The next empties the line.
#[test]
fn escape_when_a_list_is_open_or_awaited_should_leave_the_text_the_first_time() {
    for is_awaited in [false, true] {
        // Arrange
        let mut shell = CompletionShell::paused().expect("the program pauses");
        if is_awaited {
            shell.language.hold_input_completions();
        }
        shell.type_text("d");
        let asked = shell.asked().len();

        // Act
        let texts = [(); 2].map(|()| {
            shell.press("escape");
            (shell.shell.last_line(), shell.list())
        });

        // Assert
        assert_eq!(asked, 1, "awaited: {is_awaited}");
        assert_eq!(texts, [("d".to_owned(), Value::Null), (String::new(), Value::Null)], "awaited: {is_awaited}");
    }
}

/// Covers IMMEDIATE-035 with COMPLETION-063 and COMPLETION-083: the list is drawn in the window without covering the caret. A click chooses a row, and what a
/// double click runs takes it.
#[test]
fn clicking_when_the_list_is_open_should_choose_a_row_and_then_take_it() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.type_text("de");
    let drawn = ["completion-list", "completion-row-1", "immediate-caret"].map(|name| shell.window.debug_bounds(name));
    let [Some(list), Some(row), Some(caret)] = drawn else { panic!("the list, its second row and the caret are drawn: {drawn:?}") };

    // Act
    shell.window.simulate_click(row.center(), Modifiers::none());
    shell.settle();
    let after_click = (shell.marked_row(), shell.shell.last_line());
    shell.shell.run("completion.commit-item", &[("index", "1")]);

    // Assert
    assert!(!list.intersects(&caret), "the list {list:?} covers the caret {caret:?}");
    assert_eq!(after_click, (Some(chosen("depth")), "de".to_owned()));
    assert_eq!((shell.shell.last_line().as_str(), shell.list(), evaluated(&shell.program)), ("depth", Value::Null, Vec::new()));
}

/// Covers IMMEDIATE-036: the commands of the editor's list act on that of the sheet while a person has it open.
#[test]
fn completion_commands_when_the_list_of_the_sheet_is_open_should_act_on_it() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    shell.type_text("d");
    let all = shell.rows();

    // Act
    shell.shell.run("completion.filter-classes", &[]);
    let of_classes = shell.rows();
    shell.shell.run("completion.filter-classes", &[]);
    shell.shell.run("completion.select-next", &[]);
    let after_choosing = shell.marked_row();
    shell.shell.run("completion.commit", &[]);

    // Assert
    assert!(all.contains(&"depth".to_owned()) && !of_classes.contains(&"depth".to_owned()), "{all:?}, of classes {of_classes:?}");
    assert_eq!((after_choosing, shell.shell.last_line().as_str()), (Some(chosen("delta")), "delta"));
}

/// Covers IMMEDIATE-035 with COMPLETION-140: the marked row is described.
#[test]
fn typing_when_a_row_stays_marked_should_describe_it() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    let depth = garden_items().into_iter().find(|item| item.display_text == "depth").expect("the language offers it");
    let description = CompletionDescription { parts: vec![DescriptionPart { text: "(local) int depth".to_owned(), classification: None }] };
    shell.language.describe_item(depth.id, description);

    // Act
    shell.type_text("dep");
    shell.wait_for_description();

    // Assert
    let described: Vec<_> = shell.language.describe_calls().into_iter().map(|(_, item)| item).collect();
    assert_eq!(described, [depth.id]);
    assert_eq!(shell.list().pointer("/description/parts/0/text"), Some(&json!("(local) int depth")));
}

/// Covers IMMEDIATE-027, IMMEDIATE-036 and IMMEDIATE-037: an agent with the permissions runs an input while a person has the list open. The line and the list
/// stay, and the state has no word of the list for the agent, also when none is open.
#[test]
fn list_when_an_agent_works_in_the_sheet_should_stay_and_not_be_told() {
    // Arrange
    let mut shell = CompletionShell::paused().expect("the program pauses");
    let permissions: BTreeSet<&'static str> = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name].into_iter().collect();
    let read = |read: &CompletionShell| {
        let part = StatePart::new(Some(0), Some(1_000));
        read.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), permissions.clone(), |agent_app| {
                StateRegistry::read_part(agent_app, SHEET, part).unwrap_or_default()
            })
        })
    };
    let of_none = read(&shell);
    shell.type_text("de");
    let before = shell.list();

    // Act
    let of_open = read(&shell);
    let arguments = CommandArguments::default().with("text", "name");
    shell.shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), permissions.clone(), |agent_app| {
            CommandDispatcher::run(CommandId::new("debug.evaluate-immediate"), &arguments, agent_app)
        })
    });
    let has_answer = shell.shell.wait_for_the_answer();

    // Assert
    assert!(!before.is_null(), "no list is open");
    assert_eq!((of_none.get("completionList"), of_open.get("completionList")), (None, None));
    assert_eq!(of_open.get("lastLine"), Some(&json!("de")));
    assert_eq!((has_answer, evaluated(&shell.program)), (true, vec!["name".to_owned()]));
    assert_eq!((shell.list(), shell.shell.last_line().as_str()), (before, "de"));
}
