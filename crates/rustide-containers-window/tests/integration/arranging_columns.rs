//! Integration tests for the widths and the order of the columns of the details (CONTAINERS-046, with LISTCOL-001 to LISTCOL-012). What every list has in
//! common is tested with the list itself.

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    Setting, SettingsRegistry,
    fixtures::{drag_column_line, drag_heading_before},
};
use serde_json::{Value, json};

use crate::containers_shell::{ContainersShell, WINDOW_STATE, bounds_of};

/// Moves the column of the argument `column` before that of the argument `before`.
const MOVE_COLUMN: &str = "containers.move-column";

/// Makes the column of the argument `column` as wide as the argument `width` says.
const SET_COLUMN_WIDTH: &str = "containers.set-column-width";

/// Returns the ids of the columns of `details`.
fn columns(details: &Value) -> Vec<String> {
    details["columns"].as_array().into_iter().flatten().filter_map(|column| column["column"].as_str()).map(str::to_owned).collect()
}

/// Returns the arrangement that is kept in the settings.
fn kept(shell: &ContainersShell) -> Value {
    let setting = Setting { name: "containers.columns", default: Value::Null, description: "" };
    shell.context.read(|app| SettingsRegistry::get(app, &setting))
}

/// Covers CONTAINERS-046, LISTCOL-002 and LISTCOL-010: a heading that is dragged takes its column with it, and the settings keep the order. Tables with the
/// same columns share their order, and the others keep theirs.
#[test]
fn heading_when_dragged_should_move_its_column_in_every_table_that_has_it() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.select_container("web-shop");
    window.run_until_parked();

    // Act
    drag_heading_before(&mut window, "containers-details", "value", "name");
    let environment = shell.details();
    let labels = shell.show_tab("containers.show-labels");
    let ports = shell.show_tab("containers.show-ports");

    // Assert
    assert_eq!([columns(&environment), columns(&labels)], [["value", "name"], ["value", "name"]]);
    assert_eq!(columns(&ports), ["containerPort", "hostPort", "hostIpAddress", "portType"]);
    assert_eq!(environment["rows"][0], json!({ "name": "SHOP_NAME", "value": "Sample Shop" }));
    assert_eq!(kept(&shell).get("order"), Some(&json!(["value", "name"])));
}

/// Covers CONTAINERS-046, LISTCOL-001 and LISTCOL-010: a line that is dragged changes the column at its left, the settings keep the width, and the column has
/// it again when its tab is shown again.
#[test]
fn line_when_dragged_should_change_the_width_and_keep_it() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.select_container("web-shop");
    let before = bounds_of(&mut window, "containers-details-heading-name").expect("the heading is drawn").size.width;

    // Act
    let wider = drag_column_line(&mut window, "containers-details", "name", 30.0);
    shell.show_tab("containers.show-ports");
    let details = shell.show_tab("containers.show-environment");

    // Assert
    assert!((wider - before - px(30.0)).abs() < px(1.0), "{before:?} became {wider:?}");
    assert_eq!(details["columnWidths"]["name"], json!(usize::from(wider.round())));
    assert_eq!(bounds_of(&mut window, "containers-details-heading-name").map(|drawn| drawn.size.width), Some(wider));
    assert!(kept(&shell).pointer("/widths/name").is_some(), "{}", kept(&shell));
}

/// Covers CONTAINERS-046 and LISTCOL-011: whatever tab is shown, also one without a table, and before the window was ever shown, the commands change the
/// arrangement that is kept, and the table has it when its tab is shown.
#[test]
fn column_commands_when_their_table_is_not_shown_should_arrange_it_all_the_same() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");

    // Act
    let before_the_window = shell.run(MOVE_COLUMN, &[("column", "driver"), ("before", "type")]);
    shell.show();
    shell.select_container("web-shop");
    let text = shell.show_tab("containers.show-details");
    let on_a_tab_of_text = shell.run(SET_COLUMN_WIDTH, &[("column", "source"), ("width", "90")]);
    let volumes = shell.show_tab("containers.show-volumes");

    // Assert
    assert_eq!([before_the_window, on_a_tab_of_text], [(); 2].map(|()| CommandOutcome::Completed));
    assert_eq!((&text["columns"], &text["columnWidths"]), (&json!([]), &json!({})));
    assert_eq!(columns(&volumes), ["driver", "type", "source", "destination", "permissions"]);
    assert_eq!((&volumes["columnWidths"]["source"], &volumes["columnWidths"]["driver"]), (&json!(90), &Value::Null));
}

/// Covers CONTAINERS-046 and LISTCOL-011: every column of every table can be moved, and without the argument `before` it becomes the last one.
#[test]
fn move_column_when_no_other_column_is_named_should_make_each_column_the_last_one() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let select = |is_image: bool| if is_image { shell.select_image("sample/web-shop:1.0") } else { shell.select_container("web-shop") };
    let tables = [
        ("containers.show-environment", false),
        ("containers.show-labels", false),
        ("containers.show-ports", false),
        ("containers.show-volumes", false),
        ("containers.show-layers", true),
    ];

    for (tab, is_image) in tables {
        shell.run(if is_image { "containers.show-images" } else { "containers.show-containers" }, &[]);
        assert!(shell.wait_for(WINDOW_STATE), "{tab}: the list is read in time");
        select(is_image);
        for column in columns(&shell.show_tab(tab)) {
            // Act
            let outcome = shell.run(MOVE_COLUMN, &[("column", &column)]);

            // Assert
            assert_eq!((outcome, columns(&shell.details()).last()), (CommandOutcome::Completed, Some(&column)), "{tab}");
        }
    }
}

/// Covers CONTAINERS-046 and LISTCOL-011: a column cannot be moved before one of another table, and an empty `before` names no column. Both are refused with a
/// message, and nothing changes.
#[test]
fn move_column_when_the_other_column_makes_no_sense_should_refuse() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.run(MOVE_COLUMN, &[("column", "driver"), ("before", "type")]);
    let before = kept(&shell);

    for (case, other) in [("a column of another table", "name"), ("an empty text", "")] {
        // Act
        let outcome = shell.run(MOVE_COLUMN, &[("column", "driver"), ("before", other)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(&format!("\"{other}\""))), "case: {case}: {outcome:?}");
        assert_eq!(kept(&shell), before, "case: {case}");
    }
}
