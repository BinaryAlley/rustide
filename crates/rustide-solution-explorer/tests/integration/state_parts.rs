//! Integration tests for reading the Solution Explorer's state in parts (specs/shell/reading-long-state.md).

use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::search_shell::{SearchShell, rows_of};

/// The fields of the state that are about the list and the part of it, and differ between parts.
const PART_FIELDS: [&str; 2] = ["rows", "firstRow"];

/// Returns the shell with the sample solution open and exactly `row_count` rows: the project Sample.Library is expanded and holds as many files as that takes.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_rows(row_count: usize) -> Result<SearchShell, String> {
    let shell = SearchShell::with_solution()?;
    shell.load.evaluate_project_with("Sample.Library", &["Invoice0000.cs"]);
    shell.context.run_until_parked();
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    let file_count = (row_count + 1).checked_sub(shell.rows().len()).filter(|count| *count <= row_count).ok_or("the project's file is not shown")?;
    let names: Vec<String> = (0..file_count).map(|index| format!("Invoice{index:04}.cs")).collect();
    shell.load.evaluate_project_with("Sample.Library", &names.iter().map(String::as_str).collect::<Vec<_>>());
    shell.context.run_until_parked();
    Ok(shell)
}

/// Returns the field `name` of `state` as a number, or `None` when it holds none.
fn number(state: &Value, name: &str) -> Option<usize> {
    state.get(name)?.as_u64().and_then(|value| usize::try_from(value).ok())
}

/// Returns `state` without the fields that differ between its parts.
fn other_fields(state: &Value) -> Value {
    let mut others = state.clone();
    if let Some(fields) = others.as_object_mut() {
        fields.retain(|name, _| !PART_FIELDS.contains(&name.as_str()));
    }
    others
}

/// Returns the position in the part `state` of the row that is marked as selected.
fn marked_row(state: &Value) -> Option<usize> {
    rows_of(state).iter().position(|row| row.get("isSelected") == Some(&json!(true)))
}

/// Covers LONGSTATE-001, LONGSTATE-002, QUESTION-060 and UNDOREDO-063.
#[test]
fn create_when_called_should_register_the_tree_as_a_long_state() {
    // Arrange
    let cases = [
        ("solution-explorer.tree", true),
        ("shell.question", true),
        ("shell.undo-steps", true),
        ("shell.redo-steps", true),
        ("shell.docking", false),
        ("shell.documents", false),
    ];

    // Act
    let shell = SearchShell::new().expect("the shell can be set up");

    // Assert
    let registered: Vec<&str> = shell.context.read(StateRegistry::states).into_iter().map(|(id, _)| id).collect();
    for (id, is_long) in cases {
        assert!(registered.contains(&id), "{id} is registered: {registered:?}");
        assert_eq!(shell.context.read(|app| StateRegistry::is_long(app, id)), is_long, "{id}");
    }
}

/// Covers LONGSTATE-011 and LONGSTATE-012.
#[test]
fn read_part_when_the_tree_has_about_1000_rows_should_return_no_more_than_asked_for_and_allowed() {
    for row_count in [1_000, 1_001] {
        // Arrange
        let shell = shell_with_rows(row_count).expect("the shell can be set up");
        let cases = [
            (None, None, 200),
            (None, Some(0), 0),
            (None, Some(1), 1),
            (None, Some(999), 999),
            (None, Some(1_000), 1_000),
            (None, Some(1_001), 1_000),
            (None, Some(usize::MAX), 1_000),
            (Some(1), Some(1_000), row_count - 1),
            (Some(row_count - 1), None, 1),
        ];

        for (start, count, expected) in cases {
            // Act
            let part = shell.part(start, count);

            // Assert
            let case = format!("{row_count} rows, start: {start:?}, count: {count:?}");
            assert_eq!(rows_of(&part).len(), expected, "{case}");
            assert_eq!((number(&part, "rowCount"), number(&part, "firstRow")), (Some(row_count), Some(start.unwrap_or(0))), "{case}");
        }
        assert_eq!(shell.state(), shell.part(None, None), "a read without a part");
    }
}

/// Covers LONGSTATE-013 and LONGSTATE-020.
#[test]
fn read_part_when_start_is_at_or_past_the_end_should_return_no_rows_and_the_start_asked_for() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let row_count = shell.rows().len();

    for start in [row_count, row_count + 1, usize::MAX] {
        // Act
        let part = shell.part(Some(start), None);

        // Assert
        assert_eq!(part.get("rows"), Some(&json!([])), "start: {start}");
        assert_eq!((number(&part, "rowCount"), number(&part, "firstRow")), (Some(row_count), Some(start)), "start: {start}");
        assert_eq!(other_fields(&part), other_fields(&shell.state()), "start: {start}");
    }
}

/// Covers LONGSTATE-001, LONGSTATE-002 and LONGSTATE-023: every part of a tree with nodes of many kinds and depths, and of the results of a search in it, is
/// what the whole list has at its place, and the other fields are always there in full.
#[test]
fn read_part_when_any_part_is_asked_for_should_return_the_rows_at_that_place_of_the_whole_list() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    for node in ["docs", "Sample.App", "Dependencies", "Packages", "Models", "Sample.Library.Tests"] {
        shell.run_on("solution-explorer.expand-node", node);
    }
    shell.run_on("solution-explorer.select-node", "Customer.cs");

    for search in [None, Some("customer")] {
        if let Some(text) = search {
            shell.search_for(text);
        }
        let whole = shell.state();
        let rows = rows_of(&whole);
        assert!(rows.len() > 10, "search: {search:?}, rows: {rows:?}");
        for start in 0..=rows.len() + 1 {
            for count in 0..=rows.len() + 1 {
                // Act
                let part = shell.part(Some(start), Some(count));

                // Assert
                let expected: Vec<Value> = rows.iter().skip(start).take(count).cloned().collect();
                assert_eq!(rows_of(&part), expected, "search: {search:?}, start: {start}, count: {count}");
                assert_eq!(other_fields(&part), other_fields(&whole), "search: {search:?}, start: {start}, count: {count}");
            }
        }
    }
}

/// Covers LONGSTATE-002, LONGSTATE-012 and LONGSTATE-023: part by part an agent gets every row of a long list once and in order.
#[test]
fn read_part_when_a_long_list_is_read_part_by_part_should_give_every_row_once_in_order() {
    // Arrange
    let shell = shell_with_rows(2_300).expect("the shell can be set up");

    for search in [None, Some("invoice")] {
        if let Some(text) = search {
            shell.search_for(text);
        }
        for count in [7, 200, 1_000, 5_000] {
            // Act
            let rows = shell.rows_in_parts_of(count);

            // Assert
            let texts = rows.iter().filter_map(|row| row.get("text").and_then(Value::as_str));
            let files: Vec<&str> = texts.filter(|text| text.starts_with("Invoice")).collect();
            let expected: Vec<String> = (0..files.len()).map(|index| format!("Invoice{index:04}.cs")).collect();
            assert!(files == expected, "search: {search:?}, count: {count}, files: {files:?}");
            assert!(files.len() > 2_000, "search: {search:?}, count: {count}");
            assert_eq!(number(&shell.state(), "rowCount"), Some(rows.len()), "search: {search:?}, count: {count}");
        }
    }
}

/// Covers LONGSTATE-020 and LONGSTATE-022.
#[test]
fn read_part_when_no_solution_is_open_should_return_no_rows_of_0() {
    // Arrange
    let shell = SearchShell::new().expect("the shell can be set up");

    for (start, count) in [(None, None), (Some(0), Some(0)), (Some(5), Some(10)), (Some(usize::MAX), Some(usize::MAX))] {
        // Act
        let part = shell.part(start, count);

        // Assert
        assert_eq!(part.get("rows"), Some(&json!([])), "start: {start:?}, count: {count:?}");
        assert_eq!((number(&part, "rowCount"), number(&part, "firstRow")), (Some(0), Some(start.unwrap_or(0))), "start: {start:?}, count: {count:?}");
        assert_eq!(part.get("selectedRow"), Some(&Value::Null), "start: {start:?}, count: {count:?}");
    }
}

/// Covers LONGSTATE-022: the position is that in the whole list, whichever part is read.
#[test]
fn read_part_when_a_row_is_selected_should_tell_its_row_inside_and_outside_the_part() {
    // Arrange
    let shell = shell_with_rows(1_001).expect("the shell can be set up");
    let without_selection = shell.part(None, None);
    let rows = shell.rows_in_parts_of(1_000);
    let row = 700;
    let key = rows.get(row).and_then(|found| found.get("key")).and_then(Value::as_str).unwrap_or_default();
    shell.run("solution-explorer.select-node", &[("node", key)]);
    let cases = [(650, 100, Some(50)), (row, 1, Some(0)), (row - 1, 1, None), (row + 1, 200, None), (0, 200, None), (0, 0, None)];

    for (start, count, expected) in cases {
        // Act
        let part = shell.part(Some(start), Some(count));

        // Assert
        assert_eq!(number(&part, "selectedRow"), Some(row), "start: {start}, count: {count}");
        assert_eq!(part.get("selectedNode"), Some(&json!(key)), "start: {start}, count: {count}");
        assert_eq!(marked_row(&part), expected, "start: {start}, count: {count}");
    }
    assert_eq!(without_selection.get("selectedRow"), Some(&Value::Null), "nothing was selected");
}

/// Covers LONGSTATE-022: an item that is selected but inside a collapsed one has no row.
#[test]
fn read_part_when_the_selected_item_is_not_shown_should_tell_no_row() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "docs");
    let readme = shell.key("readme.md");
    shell.run_on("solution-explorer.select-node", "readme.md");
    let shown = shell.part(None, None);
    shell.run_on("solution-explorer.collapse-node", "docs");

    // Act
    let hidden = shell.part(None, None);

    // Assert
    shell.run_on("solution-explorer.expand-node", "docs");
    let shown_again = shell.part(None, None);
    assert_eq!(hidden.get("selectedNode"), Some(&json!(readme)), "it is still selected");
    assert_eq!(hidden.get("selectedRow"), Some(&Value::Null));
    for state in [&shown, &shown_again] {
        assert_ne!(marked_row(state), None);
        assert_eq!(number(state, "selectedRow"), marked_row(state));
    }
}

/// Covers LONGSTATE-002 and LONGSTATE-022: while results are shown the row is that among them, and none when nothing was found to select.
#[test]
fn read_part_when_results_are_shown_should_tell_the_selected_row_among_them() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.select-node", "Sample.Library.Tests");
    shell.search_for("nothing is called this");
    let without_matches = shell.part(None, None);
    shell.search_for("customer");
    let first_match = shell.part(None, None);
    shell.run_on("solution-explorer.select-node", "MyCustomerHelper.cs");

    // Act
    let selected = shell.part(None, Some(0));

    // Assert
    let position = shell.rows_in_parts_of(1_000).iter().position(|row| row.get("text") == Some(&json!("MyCustomerHelper.cs")));
    assert_eq!(without_matches.get("selectedRow"), Some(&Value::Null));
    assert_ne!(marked_row(&first_match), None, "a finished search selects its first match");
    assert_eq!(number(&first_match, "selectedRow"), marked_row(&first_match));
    assert_ne!(position, None);
    assert_ne!(position, marked_row(&first_match));
    assert_eq!(number(&selected, "selectedRow"), position);
}

/// Covers LONGSTATE-021: while a search replaces the rows, every answer counts the rows it holds and says what they are the results of.
#[test]
fn read_part_when_a_search_is_running_should_always_belong_to_one_moment() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let full_row_count = shell.rows().len();

    // Act
    shell.start("solution-explorer.search-for", &[("text", "customer")]);

    // Assert
    let mut seen = Vec::new();
    shell.at_each_step(|state| {
        let has_results = state.pointer("/search/resultsFor") == Some(&json!("customer"));
        let rows = rows_of(state);
        assert_eq!(number(state, "rowCount"), Some(rows.len()), "state: {state}");
        assert_eq!(rows.iter().any(|row| row.get("isMatch") == Some(&json!(true))), has_results, "state: {state}");
        assert!(has_results || rows.len() == full_row_count, "state: {state}");
        seen.push(has_results);
    });
    assert_eq!((seen.first(), seen.last()), (Some(&false), Some(&true)));
}

/// Covers LONGSTATE-013 and LONGSTATE-021: the next read is of the list as it is then, and says so.
#[test]
fn read_part_when_the_tree_became_shorter_since_the_last_read_should_tell_the_new_number_of_rows() {
    // Arrange
    let shell = shell_with_rows(500).expect("the shell can be set up");
    let before = shell.part(Some(400), None);
    shell.run("solution-explorer.collapse-all", &[]);

    // Act
    let after = shell.part(Some(400), None);

    // Assert
    assert_eq!((number(&before, "rowCount"), rows_of(&before).len()), (Some(500), 100));
    assert_eq!(number(&after, "rowCount"), Some(shell.rows().len()));
    assert_eq!((number(&after, "firstRow"), rows_of(&after).len()), (Some(400), 0));
}
