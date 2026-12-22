//! Hostile-input tests for the Task List: input that nobody meant well (TASKLIST-014, TASKLIST-067), except what keeps agents within their limits, which has
//! tests of its own.

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::task_list_shell::{SHOP_TASKS, SHOW, TaskListShell, shop};

/// Covers TASKLIST-014 and TASKLIST-067: a file that is missing, is a folder, is not text or is empty has no tasks and stops nothing; the state counts
/// those that could not be read as text.
#[test]
fn show_when_files_cannot_be_read_should_list_the_tasks_of_the_others_and_count_them() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Depot/Good.cs", "// TODO: stays\n");
    files.write("Shop/Depot/Empty.cs", "");
    files.write("Shop/Depot/Binary.cs", [b'/', b'/', b' ', b'T', b'O', b'D', b'O', 0, 0xFF, 0xFE, 0, 0, 1, 2, 3]);
    fs::create_dir_all(files.path("Shop/Depot/Folder.cs")).expect("a folder can be made among the files of the test");
    files.add_project("Depot", &["Shop/Depot/Good.cs", "Shop/Depot/Empty.cs", "Shop/Depot/Binary.cs", "Shop/Depot/Folder.cs", "Shop/Depot/Missing.cs"]);

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    assert_eq!(shell.descriptions(), ["TODO: stays"]);
    assert_eq!(
        (shell.entries_field("unreadFiles"), shell.entries_field("isLooking")),
        (json!(3), json!(false)),
        "the binary one, the folder and the missing one"
    );
}

/// Covers TASKLIST-067: a file that is read again after it became unreadable loses its tasks, and gets them back when it can be read again.
#[test]
fn show_when_a_file_goes_and_comes_back_should_follow_it() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let cart = files.path("Shop/Shop.App/Cart.cs");
    let text = fs::read_to_string(&cart).expect("the test wrote the file");
    fs::remove_file(&cart).expect("the test wrote the file");

    // Act
    shell.run(SHOW, &[]);
    let without = (shell.descriptions().len(), shell.entries_field("unreadFiles"));
    files.write("Shop/Shop.App/Cart.cs", text);
    shell.run(SHOW, &[]);

    // Assert
    assert_eq!(without, (SHOP_TASKS.len() - 2, json!(1)));
    assert_eq!((shell.descriptions(), shell.entries_field("unreadFiles")), (SHOP_TASKS.map(str::to_owned).to_vec(), json!(0)));
}

/// Covers TASKLIST-014 and TASKLIST-067: a line that is very long is one task whose description is cut.
#[test]
fn show_when_a_line_is_very_long_should_list_one_task_with_a_cut_description() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Depot/Long.cs", format!("// TODO {}\n// HACK: after it\n", "x ".repeat(1_000_000)));
    files.add_project("Depot", &["Shop/Depot/Long.cs"]);

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    let lengths: Vec<usize> = shell.descriptions().iter().map(|description| description.chars().count()).collect();
    assert_eq!(lengths, [1_003, 14]);
}

/// Covers TASKLIST-067 and TASKLIST-070: a setting of the tokens that somebody wrote by hand counts as far as it can, and one that is no list of tokens
/// counts as if the user had chosen nothing.
#[test]
fn tokens_when_the_setting_was_written_by_hand_should_take_what_can_be_tokens() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let names = || -> Vec<String> {
        let tokens = shell.entries_field("tokens");
        tokens.as_array().into_iter().flatten().filter_map(|token| token.get("name").and_then(Value::as_str)).map(str::to_owned).collect()
    };
    let many: Vec<Value> = (0..1_000).map(|number| json!({ "name": format!("T{number}"), "priority": "low" })).collect();
    let odd = json!([
        { "name": "", "priority": "high" },
        { "name": "   ", "priority": "high" },
        { "name": "x".repeat(10_000), "priority": "high" },
        { "name": "undone", "priority": "high" },
        { "name": "UNDONE", "priority": "low" },
    ]);

    // Act
    shell.choose_setting("task-list.tokens", Value::Array(many));
    let of_many = names().len();
    shell.choose_setting("task-list.tokens", odd);
    let of_odd = (names(), shell.descriptions());
    shell.choose_setting("task-list.tokens", json!([]));
    let of_none = names();
    shell.choose_setting("task-list.tokens", json!({ "TODO": "high" }));

    // Assert
    assert_eq!(of_many, 100);
    assert_eq!(of_odd.0, ["undone", "TODO"]);
    assert_eq!(of_odd.1.len(), 5, "the four of TODO and the one of UNDONE: {:?}", of_odd.1);
    assert_eq!(of_none, ["TODO"]);
    assert_eq!(names(), ["HACK", "TODO", "UNDONE", "UnresolvedMergeConflict"], "no list of tokens: as if nothing was chosen");
    assert_eq!(shell.descriptions(), SHOP_TASKS);
}

/// Covers TASKLIST-067: a text of the search box that is very long, or has characters that mean something in patterns, is only a text.
#[test]
fn search_when_the_text_is_long_or_has_characters_of_patterns_should_take_it_as_a_text() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Depot/Marks.cs", "// TODO: a.b (c) [d] \\w+ ^$ {2}\n// TODO: axb\n");
    files.add_project("Depot", &["Shop/Depot/Marks.cs"]);
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    let long = "(a+)+".repeat(200_000);

    // Act
    let shown: Vec<(CommandOutcome, Vec<String>)> = ["a.b", "(c)", "[d]", "\\w+", "^$", "{2}", ".*", &long]
        .into_iter()
        .map(|text| (shell.run("task-list.search", &[("text", text)]), shell.row_texts()))
        .collect();

    // Assert
    let first = vec!["TODO: a.b (c) [d] \\w+ ^$ {2}".to_owned()];
    let expected = [first.clone(), first.clone(), first.clone(), first.clone(), first.clone(), first, Vec::new(), Vec::new()];
    assert_eq!(shown.iter().map(|(_, rows)| rows.clone()).collect::<Vec<_>>(), expected);
    assert!(shown.iter().all(|(outcome, _)| *outcome == CommandOutcome::Completed));
    assert_eq!(shell.window_state("search"), json!(long));
}
