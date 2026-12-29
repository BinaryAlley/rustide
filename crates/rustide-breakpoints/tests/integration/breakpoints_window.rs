//! Integration tests for the Breakpoints window without a window on the screen (BREAKPOINT-040, BREAKPOINT-041, BREAKPOINT-060 to BREAKPOINT-070,
//! BREAKPOINT-074, BREAKPOINT-075, BREAKPOINT-079).

use std::fmt::Write as _;

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, CART};

/// Returns the shell with breakpoints on the lines 5 and 7 of `Cart.cs`, and one on line 5 of `Apple.cs`, in this order.
fn shell_with_three() -> Result<BreakpointsShell, String> {
    let shell = BreakpointsShell::new()?;
    let apple = shell.files.write("Shop/Apple.cs", CART);
    for (path, line) in [(shell.cart(), 7), (shell.cart(), 5), (apple, 5)] {
        shell.run_at("debug.set-breakpoint", &path, line);
    }
    Ok(shell)
}

/// Selects the row of the breakpoint on `line` of `Cart.cs` beside those that are selected.
fn select(shell: &BreakpointsShell, line: &str) -> CommandOutcome {
    shell.run("breakpoints.select-row", &[("file", &shell.cart().to_string_lossy()), ("line", line), ("selection", "toggle")])
}

/// Puts the breakpoint on `line` of `Cart.cs` into the new group `name`.
fn put_into_new_group(shell: &BreakpointsShell, line: &str, name: &str) -> [CommandOutcome; 3] {
    let opened = shell.run("debug.add-to-new-breakpoint-group", &[("file", &shell.cart().to_string_lossy()), ("line", line)]);
    let typed = shell.run("breakpoints.set-dialog-text", &[("text", name)]);
    [opened, typed, shell.run("breakpoints.confirm-dialog", &[])]
}

/// Returns the field `pointer` of the window's state.
fn field(shell: &BreakpointsShell, pointer: &str) -> Value {
    shell.state("breakpoints.window").pointer(pointer).cloned().unwrap_or_default()
}

/// Returns the labels of the rows of the menu `rows`, with "+" before one that is checked, "~" before one that cannot be chosen and "!" before a red one.
fn menu(rows: &Value) -> Vec<String> {
    let is = |row: &Value, name: &str| row.get(name).and_then(Value::as_bool);
    let label = |row: &Value| {
        let checked = if is(row, "isChecked") == Some(true) { "+" } else { "" };
        let mark = match (is(row, "isImplemented"), is(row, "isEnabled")) {
            (Some(false), _) => "!",
            (_, Some(false)) => "~",
            _ => "",
        };
        format!("{checked}{mark}{}", row.get("label").and_then(Value::as_str).unwrap_or("-"))
    };
    rows.as_array().into_iter().flatten().map(label).collect()
}

/// Covers BREAKPOINT-040, BREAKPOINT-060 and BREAKPOINT-063: a row for each breakpoint with its place and its texts, by the name of the file and then by place.
#[test]
fn rows_when_there_are_breakpoints_should_stand_by_file_and_place() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");

    // Act
    let rows = shell.rows();
    let first = field(&shell, "/rows/0");

    // Assert
    assert_eq!(rows, ["Apple.cs, line 5 character 9", "Cart.cs, line 5 character 9", "Cart.cs, line 7 character 9"]);
    assert_eq!(first.pointer("/texts/hit-count"), Some(&json!("break always")));
    assert_eq!((first.get("line"), first.get("character"), first.get("isEnabled")), (Some(&json!(5)), Some(&json!(9)), Some(&json!(true))));
    assert_eq!((field(&shell, "/rowCount"), field(&shell, "/message")), (json!(3), Value::Null));
}

/// Covers BREAKPOINT-060: the conditions of a breakpoint are said in words in their columns.
#[test]
fn rows_when_a_breakpoint_has_conditions_should_say_them() {
    type Arguments = [(&'static str, &'static str)];
    let cases: [(&Arguments, &str, &str); 5] = [
        (&[("expression", "round == 3")], "when 'round == 3' is true", "break always"),
        (&[("expression", "total"), ("when", "hasChanged")], "when 'total' has changed", "break always"),
        (&[("hits", "equal"), ("count", "3")], "", "break at hit 3"),
        (&[("hits", "multiple"), ("count", "4")], "", "break at every multiple of 4 hits"),
        (&[("hits", "atLeast"), ("count", "5")], "", "break from hit 5 on"),
    ];
    for (given, condition, hit_count) in cases {
        // Arrange
        let shell = shell_with_three().expect("the shell can be set up");
        let cart = shell.cart().to_string_lossy().into_owned();
        let mut arguments = vec![("file", cart.as_str()), ("line", "5")];
        arguments.extend_from_slice(given);

        // Act
        let outcome = shell.run("debug.set-breakpoint-conditions", &arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {given:?}");
        let texts = field(&shell, "/rows/1/texts");
        assert_eq!((texts.get("condition"), texts.get("hit-count")), (Some(&json!(condition)), Some(&json!(hit_count))), "case: {given:?}");
    }
}

/// Covers BREAKPOINT-040: the window is a tool window that a command shows, and says so when there is no breakpoint.
#[test]
fn window_when_shown_without_breakpoints_should_say_that_there_are_none() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.run("view.breakpoints", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((field(&shell, "/rowCount"), field(&shell, "/message")), (json!(0), json!("There are no breakpoints.")));
}

/// Covers BREAKPOINT-041: the toolbar has the controls of the capture in their order, and what is not there yet is not implemented.
#[test]
fn toolbar_when_read_should_have_the_controls_in_order() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");

    // Act
    let toolbar = field(&shell, "/toolbar");
    let controls = toolbar.as_array().cloned().unwrap_or_default();
    let commands: Vec<&str> = controls.iter().map(|control| control.get("command").and_then(Value::as_str).unwrap_or("-")).collect();
    let red: Vec<&str> =
        controls.iter().filter(|control| control.get("isImplemented") == Some(&json!(false))).filter_map(|control| control.get("command")?.as_str()).collect();

    // Assert
    let expected = [
        "breakpoints.open-new-menu",
        "-",
        "breakpoints.delete",
        "-",
        "breakpoints.delete-shown",
        "breakpoints.disable-shown",
        "-",
        "breakpoints.undo",
        "breakpoints.redo",
        "-",
        "breakpoints.go-to-source",
        "breakpoints.go-to-disassembly",
        "-",
        "breakpoints.open-columns-menu",
        "-",
        "breakpoints.export-shown",
        "breakpoints.import",
        "breakpoints.search",
    ];
    assert_eq!(commands, expected);
    assert_eq!(red, ["breakpoints.undo", "breakpoints.redo", "breakpoints.go-to-disassembly"]);
    let new_rows = toolbar.pointer("/0/dropDown/rows").cloned().unwrap_or_default();
    assert_eq!(menu(&new_rows), ["Breakpoint group...", "!Function Breakpoint...", "!Data Breakpoint..."]);
}

/// Covers BREAKPOINT-061 and BREAKPOINT-079: Show Columns lists the columns of the capture, and a command shows and hides those that there are.
#[test]
fn columns_when_toggled_should_be_shown_and_hidden() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let columns = || field(&shell, "/columns");
    let rows = || menu(&field(&shell, "/toolbar/13/dropDown/rows"));

    // Act
    let (before, before_rows) = (columns(), rows());
    let shown = shell.run("breakpoints.toggle-column", &[("column", "file")]);
    let hidden = shell.run("breakpoints.toggle-column", &[("column", "labels")]);
    let (after, after_rows) = (columns(), rows());
    let refused = ["name", "colour"].map(|column| shell.run("breakpoints.toggle-column", &[("column", column)]));

    // Assert
    let expected = ["+~Name", "+Condition", "+Labels", "+Hit Count", "!Filter", "!When Hit", "!Language", "!Function", "File", "!Address", "!Data", "!Process"];
    assert_eq!(before_rows, expected);
    assert_eq!((shown, hidden), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_ne!(before, after);
    assert!(after.to_string().contains("file") && !after.to_string().contains("labels"), "{after}");
    assert_eq!((after_rows.get(2).map(String::as_str), after_rows.get(8).map(String::as_str)), (Some("Labels"), Some("+File")));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
}

/// Covers BREAKPOINT-063: sorting by a column, in both directions and not at all, and what makes no sense is refused.
#[test]
fn sort_when_run_should_order_the_rows() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let sorted = |pairs: &[(&str, &str)]| (shell.run("breakpoints.sort", pairs), shell.rows());
    let (apple, five, seven) = ("Apple.cs, line 5 character 9", "Cart.cs, line 5 character 9", "Cart.cs, line 7 character 9");

    // Act
    let down = sorted(&[("direction", "down")]);
    let as_set = sorted(&[("direction", "none")]);
    let without_column = shell.run("breakpoints.sort", &[("direction", "up")]);
    let by_hits = sorted(&[("column", "hit-count")]);
    let refused = [("column", "colour"), ("direction", "left")].map(|pair| shell.run("breakpoints.sort", &[pair]));

    // Assert
    assert_eq!(down, (CommandOutcome::Completed, vec![seven.to_owned(), five.to_owned(), apple.to_owned()]));
    assert_eq!(as_set.1, [seven, five, apple], "the order in which they were set");
    assert_eq!(by_hits.1, [apple, five, seven], "equal ones stand by name");
    assert!(refused.iter().chain([&without_column]).all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!(field(&shell, "/sorting"), json!({ "column": "hit-count", "direction": "up" }));
}

/// Covers BREAKPOINT-064: the search leaves the rows with the text in a column that is shown, and what changes all of them changes only those.
#[test]
fn search_when_a_text_is_given_should_leave_the_rows_with_it() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");

    // Act
    shell.run("breakpoints.search", &[("text", "CART")]);
    let found = shell.rows();
    shell.run("breakpoints.disable-shown", &[]);
    let offered = ["breakpoints.disable-shown", "breakpoints.enable-shown"].map(|id| shell.offers(id).0);
    shell.run("breakpoints.search", &[("text", "nowhere")]);
    let nothing = (shell.rows(), field(&shell, "/message"));
    shell.run("breakpoints.search", &[("text", "")]);
    let enabled: Vec<bool> = shell.breakpoints().iter().map(|entry| entry.get("isEnabled") == Some(&json!(true))).collect();

    // Assert
    assert_eq!(found, ["Cart.cs, line 5 character 9", "Cart.cs, line 7 character 9"]);
    assert_eq!(offered, [false, true]);
    assert_eq!(nothing, (Vec::new(), json!("No breakpoint matches the search.")));
    assert_eq!(enabled, [true, false, false], "the one in Apple.cs was not shown");
}

/// Covers BREAKPOINT-066 to BREAKPOINT-068: the dialog makes a group with the breakpoint in it, which can be closed, switched and left again.
#[test]
fn group_when_made_should_hold_the_breakpoint() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");

    // Act
    let made = put_into_new_group(&shell, "5", " Slow parts ");
    let open = shell.rows();
    shell.run("breakpoints.toggle-group", &[("group", "slow PARTS")]);
    let closed = shell.rows();
    shell.run("breakpoints.set-enabled", &[("group", "Slow parts"), ("on", "false")]);
    let switched = (shell.lines(), field(&shell, "/rows/2/enabled"));
    shell.run("breakpoints.toggle-group", &[("group", "Slow parts")]);
    let taken_out = shell.run("debug.add-to-breakpoint-group", &[("file", &shell.cart().to_string_lossy()), ("line", "5"), ("group", "")]);

    // Assert
    assert!(made.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{made:?}");
    assert_eq!(open, ["Apple.cs, line 5 character 9", "Cart.cs, line 7 character 9", "Slow parts", "  Cart.cs, line 5 character 9"]);
    assert_eq!(closed, ["Apple.cs, line 5 character 9", "Cart.cs, line 7 character 9", "Slow parts"]);
    assert_eq!(switched, (vec![(5, true), (5, false), (7, true)], json!("none")));
    assert_eq!(taken_out, CommandOutcome::Completed);
    assert_eq!(shell.rows(), ["Apple.cs, line 5 character 9", "Cart.cs, line 5 character 9", "Cart.cs, line 7 character 9", "Slow parts"]);
}

/// Covers BREAKPOINT-068 and BREAKPOINT-074: the selected breakpoints go into a group that there is, or into none, and a missing or strange argument is
/// refused.
#[test]
fn add_to_group_when_breakpoints_are_selected_should_put_them_into_it() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let add = |group: &str| shell.run("breakpoints.add-to-group", &[("group", group)]);
    put_into_new_group(&shell, "5", "Slow");
    let without = add("Slow");
    select(&shell, "7");

    // Act
    let added = (add("SLOW"), shell.rows());
    let refused = [add("Missing"), shell.run("breakpoints.add-to-group", &[]), shell.run("breakpoints.set-enabled", &[("group", "Slow"), ("on", "maybe")])];
    let left = (add(""), shell.rows().last().cloned());
    shell.run("breakpoints.add-to-new-group", &[]);
    let dialog = field(&shell, "/dialog/kind");

    // Assert
    assert!([&without].into_iter().chain(&refused).all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{without:?} {refused:?}");
    let expected = ["Apple.cs, line 5 character 9", "Slow", "  Cart.cs, line 5 character 9", "  Cart.cs, line 7 character 9"].map(str::to_owned);
    assert_eq!(added, (CommandOutcome::Completed, expected.to_vec()));
    assert_eq!(left, (CommandOutcome::Completed, Some("  Cart.cs, line 5 character 9".to_owned())));
    assert_eq!(dialog, json!("new-group"));
}

/// Covers BREAKPOINT-065: deleting a group leaves the breakpoints that are in it, and deleting selected breakpoints does not ask.
#[test]
fn delete_when_rows_are_selected_should_delete_them_and_no_member_of_a_group() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    put_into_new_group(&shell, "5", "Slow");
    let without = shell.run("breakpoints.delete", &[]);

    // Act
    shell.run("breakpoints.select-row", &[("group", "Slow")]);
    select(&shell, "7");
    let is_offered = shell.offers("breakpoints.delete").0;
    let deleted = shell.run("breakpoints.delete", &[]);

    // Assert
    assert!(matches!(without, CommandOutcome::Failed { .. }), "{without:?}");
    assert_eq!((is_offered, deleted), (true, CommandOutcome::Completed));
    assert_eq!(shell.rows(), ["Apple.cs, line 5 character 9", "Cart.cs, line 5 character 9"]);
    assert!(!shell.offers("breakpoints.delete").0, "nothing is selected any more");
}

/// Returns the labels in the open dialog with their check boxes.
fn dialog_labels(shell: &BreakpointsShell) -> Vec<(String, String)> {
    let labels = field(shell, "/dialog/labels");
    let text = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    labels.as_array().map_or_default(|rows| rows.iter().map(|row| (text(row, "label"), text(row, "check"))).collect())
}

/// Returns the labels of each breakpoint.
fn labels_of_breakpoints(shell: &BreakpointsShell) -> Vec<Value> {
    shell.breakpoints().iter().map(|entry| entry.get("labels").cloned().unwrap_or_default()).collect()
}

/// Covers BREAKPOINT-069: Add puts the text into the list, checked, and empties the box; a check box takes a label away or gives it back; nothing changes
/// before OK, and nothing at all after Cancel.
#[test]
fn edit_labels_when_labels_are_added_and_unchecked_should_change_them_only_on_ok() {
    for is_confirmed in [true, false] {
        // Arrange
        let shell = shell_with_three().expect("the shell can be set up");
        select(&shell, "7");
        shell.run("breakpoints.edit-labels", &[]);
        shell.run("breakpoints.set-dialog-text", &[("text", "beta")]);
        shell.run("breakpoints.confirm-dialog", &[]);
        let before = labels_of_breakpoints(&shell);

        // Act
        shell.run("breakpoints.edit-labels", &[]);
        let first = (field(&shell, "/dialog/text"), field(&shell, "/dialog/canAdd"), dialog_labels(&shell));
        shell.run("breakpoints.set-dialog-text", &[("text", " alpha ")]);
        let added = shell.run("breakpoints.add-dialog-label", &[]);
        let after_add = (field(&shell, "/dialog/text"), dialog_labels(&shell));
        shell.run("breakpoints.toggle-dialog-label", &[("label", "BETA")]);
        let after_toggle = dialog_labels(&shell);
        let during = labels_of_breakpoints(&shell);
        shell.run(if is_confirmed { "breakpoints.confirm-dialog" } else { "breakpoints.cancel-dialog" }, &[]);

        // Assert
        let row = |label: &str, check: &str| (label.to_owned(), check.to_owned());
        assert_eq!(first, (json!(""), json!(false), vec![row("beta", "on")]));
        assert_eq!((added, after_add), (CommandOutcome::Completed, (json!(""), vec![row("beta", "on"), row("alpha", "on")])));
        assert_eq!((after_toggle, &during), (vec![row("beta", "off"), row("alpha", "on")], &before));
        let after = labels_of_breakpoints(&shell);
        assert_eq!(after.contains(&json!(["alpha"])), is_confirmed, "{after:?}");
        assert_eq!(after == before, !is_confirmed, "{after:?}");
    }
}

/// Covers BREAKPOINT-069: with several breakpoints a label that only some have is filled; it stays as it is with each of them, and a click gives it to all.
#[test]
fn edit_labels_when_only_some_breakpoints_have_a_label_should_leave_it_until_it_is_clicked() {
    for is_clicked in [false, true] {
        // Arrange
        let shell = shell_with_three().expect("the shell can be set up");
        select(&shell, "7");
        shell.run("breakpoints.edit-labels", &[]);
        shell.run("breakpoints.set-dialog-text", &[("text", "slow")]);
        shell.run("breakpoints.confirm-dialog", &[]);
        shell.run("breakpoints.select-all", &[]);

        // Act
        shell.run("breakpoints.edit-labels", &[]);
        let shown = dialog_labels(&shell);
        if is_clicked {
            shell.run("breakpoints.toggle-dialog-label", &[("label", "slow")]);
        }
        shell.run("breakpoints.confirm-dialog", &[]);

        // Assert
        let with_label = labels_of_breakpoints(&shell).iter().filter(|labels| **labels == json!(["slow"])).count();
        assert_eq!(shown, [("slow".to_owned(), "some".to_owned())]);
        assert_eq!(with_label, if is_clicked { 3 } else { 1 });
    }
}

/// Covers BREAKPOINT-069: what cannot be a label is neither added nor confirmed, and a label or a list that is not there is refused.
#[test]
fn add_dialog_label_when_the_text_is_no_label_should_be_refused_and_change_nothing() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let without = [shell.run("breakpoints.add-dialog-label", &[]), shell.run("breakpoints.toggle-dialog-label", &[("label", "slow")])];
    shell.run("debug.new-breakpoint-group", &[]);
    shell.run("breakpoints.set-dialog-text", &[("text", "Slow")]);
    let for_a_group = shell.run("breakpoints.add-dialog-label", &[]);
    shell.run("breakpoints.cancel-dialog", &[]);
    select(&shell, "7");
    shell.run("breakpoints.edit-labels", &[]);

    // Act
    let empty = (shell.run("breakpoints.add-dialog-label", &[]), field(&shell, "/dialog/canConfirm"));
    shell.run("breakpoints.set-dialog-text", &[("text", &"a".repeat(101))]);
    let too_long = (shell.run("breakpoints.add-dialog-label", &[]), field(&shell, "/dialog/canConfirm"));
    let missing = shell.run("breakpoints.toggle-dialog-label", &[("label", "missing")]);

    // Assert
    for outcome in without.iter().chain([&for_a_group, &empty.0, &too_long.0, &missing]) {
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    }
    assert_eq!((empty.1, too_long.1), (json!(true), json!(false)));
    assert_eq!(dialog_labels(&shell), []);
}

/// Covers BREAKPOINT-069: OK gives the labels in the box to the breakpoints beside those that are checked.
#[test]
fn edit_labels_when_confirmed_should_give_the_labels_in_the_box_to_each_breakpoint() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let edit = |text: &str| {
        shell.run("breakpoints.edit-labels", &[]);
        let shown = field(&shell, "/dialog/text");
        shell.run("breakpoints.set-dialog-text", &[("text", text)]);
        (shown, shell.run("breakpoints.confirm-dialog", &[]))
    };
    select(&shell, "5");
    let first = edit("cart, slow");
    select(&shell, "7");

    // Act
    let second = edit("sum");
    select(&shell, "7");
    let third = edit("sum, new");
    let labels: Vec<Value> = shell.breakpoints().iter().map(|entry| entry.get("labels").cloned().unwrap_or_default()).collect();

    // Assert
    assert_eq!(first, (json!(""), CommandOutcome::Completed));
    assert_eq!(second, (json!(""), CommandOutcome::Completed));
    assert_eq!(third, (json!(""), CommandOutcome::Completed), "the box is for new labels");
    assert_eq!(labels, [Value::Null, json!(["cart", "slow", "sum", "new"]), json!(["sum"])]);
}

/// Covers BREAKPOINT-067 and BREAKPOINT-069: a name or labels that cannot be used keep the dialog open, Cancel changes nothing, and there is one dialog at a
/// time.
#[test]
fn dialog_when_the_text_cannot_be_used_should_stay_open() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let without = shell.run("breakpoints.confirm-dialog", &[]);
    shell.run("debug.new-breakpoint-group", &[]);

    // Act
    shell.run("breakpoints.set-dialog-text", &[("text", "  ")]);
    let empty = (shell.run("breakpoints.confirm-dialog", &[]), field(&shell, "/dialog/canConfirm"));
    let second = shell.run("debug.new-breakpoint-group", &[]);
    shell.run("breakpoints.set-dialog-text", &[("text", "Good")]);
    let can_confirm = field(&shell, "/dialog/canConfirm");
    let cancelled = shell.run("breakpoints.cancel-dialog", &[]);

    // Assert
    assert!([&without, &empty.0, &second].iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{without:?} {empty:?} {second:?}");
    assert_eq!((empty.1, can_confirm), (json!(false), json!(true)));
    assert_eq!((cancelled, field(&shell, "/dialog")), (CommandOutcome::Completed, Value::Null));
    assert_eq!(shell.rows().len(), 3, "no group was made");
}

/// Covers BREAKPOINT-062, BREAKPOINT-063 and BREAKPOINT-068: the menu of a row has the rows of the capture, and check marks at what holds.
#[test]
fn menu_when_rows_are_selected_should_have_the_rows_of_the_capture() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    put_into_new_group(&shell, "5", "Slow");
    select(&shell, "5");

    // Act
    let rows = field(&shell, "/contextMenu");
    let submenu = |index: usize| menu(&rows.pointer(&format!("/{index}/rows")).cloned().unwrap_or_default());

    // Assert
    let expected = [
        "Delete",
        "-",
        "Go To Source Code",
        "!Go To Disassembly",
        "-",
        "Settings...",
        "Edit labels...",
        "-",
        "Export selected...",
        "-",
        "Sort by",
        "Add to Breakpoint Group",
    ];
    assert_eq!(menu(&rows), expected);
    assert_eq!(submenu(10), ["Disable sorting", "-", "+Name", "Condition", "Label", "Hit Count", "-", "+Sort Ascending", "Sort Descending"]);
    assert_eq!(submenu(11), ["New breakpoint group...", "-", "+Slow", "-", "No group"]);
}

/// Covers BREAKPOINT-074: the selection can grow and be switched as a whole, and a row that is not there is refused.
#[test]
fn switch_selected_when_run_should_switch_every_selected_breakpoint() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let refused =
        [select(&shell, "6"), select(&shell, "many"), shell.run("breakpoints.select-row", &[("group", "None")]), shell.run("breakpoints.select-row", &[])];
    shell.run("breakpoints.select-all", &[]);

    // Act
    shell.run("breakpoints.switch-selected", &[]);
    let off = shell.lines();
    shell.run("breakpoints.switch-selected", &[]);

    // Assert
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!(off, [(5, false), (5, false), (7, false)]);
    assert_eq!(shell.lines(), [(5, true), (5, true), (7, true)]);
}

/// Covers BREAKPOINT-042: going to the source opens the file with the caret at the statement.
#[test]
fn go_to_source_when_run_should_put_the_caret_at_the_statement() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let without = shell.run("breakpoints.go-to-source", &[]);
    select(&shell, "7");

    // Act
    let outcome = shell.run("breakpoints.go-to-source", &[]);
    shell.run("debug.remove-breakpoint", &[]);

    // Assert
    assert_ne!(without, CommandOutcome::Completed);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.lines(), [(5, true), (5, true)], "the caret was on line 7");
}

/// Covers BREAKPOINT-065: Delete All of the window asks, and deletes what the search leaves.
#[test]
fn delete_shown_when_confirmed_should_delete_what_the_search_leaves() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    shell.run("breakpoints.search", &[("text", "cart")]);

    // Act
    let outcome = shell.run("breakpoints.delete-shown", &[]);
    let while_asking = shell.lines().len();
    let CommandOutcome::Asked { question } = &outcome else { panic!("{outcome:?}") };
    shell.run("window.answer-question", &[("question", &question.to_string()), ("answer", "yes")]);
    shell.run("breakpoints.search", &[("text", "")]);
    shell.choose_setting("debug.confirm-delete-all-breakpoints", json!(false));
    let left = shell.rows();
    let at_once = shell.run("breakpoints.delete-shown", &[]);

    // Assert
    assert_eq!((while_asking, left), (3, vec!["Apple.cs, line 5 character 9".to_owned()]));
    assert_eq!((at_once, shell.lines().len()), (CommandOutcome::Completed, 0));
}

/// Covers BREAKPOINT-070 and BREAKPOINT-075: with 10,000 breakpoints the state gives the first 200 rows, says how many there are, and a search finds any.
#[test]
fn rows_when_there_are_ten_thousand_should_give_the_first_and_count_all() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut entries = String::new();
    for line in 1..=10_000 {
        let separator = if line == 1 { "" } else { "," };
        write!(entries, "{separator}{{\"file\":\"Cart.cs\",\"line\":{line},\"column\":1,\"endLine\":{line},\"endColumn\":9,\"isEnabled\":true}}")
            .expect("a text takes everything");
    }
    let path = shell.files.write("Many.json", format!("{{\"kind\":\"rustide-breakpoints\",\"format\":1,\"groups\":[],\"breakpoints\":[{entries}]}}"));

    // Act
    shell.run("breakpoints.import", &[("path", &path.to_string_lossy())]);
    let (given, count) = (shell.rows().len(), field(&shell, "/rowCount"));
    shell.run("breakpoints.search", &[("text", "line 9999 ")]);

    // Assert
    assert_eq!((given, count), (200, json!(10_000)), "{}", shell.status());
    assert_eq!(shell.rows(), ["Cart.cs, line 9999 character 1"]);
}
