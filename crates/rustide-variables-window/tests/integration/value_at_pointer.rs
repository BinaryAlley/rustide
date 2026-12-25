//! Integration tests for the box with the value at the pointer: which names have a value, what it shows, what it asks the debugger for, and when it goes
//! (VARIABLES-041, VARIABLES-100 to VARIABLES-107).

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{PointedValues, ValueRequester};
use serde_json::{Value, json};

use crate::{
    value_shell::{CART, VALUE, ValueShell},
    variables_shell::{LOCALS, VariablesShell, frame, parts_asked, plain, press_on, text_in, with_members},
};

/// The setting that keeps the box.
const KEEP_OPEN: &str = "debug.keep-expanded-values-open";

/// What a debugger is told before a test asks it.
type Preparation = fn(&VariablesShell);

/// Something that ends the pause.
type Deed = fn(&ValueShell);

/// Returns pairs of text as the rows of the box are given.
fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

/// Pauses a program with a number, a basket with the label "pear", and the object that has the total 7.
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn with_basket() -> Result<ValueShell, String> {
    let variables = vec![with_members("this", "Cart", 3, 1), plain("count", "3", "int"), with_members("basket", "Basket", 2, 1)];
    let shell = ValueShell::paused_with(variables)?;
    shell.shell.fake_adapter.set_variables(2, vec![with_members("Label", "Label", 4, 1)]);
    shell.shell.fake_adapter.set_variables(3, vec![plain("_total", "7", "int")]);
    shell.shell.fake_adapter.set_variables(4, vec![plain("Length", "4", "int")]);
    Ok(shell)
}

/// Covers VARIABLES-041, VARIABLES-103 and VARIABLES-107: a variable of the frame is shown with one row, and nothing is asked of the debugger for it.
#[test]
fn find_when_the_name_is_a_variable_should_show_its_row() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    let (before, asked_before) = (shell.shell.state(VALUE), shell.program.requests().len());

    // Act
    let found = shell.ask("count", ValueRequester::Pointer).expect("the variable has a value");

    // Assert
    assert_eq!(before.get("isShown"), Some(&json!(false)));
    let start = CART.find("count").unwrap_or_default();
    assert_eq!((found.range.start.get(), found.range.end.get()), (start, start + "count".len()));
    let state = shell.shell.state(VALUE);
    assert_eq!(shell.rows(), pairs(&[("count", "3")]), "{state}");
    let fields = ["isShown", "rowCount", "firstRow", "message", "isFetching"].map(|field| state.get(field).cloned().unwrap_or_default());
    assert_eq!(fields, [json!(true), json!(1), json!(0), Value::Null, json!(false)]);
    assert_eq!(state.pointer("/rows/0/type"), Some(&json!("int")));
    assert_eq!(shell.program.requests().len(), asked_before);
}

/// Covers VARIABLES-103: a member has a value for the pointer only once the row that it is in was opened, and the pointer opens none.
#[test]
fn find_when_the_name_is_a_member_should_need_its_row_opened_before() {
    // Arrange
    let shell = with_basket().expect("the program pauses");

    // Act
    let before = ["Label", "_total"].map(|name| shell.ask(name, ValueRequester::Pointer).is_some());
    let asked = [parts_asked(&shell.program, 2), parts_asked(&shell.program, 3)];
    shell.shell.toggle("basket");
    shell.shell.toggle("this");
    let label = shell.ask("Label", ValueRequester::Pointer);
    let label_rows = shell.rows();
    let total = shell.ask("_total", ValueRequester::Pointer);

    // Assert
    assert_eq!((before, asked), ([false, false], [Vec::new(), Vec::new()]));
    assert!(label.is_some() && total.is_some());
    assert_eq!(label_rows, pairs(&[("basket.Label", "{Label}")]));
    assert_eq!(shell.rows(), pairs(&[("_total", "7")]));
}

/// Covers VARIABLES-101: `this` has a value.
#[test]
fn find_when_the_name_is_this_should_show_the_object() {
    // Arrange
    let shell = with_basket().expect("the program pauses");

    // Act
    let found = shell.ask("this", ValueRequester::Pointer);

    // Assert
    assert!(found.is_some());
    assert_eq!(shell.rows(), pairs(&[("this", "{Cart}")]));
}

/// Covers VARIABLES-102: names of which it is not certain what they stand for have no value: one that several variables have, one that none has, and one in
/// another file than that of the frame.
#[test]
fn find_when_it_is_not_certain_what_the_name_is_should_find_nothing() {
    // Arrange
    let shell = ValueShell::paused_with(vec![plain("count", "3", "int"), plain("count", "4", "int")]).expect("the program pauses");
    let single = with_basket().expect("the program pauses");
    let other = single.cart().with_file_name("Other.cs");

    // Act
    let of_two = shell.ask("count", ValueRequester::Pointer);
    let of_none = shell.ask("basket", ValueRequester::Pointer);
    let elsewhere = single.begin_asking_in(&other, "count", ValueRequester::Pointer);
    single.shell.wait_until(|_| elsewhere.borrow().is_some());

    // Assert
    assert!(of_two.is_none() && of_none.is_none());
    assert!(matches!(&*elsewhere.borrow(), Some(None)), "{elsewhere:?}");
    assert!(!shell.is_shown() && !single.is_shown());
}

/// Covers VARIABLES-102: the statement moves with the edits since the pause, so that names have their values also after a line was added above.
#[test]
fn find_when_the_text_was_edited_since_the_pause_should_still_find_the_variable() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    let path = shell.cart().to_string_lossy().into_owned();
    shell.shell.run("editor.set-selection", &[("path", &path), ("anchor", "0"), ("head", "0")]);
    let edited = shell.shell.run("editor.insert-text", &[("path", &path), ("text", "// one more line\n")]);

    // Act
    let found = shell.ask("count", ValueRequester::Pointer).expect("the variable has a value");

    // Assert
    assert_eq!(edited, CommandOutcome::Completed);
    assert!(found.range.start.get() > CART.find("count").unwrap_or_default());
}

/// Covers VARIABLES-104 and VARIABLES-106: a row of the box opens as in Locals, with the members in parts, and Locals stays as it is.
#[test]
fn toggle_row_when_the_row_is_in_the_box_should_open_it_there_only() {
    // Arrange
    let shell = ValueShell::paused_with(vec![with_members("basket", "Basket", 2, 150)]).expect("the program pauses");
    shell.shell.fake_adapter.set_variables(2, (0..150).map(|index| plain(&format!("[{index}]"), "0", "int")).collect());
    let _found = shell.ask("basket", ValueRequester::Pointer).expect("the variable has a value");

    // Act
    shell.toggle("basket");
    let opened = shell.shell.state(VALUE);
    let in_locals = shell.shell.names(LOCALS);
    shell.toggle("basket");

    // Assert
    assert_eq!(opened.get("rowCount"), Some(&json!(102)), "the value, a hundred members and the row for the next ones");
    assert_eq!(opened.pointer("/rows/1/name"), Some(&json!("[0]")));
    assert_eq!(opened.pointer("/rows/1/level"), Some(&json!(1)));
    assert_eq!(parts_asked(&shell.program, 2), [(0, 100)]);
    assert_eq!(in_locals, ["basket"]);
    assert_eq!(shell.rows(), pairs(&[("basket", "{Basket}")]));
}

/// Covers VARIABLES-103: the command fetches the members on the way to the name, one after the other.
#[test]
fn find_when_a_command_asks_for_a_member_should_fetch_it() {
    // Arrange
    let shell = with_basket().expect("the program pauses");

    // Act
    let found = shell.ask("Length", ValueRequester::Command);
    let has_come = shell.shell.wait_until(|_| shell.rows() == pairs(&[("basket.Label.Length", "4")]));

    // Assert
    assert!(found.is_some());
    assert!(has_come, "{}", shell.shell.state(VALUE));
    assert_eq!((parts_asked(&shell.program, 2).len(), parts_asked(&shell.program, 4).len()), (1, 1));
    assert!(parts_asked(&shell.program, 3).is_empty(), "nothing else is opened");
    assert_eq!(shell.shell.names(LOCALS), ["this", "count", "basket"]);
}

/// Covers VARIABLES-103: the box of the command says why there is no value: nothing has the name, what is before it has no such member or none at all, or the
/// debugger refuses to list them.
#[test]
fn find_when_a_command_asks_for_a_name_without_a_value_should_say_why() {
    let without_label: Preparation = |shell| shell.fake_adapter.set_variables(2, vec![plain("Name", "4", "int")]);
    let refusing: Preparation = |shell| shell.fake_adapter.refuse("variables", "the pears are gone");
    let cases: [(&str, Preparation, &str, &str); 5] = [
        ("no variable", |_| {}, "Add", "Add"),
        ("no name", |_| {}, "{", "name"),
        ("no such member", without_label, "Label", "Label"),
        ("nothing inside", |shell| shell.fake_adapter.set_variables(2, vec![plain("Label", "null", "Label")]), "Length", "Length"),
        ("refused", refusing, "Label", "the pears are gone"),
    ];
    for (case, prepare, name, said) in cases {
        // Arrange
        let shell = with_basket().expect("the program pauses");
        prepare(&shell.shell);

        // Act
        let found = shell.ask(name, ValueRequester::Command);
        let message = |waiting: &VariablesShell| text_in(&waiting.state(VALUE), "message");
        let is_said = shell.shell.wait_until(|waiting| message(waiting).contains(said));

        // Assert
        assert!(found.is_some() && is_said, "case: {case}: {}", shell.shell.state(VALUE));
        assert!(shell.rows().is_empty(), "case: {case}");
    }
}

/// Covers VARIABLES-105: the box goes when the program runs on or ends, and when another call becomes the current one, and tells the editor.
#[test]
fn value_when_the_pause_is_over_should_go() {
    let deeds: [(&str, Deed); 3] = [
        ("runs on", |shell| shell.program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}))),
        ("ends", |shell| shell.program.exit(0)),
        ("another call", |shell| assert!(shell.shell.choose_frame(1).is_ok(), "the call can be chosen")),
    ];
    for (case, deed) in deeds {
        // Arrange
        let shell = with_basket().expect("the program pauses");
        let found = shell.ask("count", ValueRequester::Pointer).expect("the variable has a value");
        let was_there = (shell.is_shown(), found.until.is_ready());

        // Act
        deed(&shell);
        let is_over = shell.shell.wait_until(|_| found.until.is_ready());

        // Assert
        assert_eq!((was_there, is_over, shell.is_shown()), ((true, false), true, false), "case: {case}");
        assert!(shell.rows().is_empty(), "case: {case}");
    }
}

/// Covers VARIABLES-105 and VARIABLES-107: when the editor lets go of the box, the state says so, and a later one has its rows closed again.
#[test]
fn value_when_the_editor_lets_go_of_it_should_be_forgotten() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    let found = shell.ask("basket", ValueRequester::Pointer);
    shell.toggle("basket");
    let opened = shell.rows();

    // Act
    drop(found);
    shell.shell.context.update(|_| {});
    shell.shell.context.run_until_parked();
    let is_shown = shell.is_shown();
    let _again = shell.ask("basket", ValueRequester::Pointer).expect("the variable has a value");

    // Assert
    assert_eq!(opened, pairs(&[("basket", "{Basket}"), ("Label", "{Label}")]));
    assert!(!is_shown);
    assert_eq!(shell.rows(), pairs(&[("basket", "{Basket}")]));
}

/// Covers VARIABLES-103: what is asked while the variables of the pause are still coming is answered with them, also when the debugger let go of the first
/// request.
#[test]
fn find_when_the_variables_are_still_coming_should_wait_for_them() {
    // Arrange
    let (shell, files) = ValueShell::with_editor().expect("the shell can be set up");
    let is_there = |waiting: &VariablesShell| waiting.context.read(PointedValues::are_there);
    let while_stopped = is_there(&shell);
    shell.fake_adapter.hold_next_answer(1, json!({"variables": [plain("count", "3", "int")]}));
    let program = shell.begin().expect("the session begins");
    let while_running = is_there(&shell);
    program.pause("breakpoint");
    assert!(shell.wait_until(|_| !parts_asked(&program, 1).is_empty()), "the variables are asked for");
    let shell = ValueShell { shell, program, files };

    // Act
    let answer = shell.begin_asking("count", ValueRequester::Pointer);
    let too_early = answer.borrow().is_some();
    shell.program.answer_late();
    let has_come = shell.shell.wait_until(|_| answer.borrow().is_some());

    // Assert
    assert_eq!((while_stopped, while_running, is_there(&shell.shell)), (false, false, true));
    assert_eq!((too_early, has_come), (false, true));
    assert_eq!(shell.rows(), pairs(&[("count", "3")]));
}

/// Covers VARIABLES-104: numbers are in hexadecimal while that is on, and a value that has changed since the last pause is marked.
#[test]
fn value_when_it_changed_and_numbers_are_hexadecimal_should_look_as_in_locals() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    shell.shell.fake_adapter.set_variables(1, vec![plain("count", "31", "int")]);
    shell.shell.pause(&shell.program).expect("the program pauses");
    let _found = shell.ask("count", ValueRequester::Pointer).expect("the variable has a value");
    let is_changed = shell.shell.state(VALUE).pointer("/rows/0/isChanged").cloned();

    // Act
    shell.shell.run("variables.toggle-hexadecimal", &[]);

    // Assert
    assert_eq!(is_changed, Some(json!(true)));
    assert_eq!(shell.rows(), pairs(&[("count", "0x0000001f")]));
}

/// Covers OPTDEBUG-032: the box stays when the pointer goes only while the option is on and a row in it is open.
#[test]
fn stays_open_when_the_option_is_on_should_need_an_open_row() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    let found = shell.ask("basket", ValueRequester::Pointer).expect("the variable has a value");
    let stays = || shell.shell.context.read(|app| (found.stays_open)(app));

    // Act
    let at_first = stays();
    shell.toggle("basket");
    let without_the_option = stays();
    shell.choose_setting(KEEP_OPEN, json!(true));
    let with_the_option = stays();
    shell.toggle("basket");

    // Assert
    assert_eq!((at_first, without_the_option, with_the_option, stays()), (false, false, true, false));
}

/// Covers VARIABLES-106: without a box there is no row of it, and the commands that select and copy know no such window.
#[test]
fn commands_when_the_window_is_the_box_should_open_rows_only() {
    // Arrange
    let shell = with_basket().expect("the program pauses");

    // Act
    let without_a_box = shell.shell.refusal("variables.toggle-row", &[("row", "0"), ("window", "value")]);
    let in_the_box = ("window", "value");
    let others = [
        shell.shell.refusal("variables.select-row", &[("row", "0"), in_the_box]),
        shell.shell.refusal("variables.copy", &[in_the_box]),
        shell.shell.refusal("variables.select-all", &[in_the_box]),
        shell.shell.refusal("variables.collapse-parent", &[in_the_box]),
    ];

    // Assert
    assert!(without_a_box.contains("no row"), "{without_a_box}");
    for refusal in others {
        assert!(refusal.contains("locals or autos"), "{refusal}");
    }
}

/// Covers VARIABLES-041 and VARIABLES-104: the box is drawn below the name with the triangle, the icon, the name and the value in one line without headings,
/// as wide as they are, and a click on the triangle makes it higher.
#[test]
fn box_when_its_triangle_is_clicked_should_grow_by_the_members() {
    // Arrange
    let mut shell = with_basket().expect("the program pauses");
    let mut window = shell.shell.open_window();
    let caret = CART.find("basket").unwrap_or_default().to_string();
    let path = shell.cart().to_string_lossy().into_owned();
    shell.shell.run("editor.set-selection", &[("path", &path), ("anchor", &caret), ("head", &caret)]);

    // Act
    let outcome = shell.shell.run("debug.show-value", &[("path", &path)]);
    window.run_until_parked();
    let closed = window.debug_bounds("pointed-value");
    let texts = ["value-at-pointer-row-0-fold", "value-at-pointer-row-0-name-icon", "value-at-pointer-row-0-name-text", "value-at-pointer-row-0-value-text"]
        .map(|selector| window.debug_bounds(selector).map(|bounds| (bounds.left(), bounds.right())));
    let heading = window.debug_bounds("value-at-pointer-heading-name");
    press_on(&mut window, "value-at-pointer-row-0-fold", MouseButton::Left, 1);
    let is_open = shell.shell.wait_until(|_| shell.rows().len() == 2);
    window.run_until_parked();
    let opened = window.debug_bounds("pointed-value");

    // Assert
    assert_eq!((outcome, heading, is_open), (CommandOutcome::Completed, None, true));
    let (closed, opened) = (closed.expect("the box is drawn"), opened.expect("the box is still drawn"));
    let texts = texts.map(|sides| sides.expect("the row is drawn"));
    assert!(texts.windows(2).all(|two| two[0].0 < two[1].0), "{texts:?}");
    assert!(texts[3].1 <= closed.right() && closed.size.width < gpui::px(300.0), "{texts:?} in {closed:?}");
    assert!(opened.size.height > closed.size.height && opened.origin == closed.origin, "{closed:?} {opened:?}");
}

/// Covers VARIABLES-104: a box with more rows than there is room for ends in the window, and one with a long value is not wider than allowed.
#[test]
fn box_when_there_is_much_to_show_should_stay_in_the_window() {
    // Arrange
    let long = "pear ".repeat(1_000);
    let mut shell = ValueShell::paused_with(vec![plain("count", &long, "string"), with_members("basket", "Basket", 2, 90)]).expect("the program pauses");
    shell.shell.fake_adapter.set_variables(2, (0..90).map(|index| plain(&format!("[{index}]"), "0", "int")).collect());
    let mut window = shell.shell.open_window();
    let path = shell.cart().to_string_lossy().into_owned();
    let mut drawn = |name: &str, should_open: bool| {
        let caret = CART.find(name).unwrap_or_default().to_string();
        shell.shell.run("editor.set-selection", &[("path", &path), ("anchor", &caret), ("head", &caret)]);
        shell.shell.run("debug.show-value", &[("path", &path)]);
        if should_open {
            shell.toggle(name);
        }
        window.run_until_parked();
        window.debug_bounds("pointed-value").expect("the box is drawn")
    };

    // Act
    let (wide, high) = (drawn("count", false), drawn("basket", true));

    // Assert
    assert!(wide.right() <= gpui::px(2_000.0) && wide.size.width <= gpui::px(1_250.0), "{wide:?}");
    assert!(high.top() >= gpui::px(0.0) && high.bottom() <= gpui::px(1_600.0), "{high:?}");
}

/// Covers VARIABLES-100: a frame whose file is not open or not known has no values at all, and nothing goes wrong.
#[test]
fn find_when_the_file_of_the_frame_is_not_known_should_find_nothing() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    shell.shell.fake_adapter.set_frames(vec![frame(1, "Add")]);
    shell.shell.pause(&shell.program).expect("the program pauses");

    // Act
    let found = shell.ask("count", ValueRequester::Pointer);

    // Assert
    assert!(found.is_none());
}
