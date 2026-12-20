//! Behavior tests of AGENTS.md rule 62 for what a person does with the windows of Find in Files, driven through MCP alone.

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::{FIND_ALL, SharedWorkbench};

/// A class whose method `Add` has `Total` in lines 7 and 8.
const CART: &str = "class Cart
{
    int Total;

    void Add(int item)
    {
        Total += item;
        Total += 1;
    }
}
";

/// Returns the state `name` of Find in Files as an agent reads it.
fn state(shared: &SharedWorkbench, name: &str) -> Value {
    shared.agent_call(&format!("state_find-in-files_{name}"), json!({})).0
}

/// Returns the lines of the results.
fn lines(shared: &SharedWorkbench) -> Vec<Value> {
    let results = shared.results();
    results.pointer("/results").and_then(Value::as_array).into_iter().flatten().filter_map(|item| item.get("line").cloned()).collect()
}

/// Covers FINDFILES-010, FINDFILES-064, FINDFILES-087 and QUICKFIND-038: an agent searches in the block at the caret, whose label the results repeat, and in
/// the selection. What the user chose stays. Without a selection it is told why nothing runs.
#[test]
fn find_all_when_an_agent_names_a_part_of_the_document_should_search_only_there() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", CART).display().to_string();
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.person_runs("file.open-file", &[("path", &path)]);
    let select = |anchor: usize, head: usize| {
        let outcome = shared.person_runs("editor.set-selection", &[("path", &path), ("anchor", &anchor.to_string()), ("head", &head.to_string())]);
        assert_eq!(outcome, CommandOutcome::Completed, "the selection cannot be set");
    };
    let find_in = |part: &str| shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": "current-document", "documentPart": part }));
    let second = CART.rfind("Total").expect("the class has the word");
    // Nobody has needed the blocks yet, so this is refused, and they are known afterwards.
    find_in("current-block");
    let before = state(&shared, "search");

    // Act
    select(second, second);
    let (_, is_refused) = find_in("current-selection");
    let (_, has_failed) = find_in("current-block");
    let (in_block, description) = (lines(&shared), state(&shared, "results-window")["description"].clone());
    select(second, second + "Total".len());
    let (_, has_failed_again) = find_in("current-selection");

    // Assert
    assert_eq!([has_failed, has_failed_again], [false; 2], "the argument documentPart is refused");
    assert!(is_refused, "it searched in a selection that is not there");
    assert_eq!(in_block, [7, 8]);
    assert_eq!(description, "Find all \"Total\", Current block (void Cart.Add(int item))");
    assert_eq!(lines(&shared), [8]);
    let after = state(&shared, "search");
    assert_eq!(after["documentPart"], "entire-document");
    assert_eq!((&after["lookIn"], &after["documentPart"]), (&before["lookIn"], &before["documentPart"]));
}

/// Covers FINDFILES-010, FINDFILES-064 and FINDFILES-087: an agent leaves the folders below out, and the choice of the user stays.
#[test]
fn find_all_when_an_agent_leaves_subfolders_out_should_search_only_the_folder() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/Models/Item.cs"];
    for name in names {
        files.write(name, "one Total here\n");
    }
    files.add_project("App", &names);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let folder = files.path("Shop/App").display().to_string();

    // Act
    let calls = ["false", "true"].map(|includes| {
        let (_, has_failed) = shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": folder, "includeSubfolders": includes }));
        assert!(!has_failed, "the argument includeSubfolders is refused");
        shared.found_files()
    });

    // Assert
    assert_eq!(calls, [vec!["Cart.cs".to_owned()], vec!["Cart.cs".to_owned(), "Item.cs".to_owned()]]);
    assert_eq!(state(&shared, "search")["includeSubfolders"], true);
}

/// Covers FINDFILES-040, FINDFILES-074 and FINDFILES-088: an agent shows Path, hides Code and groups by Extension too, and reads the rows as a person sees
/// them. While the search has ended, the last line has its numbers.
#[test]
fn toggle_column_when_an_agent_runs_it_should_change_the_list_that_it_reads() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "int Total;\n");
    let folder = files.path("Shop/App").display().to_string();
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.open_window();
    shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": "entire-solution" }));

    // Act
    let calls = [
        ("command_find-in-files_toggle-column", json!({ "column": "path" })),
        ("command_find-in-files_toggle-column", json!({ "column": "code" })),
        ("command_find-in-files_toggle-grouping", json!({ "level": "extension" })),
    ]
    .map(|(command, arguments)| shared.agent_call(command, arguments).1);

    // Assert
    assert_eq!(calls, [false; 3], "a command is refused or not there");
    let window = state(&shared, "results-window");
    let columns: Vec<&Value> = window["columns"].as_array().into_iter().flatten().map(|column| &column["column"]).collect();
    assert_eq!(columns, ["file", "line", "column", "path"]);
    assert_eq!(window["grouping"], "path-then-file-then-extension");
    let result = window["rows"].as_array().and_then(|rows| rows.iter().find(|row| row["kind"] == "result")).cloned().unwrap_or_default();
    assert_eq!((&result["path"], &result["extension"]), (&json!(folder), &json!(".cs")), "{window}");
    assert!(window["summary"].as_str().is_some_and(|line| line.starts_with("Matching lines: 1 ")), "{window}");
}

/// Covers FINDFILES-086 and FINDFILES-089: an agent filters by the values of a column and reads what is shown. The list of the values is for the user only.
#[test]
fn filter_column_when_an_agent_runs_it_should_hide_the_results_that_it_names() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/LICENSE"];
    for name in names {
        files.write(name, "one Total here\n");
    }
    files.add_project("App", &names);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.open_window();
    shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": "entire-solution" }));
    let shown_files = |window: &Value| -> Vec<Value> {
        let rows = window["rows"].as_array().into_iter().flatten();
        rows.filter(|row| row["kind"] == "result").map(|row| row["file"].clone()).collect()
    };

    // Act
    let (_, has_failed) = shared.agent_call("command_find-in-files_filter-column", json!({ "column": "extension", "value": ".cs", "isShown": "false" }));
    let (_, is_list_refused) = shared.agent_call("command_find-in-files_show-column-filter", json!({ "column": "file" }));

    // Assert
    let window = state(&shared, "results-window");
    assert!(!has_failed, "the command filter-column is refused or not there");
    assert_eq!((shown_files(&window), &window["columnFilters"]), (vec![json!("LICENSE")], &json!(["extension"])), "{window}");
    assert!(is_list_refused && window["columnFilter"] == Value::Null, "{window}");
    assert_eq!(shared.found_files(), ["Cart.cs", "LICENSE"]);
    let (_, has_failed_again) = shared.agent_call("command_find-in-files_filter-column", json!({ "column": "extension", "isShown": "true" }));
    assert_eq!((has_failed_again, shown_files(&state(&shared, "results-window")).len()), (false, 2));
    let outcome = shared.person_runs("find-in-files.show-column-filter", &[("column", "file")]);
    assert_eq!(outcome, CommandOutcome::Completed, "the user cannot open the list");
}

/// Covers FINDFILES-090: an agent sorts the results, reads them in their order and goes to the first one, and takes the sorting back.
#[test]
fn sort_results_when_an_agent_runs_it_should_order_the_rows_that_it_reads() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/Price.cs"];
    files.write(names[0], "Total\n");
    files.write(names[1], "\nTotal\n");
    files.add_project("App", &names);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.open_window();
    shared.agent_call("command_find-in-files_group-by", json!({ "grouping": "none" }));
    shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": "entire-solution" }));
    let read = || {
        let window = state(&shared, "results-window");
        let rows: Vec<Value> = window["rows"].as_array().into_iter().flatten().map(|row| row["file"].clone()).collect();
        (rows, window["sorting"].clone())
    };
    let before = read();

    // Act
    let (_, has_failed) = shared.agent_call("command_find-in-files_sort-results", json!({ "column": "line", "direction": "down" }));
    let sorted = read();
    let (_, has_step_failed) = shared.agent_call("command_find-in-files_next-result", json!({}));
    let opened = shared.open_documents();
    let (_, is_nonsense_refused) = shared.agent_call("command_find-in-files_sort-results", json!({ "column": "weight", "direction": "up" }));
    let (_, has_undoing_failed) = shared.agent_call("command_find-in-files_sort-results", json!({ "direction": "none" }));

    // Assert
    assert_eq!([has_failed, has_step_failed, is_nonsense_refused, has_undoing_failed], [false, false, true, false], "sort-results is refused or not there");
    assert_eq!(before, (vec![json!("Cart.cs"), json!("Price.cs")], Value::Null));
    assert_eq!(sorted, (vec![json!("Price.cs"), json!("Cart.cs")], json!({ "column": "line", "direction": "down" })));
    assert_eq!(opened, [files.path(names[1]).display().to_string()]);
    assert_eq!(read(), before);
}
