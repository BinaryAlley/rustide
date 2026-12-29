//! Integration tests for typing, changing, removing, pasting and dragging in Watch 1 (VARIABLES-080, VARIABLES-083 to VARIABLES-085, VARIABLES-089,
//! VARIABLES-112, VARIABLES-113, VARIABLES-117, VARIABLES-122, VARIABLES-131, VARIABLES-132).

use std::time::Duration;

use gpui::{Bounds, ClipboardItem, Modifiers, MouseButton, Pixels, VisualTestContext, point, px};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::{EditTarget, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS, SolutionState, StatusMessage};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    variables_shell::{press_on, text_in, with_members},
    watch_shell::{SECOND_WATCH, WATCH, WatchShell, count_of, press_keys, run_as_agent, type_text},
};

/// How long the pointer rests until a tooltip is there.
const TOOLTIP_DELAY: Duration = Duration::from_secs(2);

/// Returns the shell without a session, with Watch 1 in a window that has the focus, and `expressions` in it.
///
/// # Errors
///
/// Returns what could not be set up.
fn opened(expressions: &[&str]) -> Result<(WatchShell, VisualTestContext), String> {
    let mut watched = WatchShell::new()?;
    for expression in expressions {
        watched.add(expression);
    }
    let window = show(&mut watched);
    Ok((watched, window))
}

/// Returns the shell with a paused program, with Watch 1 in a window that has the focus.
///
/// # Errors
///
/// Returns what could not be set up.
fn paused() -> Result<(WatchShell, VisualTestContext, FakeDebuggedProgram), String> {
    let (mut watched, program) = WatchShell::paused()?;
    let window = show(&mut watched);
    Ok((watched, window, program))
}

/// Opens the window of `watched` and gives Watch 1 the focus.
fn show(watched: &mut WatchShell) -> VisualTestContext {
    let window = watched.shell.open_window();
    watched.shell.run("view.watch-1", &[]);
    window.run_until_parked();
    window
}

/// Returns the text in the open text box of Watch 1, or `None` without one.
fn typed(watched: &WatchShell) -> Option<String> {
    watched.shell.state(WATCH).get("textBox").filter(|text_box| text_box.is_object()).map(|text_box| text_in(text_box, "text"))
}

/// Returns the row that the open text box of Watch 1 is in, or the empty text without one.
fn row_of_box(watched: &WatchShell) -> String {
    watched.shell.state(WATCH).get("textBox").map_or_default(|text_box| text_in(text_box, "row"))
}

/// Returns whether the empty row of Watch 1 is selected, or `None` while there is none.
fn is_empty_row_selected(watched: &WatchShell) -> Option<bool> {
    watched.shell.state(WATCH).get("emptyRow")?.get("isSelected")?.as_bool()
}

/// Returns the names of the selected watches of Watch 1.
fn selected(watched: &WatchShell) -> Vec<String> {
    watched.shell.rows(WATCH).iter().filter(|row| row.get("isSelected") == Some(&json!(true))).map(|row| text_in(row, "name")).collect()
}

/// Puts `text` on the clipboard.
fn put_on_clipboard(watched: &WatchShell, text: &str) {
    watched.shell.context.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
}

/// Returns where the element `selector` is.
#[expect(clippy::panic, reason = "a test cannot go on without the element")]
pub(crate) fn bounds_of(window: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn"))
}

/// Lets the pointer rest on the element `selector`, and returns whether a tooltip comes.
fn has_tooltip(window: &mut VisualTestContext, selector: &'static str) -> bool {
    window.simulate_mouse_move(point(px(1.0), px(1.0)), None, Modifiers::none());
    window.run_until_parked();
    let place = bounds_of(window, selector).center();
    window.simulate_mouse_move(place, None, Modifiers::none());
    window.executor().advance_clock(TOOLTIP_DELAY);
    window.run_until_parked();
    window.debug_bounds("tooltip").is_some()
}

/// Drags the row of Watch 1 at `from` to a place just inside the upper edge of the row at `to`, without releasing the button.
fn drag_row(window: &mut VisualTestContext, from: &'static str, to: &'static str) {
    let start = bounds_of(window, from).center();
    let target = bounds_of(window, to);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(start + point(px(6.0), px(0.0)), Some(MouseButton::Left), Modifiers::none());
    window.simulate_mouse_move(point(start.x, target.top() + px(2.0)), Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
}

/// Covers VARIABLES-080: in a window without expressions the empty row is selected, the first character opens its box and stands in it, and Enter adds the
/// expression and selects the empty row again, so that several can be typed one after the other.
#[test]
fn typing_when_the_empty_row_is_selected_should_add_one_after_the_other() {
    // Arrange
    let (watched, mut window) = opened(&[]).expect("the window opens");
    let at_first = is_empty_row_selected(&watched);

    // Act
    type_text(&mut window, "bas");
    let (in_box, row) = (typed(&watched), row_of_box(&watched));
    let while_typing = watched.names();
    press_keys(&mut window, "enter");
    let after_enter = (typed(&watched), is_empty_row_selected(&watched), selected(&watched));
    type_text(&mut window, "weight * 2");
    press_keys(&mut window, "enter");

    // Assert
    assert_eq!((at_first, in_box.as_deref(), row.as_str()), (Some(true), Some("bas"), "new"));
    assert_eq!(while_typing, Vec::<String>::new());
    assert_eq!(after_enter, (None, Some(true), Vec::new()));
    assert_eq!(watched.names(), ["bas", "weight * 2"]);
}

/// Covers VARIABLES-080 and VARIABLES-131: Esc leaves the box and adds nothing, and so does Enter in an empty one. The list has the keyboard again then.
#[test]
fn escape_when_something_is_typed_should_add_nothing() {
    // Arrange
    let (watched, mut window) = opened(&["one"]).expect("the window opens");
    press_keys(&mut window, "end");

    for keys in ["escape", "backspace backspace enter"] {
        // Act
        type_text(&mut window, "ab");
        let in_box = typed(&watched);
        press_keys(&mut window, keys);

        // Assert
        assert_eq!((in_box.as_deref(), typed(&watched)), (Some("ab"), None), "{keys}");
        assert_eq!((watched.names(), is_empty_row_selected(&watched)), (vec!["one".to_owned()], Some(true)), "{keys}");
    }
    press_keys(&mut window, "up");
    assert_eq!(selected(&watched), ["one"]);
}

/// Covers VARIABLES-083 and VARIABLES-112: F2, Enter and a double click on the name open the box with the whole expression selected, so that typing replaces
/// it, and Enter evaluates the new one at the same place.
#[test]
fn edit_when_a_watch_is_selected_should_replace_its_expression() {
    // Arrange
    let (watched, mut window) = opened(&["one", "two", "three"]).expect("the window opens");

    for (keys, before, after) in [("f2", "two", "four"), ("enter", "four", "five"), ("", "five", "six")] {
        // Act
        press_on(&mut window, "watch-1-row-1", MouseButton::Left, 1);
        if keys.is_empty() {
            press_on(&mut window, "watch-1-row-1-name-text", MouseButton::Left, 2);
        } else {
            press_keys(&mut window, keys);
        }
        let in_box = typed(&watched);
        type_text(&mut window, after);
        press_keys(&mut window, "enter");

        // Assert
        assert_eq!(in_box.as_deref(), Some(before), "{keys}");
        assert_eq!((watched.names(), selected(&watched)), (["one", after, "three"].map(str::to_owned).to_vec(), vec![after.to_owned()]), "{keys}");
    }
}

/// Covers VARIABLES-083 and VARIABLES-112: Esc leaves the old expression, and an emptied box removes the watch.
#[test]
fn edit_when_the_box_is_left_or_emptied_should_keep_or_remove_the_watch() {
    // Arrange
    let (watched, mut window) = opened(&["one", "two"]).expect("the window opens");
    press_on(&mut window, "watch-1-row-0", MouseButton::Left, 1);

    // Act
    press_keys(&mut window, "f2 x escape");
    let after_escape = watched.names();
    press_keys(&mut window, "f2 backspace enter");

    // Assert
    assert_eq!(after_escape, ["one", "two"]);
    assert_eq!((watched.names(), typed(&watched), selected(&watched)), (vec!["two".to_owned()], None, vec!["two".to_owned()]));
}

/// Covers VARIABLES-131: Enter with the expression as it was runs no code again.
#[test]
fn apply_when_the_expression_is_the_same_should_evaluate_nothing() {
    // Arrange
    let (watched, mut window, program) = paused().expect("the program is paused");
    watched.knows_call("Count()", &["1", "2"]);
    watched.add("Count()");
    let (id, count) = (watched.id_of("Count()"), count_of(&program, "Count()"));

    // Act
    press_keys(&mut window, "f2 enter");
    watched.settle();

    // Assert
    assert_eq!((typed(&watched), watched.id_of("Count()"), count_of(&program, "Count()")), (None, id, count));
    assert_eq!(watched.value_of("Count()"), ("1".to_owned(), false));
}

/// Covers VARIABLES-112: on a member below a watch F2 and Del change nothing, Enter opens it, and Right and Left open and close a watch.
#[test]
fn keys_when_a_member_is_selected_should_not_change_the_list() {
    // Arrange
    let (watched, mut window, _program) = paused().expect("the program is paused");
    watched.knows_variable("basket", &["{Basket}"]);
    watched.shell.fake_adapter.set_value_members("basket", 7);
    watched.shell.fake_adapter.set_variables(7, vec![with_members("Lines", "List", 8, 1)]);
    watched.shell.fake_adapter.set_variables(8, vec![with_members("First", "Line", 9, 1)]);
    watched.add("basket");

    // Act
    press_keys(&mut window, "right");
    watched.settle();
    let opened = watched.names();
    press_keys(&mut window, "down f2 delete");
    let (after_keys, in_box) = (watched.names(), typed(&watched));
    press_keys(&mut window, "enter");
    watched.settle();
    let after_enter = watched.names();
    press_keys(&mut window, "up left");

    // Assert
    assert_eq!((opened, after_keys, in_box), (names(&["basket", "Lines"]), names(&["basket", "Lines"]), None));
    assert_eq!((after_enter, watched.names()), (names(&["basket", "Lines", "First"]), names(&["basket"])));
}

/// Returns `texts` as names.
fn names(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

/// Covers VARIABLES-084 and VARIABLES-124: Del removes all selected watches, and leaves the empty row alone. In the box it deletes a letter.
#[test]
fn delete_when_watches_are_selected_should_remove_them() {
    // Arrange
    let (watched, mut window) = opened(&["one", "two", "three"]).expect("the window opens");
    press_on(&mut window, "watch-1-row-0", MouseButton::Left, 1);

    // Act
    press_keys(&mut window, "f2 home delete");
    let in_box = typed(&watched);
    press_keys(&mut window, "escape shift-down delete");
    let after_two = (watched.names(), selected(&watched));
    press_keys(&mut window, "end delete");
    let after_empty_row = watched.names();
    press_keys(&mut window, "ctrl-a");
    let after_all_selected = is_empty_row_selected(&watched);
    press_keys(&mut window, "delete");

    // Assert
    assert_eq!(in_box.as_deref(), Some("ne"));
    assert_eq!((after_two, after_empty_row, after_all_selected), ((names(&["three"]), names(&["three"])), names(&["three"]), Some(false)));
    assert_eq!((watched.names(), is_empty_row_selected(&watched)), (Vec::new(), Some(true)));
}

/// Covers VARIABLES-113: each line with something in it is a watch, in their order, and the first of them is selected.
#[test]
fn paste_when_there_are_several_lines_should_add_a_watch_for_each() {
    // Arrange
    let (watched, mut window) = opened(&["one"]).expect("the window opens");
    put_on_clipboard(&watched, "\r\n  first \r\n\t\r\nsecond\nthird");

    // Act
    press_keys(&mut window, "ctrl-v");

    // Assert
    assert_eq!((watched.names(), selected(&watched)), (names(&["one", "first", "second", "third"]), names(&["first"])));
}

/// Covers VARIABLES-113: rows that were copied become watches of their names alone, whatever their values are, and other text keeps what is behind a tab.
#[test]
fn paste_when_rows_were_copied_should_add_watches_of_their_names() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program is paused");
    let long = format!("\"{}\"", "pear ".repeat(1_000));
    watched.knows_variable("weight", &["8", "8"]);
    watched.knows_variable("fruit", &[&long, &long]);
    watched.add("weight");
    watched.add("fruit");
    watched.shell.run("variables.select-all", &[("window", "watch-1")]);

    // Act
    watched.shell.run("variables.copy", &[("window", "watch-1")]);
    let of_rows = watched.shell.run("watch.paste", &[("window", "watch-2")]);
    let names_of_rows: Vec<String> = watched.shell.rows(SECOND_WATCH).iter().map(|row| text_in(row, "name")).collect();
    put_on_clipboard(&watched, "price\t+\ttax");
    watched.shell.run("watch.paste", &[("window", "watch-3")]);
    let names_of_text: Vec<String> = watched.shell.rows("debug.watch-3").iter().map(|row| text_in(row, "name")).collect();

    // Assert
    assert_eq!((of_rows, names_of_rows), (CommandOutcome::Completed, names(&["weight", "fruit"])));
    assert_eq!(names_of_text, names(&["price + tax"]));
}

/// Covers VARIABLES-113 and VARIABLES-119: of a text that does not fit nothing is added, and it is said why.
#[test]
fn paste_when_the_text_does_not_fit_should_add_nothing() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    let most: Vec<String> = (0..100).map(|number| format!("item{number}")).collect();
    for _ in 0..9 {
        put_on_clipboard(&watched, &most.join("\n"));
        assert_eq!(watched.shell.run("watch.paste", &[("window", "watch-1")]), CommandOutcome::Completed);
    }
    watched.add("one more");
    let too_long = format!("short\n{}", "ü".repeat(4_097));
    let cases = [(format!("{}\nmore", most.join("\n")), "100"), (most.join("\r\n"), "1,000"), (too_long, "4,096"), (" \n\t\n".to_owned(), "clipboard")];

    for (text, expected) in cases {
        // Act
        put_on_clipboard(&watched, &text);
        let refusal = watched.shell.refusal("watch.paste", &[("window", "watch-1")]);

        // Assert
        assert!(refusal.contains(expected), "{expected}: {refusal}");
        assert!(watched.shell.context.read(StatusMessage::text).contains(expected), "{expected}");
        assert_eq!(watched.shell.state(WATCH).get("rowCount"), Some(&json!(901)), "{expected}");
    }
}

/// Covers VARIABLES-122: a copied watch has its expression as its name, without the empty row.
#[test]
fn copy_when_a_watch_is_selected_should_have_its_expression() {
    // Arrange
    let (watched, mut window, _program) = paused().expect("the program is paused");
    watched.knows_variable("weight * 2", &["8"]);
    watched.add("weight * 2");

    // Act
    press_keys(&mut window, "shift-down ctrl-c");

    // Assert
    assert_eq!(watched.shell.clipboard(), "weight * 2\t8\tint");
}

/// Covers VARIABLES-089 and VARIABLES-131: while the program runs there is no empty row, no box stays open, and none opens.
#[test]
fn box_when_the_program_runs_on_should_close() {
    // Arrange
    let (watched, mut window, program) = paused().expect("the program is paused");
    watched.knows_variable("total", &["4", "4"]);
    watched.add("total");
    press_keys(&mut window, "end");
    type_text(&mut window, "ab");
    let before = typed(&watched);

    // Act
    let runs = watched.run_on(&program);
    let while_running = watched.shell.state(WATCH);
    let refusal = watched.shell.refusal("watch.edit", &[("row", &watched.id_of("total"))]);
    press_keys(&mut window, "c");
    let typed_while_running = typed(&watched);
    watched.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!((before.as_deref(), runs), (Some("ab"), true));
    assert_eq!((while_running.get("textBox"), while_running.get("emptyRow")), (Some(&Value::Null), Some(&Value::Null)));
    assert_eq!((refusal.contains("paused"), typed_while_running), (true, None), "{refusal}");
    assert_eq!((is_empty_row_selected(&watched), watched.names()), (Some(true), names(&["total"])));
}

/// Covers VARIABLES-131: what an answer changes in the rows leaves the text, the caret and the focus of the open box alone.
#[test]
fn box_when_an_answer_changes_the_rows_should_keep_text_caret_and_focus() {
    // Arrange
    let (watched, mut window, _program) = paused().expect("the program is paused");
    watched.knows_variable("total", &["4"]);
    press_keys(&mut window, "end");
    type_text(&mut window, "ac");
    press_keys(&mut window, "left");

    // Act
    watched.add("total");
    type_text(&mut window, "b");

    // Assert
    assert_eq!((typed(&watched).as_deref(), watched.names()), (Some("abc"), names(&["total"])));
    press_keys(&mut window, "enter");
    assert_eq!(watched.names(), ["total", "abc"]);
}

/// Covers VARIABLES-131: the box closes when its watch is removed or changed elsewhere, and stays when another one is.
#[test]
fn box_when_its_watch_goes_should_close() {
    for (command, name, expected) in [("watch.remove", "one", Some("two")), ("watch.remove", "two", None), ("watch.change", "two", None)] {
        // Arrange
        let (watched, mut window) = opened(&["one", "two"]).expect("the window opens");
        press_on(&mut window, "watch-1-row-1", MouseButton::Left, 1);
        press_keys(&mut window, "f2");
        let id = watched.id_of(name);

        // Act
        let arguments = [("row", id.as_str()), ("window", "watch-1"), ("expression", "changed")];
        let given = if command == "watch.change" { &arguments[..] } else { &arguments[..2] };
        let outcome = run_as_agent(&watched, &[READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name], command, given);

        // Assert
        assert_eq!((outcome, typed(&watched).as_deref()), (CommandOutcome::Completed, expected), "{command} {name}");
        press_keys(&mut window, "escape end");
        assert_eq!(is_empty_row_selected(&watched), Some(true), "{command} {name}: the list has the keyboard");
    }
}

/// Covers VARIABLES-129 and VARIABLES-131: with the solution the open box goes, and nothing of it gets into another one.
#[test]
fn box_when_the_solution_closes_should_close() {
    // Arrange
    let (watched, mut window) = opened(&[]).expect("the window opens");
    let files = SolutionOnDisk::new();
    watched.shell.context.update(|app| SolutionState::start(app, Some(files.key_folder())));
    watched.shell.open_solution(&files);
    type_text(&mut window, "secret");
    let before = typed(&watched);

    // Act
    watched.shell.close_solution();
    let after_closing = (typed(&watched), watched.names());
    press_keys(&mut window, "enter");

    // Assert
    assert_eq!((before.as_deref(), after_closing), (Some("secret"), (None, Vec::new())));
    // The list has the keyboard, so that Enter opens the box of the empty row anew.
    assert_eq!((typed(&watched), watched.names()), (Some(String::new()), Vec::new()));
    assert_eq!(is_empty_row_selected(&watched), Some(true));
}

/// Covers VARIABLES-131: what is refused leaves the box open with what was typed.
#[test]
fn apply_when_the_expression_is_too_long_should_keep_the_box() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    let too_long = "a".repeat(4_097);
    watched.shell.run("watch.edit", &[("row", "new"), ("text", &too_long), ("window", "watch-1")]);

    // Act
    let refusal = watched.shell.refusal("watch.apply-edit", &[("window", "watch-1")]);

    // Assert
    assert!(refusal.contains("4,096"), "{refusal}");
    assert_eq!((typed(&watched), watched.names()), (Some(too_long), Vec::new()));
}

/// Covers VARIABLES-124 and VARIABLES-131: the commands of the box work without a window, each window has a box of its own, and what cannot be done is refused.
#[test]
fn edit_when_run_without_a_window_should_work_the_same() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    watched.add("one");
    let id = watched.id_of("one");

    // Act
    let without_box = ["watch.apply-edit", "watch.cancel-edit"].map(|command| watched.shell.refusal(command, &[("window", "watch-1")]));
    let unknown = watched.shell.refusal("watch.edit", &[("row", "424242")]);
    watched.shell.run("watch.edit", &[("row", &id), ("text", "two"), ("window", "watch-1")]);
    watched.shell.run("watch.edit", &[("row", "new"), ("window", "watch-2")]);
    let boxes = (typed(&watched), watched.shell.state(SECOND_WATCH).get("textBox").cloned());
    let cancelled = watched.shell.run("watch.cancel-edit", &[("window", "watch-2")]);
    let applied = watched.shell.run("watch.apply-edit", &[("window", "watch-1")]);

    // Assert
    assert!(without_box.iter().all(|refusal| refusal.contains("text box")), "{without_box:?}");
    assert!(unknown.contains("424242"), "{unknown}");
    assert_eq!(boxes, (Some("two".to_owned()), Some(json!({"row": "new", "text": ""}))));
    assert_eq!((cancelled, applied, watched.names()), (CommandOutcome::Completed, CommandOutcome::Completed, names(&["two"])));
}

/// Covers VARIABLES-121, VARIABLES-124 and VARIABLES-131: an agent needs the permissions of the command, takes the focus from nobody, and leaves the box alone
/// that a person opened.
#[test]
fn edit_when_an_agent_runs_it_should_not_reach_into_the_box_of_a_person() {
    // Arrange
    let (watched, mut window) = opened(&["one"]).expect("the window opens");
    let id = watched.id_of("one");
    put_on_clipboard(&watched, "pasted");
    let (reading, running, clipboard) = (READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name, READ_THE_CLIPBOARD.name);
    let is_done = |names: &[&'static str], command| {
        let arguments = [("window", "watch-1"), ("row", id.as_str())];
        let given = if command == "watch.edit" { &arguments[..] } else { &arguments[..1] };
        run_as_agent(&watched, names, command, given) == CommandOutcome::Completed
    };

    // Act
    let too_few =
        [is_done(&[reading], "watch.edit"), is_done(&[running], "watch.edit"), is_done(&[clipboard], "watch.paste"), is_done(&[running], "watch.paste")];
    let opened_by_agent = is_done(&[reading, running], "watch.edit");
    press_keys(&mut window, "end");
    let list_has_keyboard = is_empty_row_selected(&watched);
    let closed_by_agent = is_done(&[reading], "watch.cancel-edit");
    type_text(&mut window, "mine");
    let into_box_of_person = [is_done(&[reading, running], "watch.edit"), is_done(&[running], "watch.apply-edit"), is_done(&[reading], "watch.cancel-edit")];

    // Assert
    assert_eq!((too_few, opened_by_agent, list_has_keyboard, closed_by_agent), ([false; 4], true, Some(true), true));
    assert_eq!((into_box_of_person, typed(&watched).as_deref(), watched.names()), ([false; 3], Some("mine"), names(&["one"])));
    assert!(is_done(&[running, clipboard], "watch.paste"));
}

/// Covers VARIABLES-131: the box that an agent opened belongs to the person once the person focuses it or types in it, so that the agent leaves it alone then.
#[test]
fn box_of_an_agent_when_a_person_uses_it_should_belong_to_the_person() {
    let (reading, running) = (READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name);
    for (is_clicked, expected) in [(true, "one"), (false, "ab")] {
        // Arrange
        let (watched, mut window) = opened(&["one"]).expect("the window opens");
        press_keys(&mut window, "end");
        let row = if is_clicked { watched.id_of("one") } else { "new".to_owned() };
        run_as_agent(&watched, &[reading, running], "watch.edit", &[("row", &row), ("window", "watch-1")]);

        // Act
        if is_clicked {
            press_on(&mut window, "watch-1-row-0-name", MouseButton::Left, 1);
        } else {
            type_text(&mut window, "a");
            type_text(&mut window, "b");
        }
        let cancelled = run_as_agent(&watched, &[reading], "watch.cancel-edit", &[("window", "watch-1")]);

        // Assert
        assert_ne!(cancelled, CommandOutcome::Completed, "{is_clicked}");
        assert_eq!(typed(&watched).as_deref(), Some(expected), "{is_clicked}");
        press_keys(&mut window, "escape");
        assert_eq!(typed(&watched), None, "{is_clicked}: the box has the keyboard");
    }
}

/// Covers VARIABLES-085 and VARIABLES-132: a watch that is dragged lands before the one below the line, or at the end, and stays the same one.
#[test]
fn drag_when_a_watch_is_dropped_should_move_it() {
    // Arrange
    let (watched, mut window) = opened(&["one", "two", "three"]).expect("the window opens");
    let id = watched.id_of("three");

    // Act
    drag_row(&mut window, "watch-1-row-2", "watch-1-row-0");
    let has_line = window.debug_bounds("watch-1-row-landing-mark").is_some();
    release(&mut window);
    let to_front = watched.names();
    drag_row(&mut window, "watch-1-row-0", "watch-1-row-3");
    release(&mut window);

    // Assert
    assert_eq!((has_line, to_front), (true, names(&["three", "one", "two"])));
    assert_eq!((watched.names(), watched.id_of("three")), (names(&["one", "two", "three"]), id));
    assert_eq!(window.debug_bounds("watch-1-row-landing-mark"), None);
}

/// Releases the button where the pointer is.
fn release(window: &mut VisualTestContext) {
    let position = window.update(|drawn, _| drawn.mouse_position());
    window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Covers VARIABLES-132: Esc and the removal of the dragged watch give the drag up, and the empty row cannot be dragged.
#[test]
fn drag_when_it_is_given_up_should_move_nothing() {
    for case in ["escape", "removed", "empty row"] {
        // Arrange
        let (watched, mut window) = opened(&["one", "two", "three"]).expect("the window opens");
        drag_row(&mut window, if case == "empty row" { "watch-1-row-3" } else { "watch-1-row-2" }, "watch-1-row-0");

        // Act
        match case {
            "escape" => press_keys(&mut window, "escape"),
            "removed" => {
                let id = watched.id_of("three");
                run_as_agent(&watched, &[READ_PROGRAM_OUTPUT.name], "watch.remove", &[("row", id.as_str()), ("window", "watch-1")]);
                window.run_until_parked();
            }
            _ => {}
        }
        let has_line = window.debug_bounds("watch-1-row-landing-mark").is_some();
        release(&mut window);

        // Assert
        let expected: &[&str] = if case == "removed" { &["one", "two"] } else { &["one", "two", "three"] };
        assert_eq!((has_line, watched.names()), (false, names(expected)), "{case}");
    }
}

/// Covers VARIABLES-117: a dimmed row and the button that evaluates it again say what they mean, and a row of the present moment has nothing to say.
#[test]
fn tooltips_when_a_row_is_out_of_date_should_explain_it() {
    // Arrange
    let (watched, mut window, _program) = paused().expect("the program is paused");
    watched.knows_call("Count()", &["1"]);
    watched.knows_variable("total", &["4"]);
    watched.add("Count()");
    watched.add("total");

    // Act
    let shown = ["watch-1-row-0-value-text", "watch-1-row-0-value-button", "watch-1-row-1-value-text"].map(|selector| has_tooltip(&mut window, selector));

    // Assert
    assert_eq!(watched.value_of("Count()"), ("1".to_owned(), true));
    assert_eq!(shown, [true, true, false]);
}

/// Covers VARIABLES-124: the rows of the Edit menu act on the watches while the user works in the window.
#[test]
fn edit_menu_when_a_watch_window_is_used_should_act_on_the_watches() {
    // Arrange
    let (watched, _window) = opened(&["one"]).expect("the window opens");
    put_on_clipboard(&watched, "two");
    let run = |id| {
        let outcome = watched.shell.context.update(|app| {
            let Some(EditTarget::ToolWindow(commands)) = EditTarget::current(app) else { return None };
            Some(commands.run(CommandId::new(id), app))
        });
        watched.shell.context.run_until_parked();
        outcome
    };

    // Act
    let pasted = run("edit.paste");
    let after_paste = watched.names();
    let deleted = run("edit.delete");

    // Assert
    assert_eq!((pasted, after_paste), (Some(Ok(())), names(&["one", "two"])));
    assert_eq!((deleted, watched.names()), (Some(Ok(())), names(&["one"])));
}
