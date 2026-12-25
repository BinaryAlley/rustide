//! Integration tests for the commands of the variables windows without a window (VARIABLES-066 to VARIABLES-070).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::variables_shell::{AUTOS, LOCALS, VariablesShell, plain, text_in, with_members};

/// The names and the values of a command's arguments.
type Arguments<'text> = &'text [(&'text str, &'text str)];

/// Covers VARIABLES-067 and VARIABLES-069: Copy takes the selected rows in the order of the list with their columns, Copy Value the values alone, whole.
#[test]
fn copy_when_rows_are_selected_should_put_them_on_the_clipboard_in_their_order() {
    // Arrange
    let long = format!("\"{}\"", "pear ".repeat(1_000));
    let (shell, _program) =
        VariablesShell::paused_with(vec![plain("a", "1", "int"), plain("b", &long, "string"), plain("c", "3", "int")]).expect("the program pauses");
    let nothing = shell.refusal("variables.copy", &[]);

    // Act
    shell.run("variables.select-row", &[("row", &shell.id_of("c"))]);
    shell.run("variables.select-row", &[("row", &shell.id_of("a")), ("selection", "toggle")]);
    let copied = (shell.run("variables.copy", &[]), shell.clipboard());
    shell.run("variables.select-row", &[("row", &shell.id_of("b"))]);
    let value = (shell.run("variables.copy-value", &[]), shell.clipboard());
    shell.run("variables.select-all", &[]);
    let selected = shell.names_with("isSelected");

    // Assert
    assert!(nothing.contains("selected"), "{nothing}");
    assert_eq!(copied, (CommandOutcome::Completed, "a\t1\tint\nc\t3\tint".to_owned()));
    assert_eq!(value, (CommandOutcome::Completed, long));
    assert_eq!(selected, ["a", "b", "c"]);
}

/// Covers VARIABLES-067: Copy makes a space of every line break, tab and other control character, so that each row is one line with three columns. Copy Value
/// gives one value as it is, and of several each in one line.
#[test]
fn copy_when_texts_have_control_characters_should_put_each_row_in_one_line() {
    // Arrange
    let value = "\"one\r\ntwo\tthree\u{2028}four\u{1b}\"";
    let hostile = plain("price\t0\r\ntotal", value, "int\nstring");
    let (shell, _program) = VariablesShell::paused_with(vec![hostile, plain("b", "2\n3", "int")]).expect("the program pauses");
    let first = shell.rows(LOCALS).first().map_or_default(|row| text_in(row, "id"));

    // Act
    shell.run("variables.select-row", &[("row", &first)]);
    shell.run("variables.copy", &[]);
    let row = shell.clipboard();
    shell.run("variables.copy-value", &[]);
    let single = shell.clipboard();
    shell.run("variables.select-all", &[]);
    shell.run("variables.copy-value", &[]);
    let several = shell.clipboard();

    // Assert
    assert_eq!(row, "price 0 total\t\"one two three four \"\tint string");
    assert_eq!(single, value);
    assert_eq!(several, "\"one two three four \"\n2 3");
}

/// Covers VARIABLES-067: rows and states show control characters as spaces, and leave marks that turn the direction of writing out of names and types. Both are
/// text of the program that a value keeps.
#[test]
fn state_when_texts_have_control_characters_should_show_each_in_one_line() {
    // Arrange
    let hostile = plain("pri\u{202e}ce\r\n\u{200f}total\0", "a\tb\u{202e}c\u{85}", "in\u{2066}t\n\u{61c}[]");

    // Act
    let (shell, _program) = VariablesShell::paused_with(vec![hostile]).expect("the program pauses");

    // Assert
    let shown: Vec<[String; 3]> = shell.rows(LOCALS).iter().map(|row| ["name", "value", "type"].map(|field| text_in(row, field))).collect();
    assert_eq!(shown, [["price total ", "a b\u{202e}c ", "int []"].map(str::to_owned)]);
}

/// Covers LONGSTATE-012 with VARIABLES-070: rows that are too long for one answer are given in several, and one that is too long by itself is cut off there,
/// but not where a person copies it.
#[test]
fn state_when_a_row_is_too_long_for_an_answer_should_give_it_cut_off() {
    // Arrange
    let long = "a".repeat(5 * 1024 * 1024);
    let (shell, _program) =
        VariablesShell::paused_with(vec![plain("first", "1", "int"), plain("long", &long, "string"), plain("last", "3", "int")]).expect("the program pauses");

    // Act
    let answers = [0, 1, 2].map(|start| shell.part(LOCALS, start, 10));

    // Assert
    let names = |answer: &Value| answer.get("rows").and_then(Value::as_array).map_or_default(|rows| rows.iter().map(|row| text_in(row, "name")).collect());
    let rows_of_answers: [Vec<String>; 3] = answers.each_ref().map(names);
    assert_eq!(rows_of_answers, [vec!["first".to_owned()], vec!["long".to_owned()], vec!["last".to_owned()]]);
    assert_eq!(answers.each_ref().map(|answer| answer.pointer("/rows/0/isCutOff").cloned()), [None, Some(json!(true)), None]);
    assert!(answers.iter().all(|answer| answer.get("rowCount") == Some(&json!(3)) && answer.to_string().len() < long.len()));
    let id = answers.get(1).and_then(|answer| answer.pointer("/rows/0")).map_or_default(|row| text_in(row, "id"));
    shell.run("variables.select-row", &[("row", &id)]);
    shell.run("variables.copy-value", &[]);
    assert!(shell.clipboard() == long, "a value is copied whole");
}

/// Covers VARIABLES-066 and VARIABLES-068: Hexadecimal Display changes how numbers are shown and copied, marks nothing as changed, and is kept.
#[test]
fn toggle_hexadecimal_when_run_should_show_whole_numbers_in_hexadecimal() {
    // Arrange
    let (shell, program) = VariablesShell::paused_with(vec![plain("price", "12", "int"), plain("name", "\"12\"", "string")]).expect("the program pauses");

    // Act
    let switched = shell.run("variables.toggle-hexadecimal", &[]);
    let values = (shell.value_of("price"), shell.value_of("name"));
    let (state, kept) = (shell.state(LOCALS).get("isHexadecimal").cloned(), shell.setting("debug.hexadecimal-display"));
    shell.run("variables.select-row", &[("row", &shell.id_of("price"))]);
    shell.run("variables.copy-value", &[]);
    shell.pause(&program).expect("the program pauses");
    let changed = shell.names_with("isChanged");
    shell.run("variables.toggle-hexadecimal", &[]);

    // Assert
    assert_eq!((switched, values), (CommandOutcome::Completed, ("0x0000000c".to_owned(), "\"12\"".to_owned())));
    assert_eq!((state, kept), (Some(json!(true)), json!(true)));
    assert_eq!((shell.clipboard().as_str(), changed), ("0x0000000c", Vec::new()));
    assert_eq!(shell.value_of("price"), "12");
}

/// Covers VARIABLES-067: Collapse Parent closes the row above the selected one and selects it, and fails for a row that is below none.
#[test]
fn collapse_parent_when_a_member_is_selected_should_close_and_select_its_row() {
    // Arrange
    let (shell, _program) = VariablesShell::paused_with(vec![plain("a", "1", "int"), with_members("cart", "Cart", 2, 2)]).expect("the program pauses");
    shell.fake_adapter.set_variables(2, vec![plain("Count", "1", "int"), plain("Owner", "null", "string")]);
    shell.toggle("cart");

    // Act
    shell.run("variables.select-row", &[("row", &shell.id_of("Owner"))]);
    let collapsed = shell.run("variables.collapse-parent", &[]);
    let (names, selected) = (shell.names(LOCALS), shell.names_with("isSelected"));
    let again = shell.refusal("variables.collapse-parent", &[]);

    // Assert
    assert_eq!((collapsed, names, selected), (CommandOutcome::Completed, vec!["a".to_owned(), "cart".to_owned()], vec!["cart".to_owned()]));
    assert!(again.contains("inside of no other"), "{again}");
}

/// Covers VARIABLES-069: a command says what is wrong with its arguments and changes nothing.
#[test]
fn commands_when_an_argument_is_wrong_should_say_so() {
    // Arrange
    let (shell, _program) = VariablesShell::paused_with(vec![plain("a", "1", "int")]).expect("the program pauses");
    let id = shell.id_of("a");
    let before = shell.state(LOCALS);
    let cases: [(&str, Arguments<'_>, &str); 7] = [
        ("variables.select-row", &[], "row"),
        ("variables.select-row", &[("row", "pear")], "pear"),
        ("variables.select-row", &[("row", &id), ("selection", "some")], "some"),
        ("variables.select-row", &[("row", &id), ("window", "watch")], "watch"),
        ("variables.toggle-row", &[("row", "4000000000")], "4000000000"),
        ("variables.toggle-row", &[("row", &id)], "nothing inside"),
        ("variables.copy", &[("window", "autos")], "selected"),
    ];

    for (command, arguments, expected) in cases {
        // Act
        let refusal = shell.refusal(command, arguments);

        // Assert
        assert!(refusal.contains(expected), "case: {command} {arguments:?}: {refusal}");
    }
    assert_eq!(shell.state(LOCALS), before);
}

/// Covers VARIABLES-051 and VARIABLES-070: the state gives the part of the rows that is asked for with the number of all, and both windows have one.
#[test]
fn state_when_a_part_is_asked_for_should_hold_only_that_part() {
    // Arrange
    let variables = (0..30).map(|index| plain(&format!("v{index}"), "1", "int")).collect();
    let (shell, _program) = VariablesShell::paused_with(variables).expect("the program pauses");

    // Act
    let part = shell.part(LOCALS, 28, 5);
    let behind = shell.part(LOCALS, 100, 5);

    // Assert
    let names: Vec<&Value> = part.get("rows").and_then(Value::as_array).into_iter().flatten().filter_map(|row| row.get("name")).collect();
    assert_eq!(names, ["v28", "v29"]);
    assert_eq!((part.get("rowCount"), part.get("firstRow")), (Some(&json!(30)), Some(&json!(28))));
    assert_eq!((behind.get("rows"), behind.get("rowCount")), (Some(&json!([])), Some(&json!(30))));
    assert!(shell.state(AUTOS).get("rows").is_some());
}

/// Covers AGENTS.md rule 30 with VARIABLES-069: what belongs to a later stage is there and says that it is not implemented.
#[test]
fn commands_of_later_stages_when_run_should_say_that_they_are_not_implemented() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");

    for command in ["variables.edit-value", "variables.add-watch", "variables.search", "variables.pin-member", "variables.go-to-source"] {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "case: {command}: {outcome:?}");
    }
}
