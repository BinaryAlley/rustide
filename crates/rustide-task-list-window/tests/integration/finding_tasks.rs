//! Integration tests for what a task is and for how the list is kept up to date (TASKLIST-010 to TASKLIST-030, TASKLIST-060).

use std::collections::HashSet;

use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::task_list_shell::{SHOP_TASKS, SHOW, TaskListShell, shop, text_in};

/// Returns the task of `shell` that says `description`, or null.
fn task(shell: &TaskListShell, description: &str) -> Value {
    shell.tasks().into_iter().find(|task| text_in(task, "description") == description).unwrap_or_default()
}

/// Covers TASKLIST-020: before somebody asks for the list nothing is read, and the state says so.
#[test]
fn entries_when_nobody_has_asked_for_the_list_should_not_have_begun() {
    // Arrange
    let files = shop();

    // Act
    let shell = TaskListShell::new(&files).expect("the shell can be set up");

    // Assert
    assert_eq!(shell.entries_field("hasBegun"), json!(false));
    assert_eq!(shell.entries_field("isLooking"), json!(false));
    assert_eq!(shell.entries_field("entryCount"), json!(0));
    assert_eq!(shell.descriptions(), Vec::<String>::new());
}

/// Covers TASKLIST-010, TASKLIST-011, TASKLIST-012, TASKLIST-030 and TASKLIST-060: the comments that begin with a token are listed by priority, project, path
/// and line, those without a project last, each with what the state says of it. A file in two projects has its tasks once, under the first by name.
#[test]
fn show_when_the_solution_has_tasks_should_list_each_with_its_project_its_file_and_its_place() {
    // Arrange
    let files = shop();

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    assert_eq!(shell.descriptions(), SHOP_TASKS);
    let shared = task(&shell, "TODO: share the prices");
    assert_eq!(
        (text_in(&shared, "project"), text_in(&shared, "file"), text_in(&shared, "token"), text_in(&shared, "priority")),
        ("Shop.App".to_owned(), files.path("Shop/Common/Shared.cs").display().to_string(), "TODO".to_owned(), "normal".to_owned())
    );
    assert_eq!((shared.get("line"), shared.get("column")), (Some(&json!(1)), Some(&json!(4))));
    let small = task(&shell, "todo: empty the cart");
    assert_eq!((text_in(&small, "token"), small.get("line")), ("TODO".to_owned(), Some(&json!(3))), "capitals do not matter");
    let conflict = task(&shell, "UnresolvedMergeConflict in the totals");
    assert_eq!((text_in(&conflict, "priority"), text_in(&conflict, "project")), ("high".to_owned(), "Shop.Core".to_owned()));
    assert_eq!((conflict.get("line"), conflict.get("column")), (Some(&json!(4)), Some(&json!(8))));
    assert_eq!(task(&shell, "TODO: write the sample").get("project"), Some(&Value::Null), "a file in a solution folder belongs to no project");
}

/// Covers TASKLIST-060: the other fields of the state, once everything is read.
#[test]
fn entries_when_everything_is_read_should_say_so_with_the_numbers_and_the_tokens() {
    // Arrange
    let files = shop();

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    let state = shell.entries_part(0, 2);
    let field = |name: &str| state.get(name).cloned().unwrap_or_default();
    assert_eq!((field("entryCount"), field("firstEntry")), (json!(7), json!(0)));
    assert_eq!(field("entries").as_array().map(Vec::len), Some(2), "only the part asked for");
    assert_eq!((field("hasBegun"), field("isLooking")), (json!(true), json!(false)));
    assert_eq!((field("unreadFiles"), field("filesLeftOut"), field("isCutOff")), (json!(0), json!(0), json!(false)));
    assert_eq!(
        field("tokens"),
        json!([
            { "name": "HACK", "priority": "normal" },
            { "name": "TODO", "priority": "normal" },
            { "name": "UNDONE", "priority": "normal" },
            { "name": "UnresolvedMergeConflict", "priority": "high" },
        ])
    );
}

/// Covers TASKLIST-060 and LONGSTATE-001: a part of the list begins where it was asked for.
#[test]
fn entries_when_a_later_part_is_asked_for_should_begin_there() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let part = shell.entries_part(5, 10);

    // Assert
    let said: Vec<String> = part.get("entries").and_then(Value::as_array).into_iter().flatten().map(|task| text_in(task, "description")).collect();
    assert_eq!(said, SHOP_TASKS.get(5..).unwrap_or_default());
    assert_eq!((part.get("firstEntry"), part.get("entryCount")), (Some(&json!(5)), Some(&json!(7))));
}

/// Covers TASKLIST-020 and TASKLIST-061: any command of the list begins looking, not only the one that shows the window.
#[test]
fn search_when_it_is_the_first_command_should_begin_looking() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::new(&files).expect("the shell can be set up");

    // Act
    shell.run("task-list.search", &[("text", "")]);

    // Assert
    assert_eq!(shell.entries_field("hasBegun"), json!(true));
    assert_eq!(shell.descriptions(), SHOP_TASKS);
}

/// Covers TASKLIST-020 and TASKLIST-060: while the files are read the state says that looking goes on.
#[test]
fn show_when_the_files_are_not_read_yet_should_say_that_it_is_looking() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::new(&files).expect("the shell can be set up");

    // Act
    shell.start(SHOW, &[]);

    // Assert
    assert_eq!((shell.entries_field("hasBegun"), shell.entries_field("isLooking")), (json!(true), json!(true)));
    shell.settle();
    assert_eq!(shell.entries_field("isLooking"), json!(false));
}

/// Covers TASKLIST-013 and TASKLIST-070: when the tokens change, every file is looked through again with the new ones, with each priority.
#[test]
fn tokens_when_the_setting_changes_should_look_through_every_file_again() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    shell.choose_setting(
        "task-list.tokens",
        json!([{ "name": "hack", "priority": "low" }, { "name": "UNDONE", "priority": "high" }, { "name": "TODO", "priority": "normal" }]),
    );

    // Assert
    let seen: Vec<_> = shell.tasks().iter().map(|task| (text_in(task, "description"), text_in(task, "token"), text_in(task, "priority"))).collect();
    let expected = [
        ("UNDONE: cancel an order", "UNDONE", "high"),
        ("TODO: share the prices", "TODO", "normal"),
        ("todo: empty the cart", "TODO", "normal"),
        ("TODO: greet the customer", "TODO", "normal"),
        ("TODO: write the sample", "TODO", "normal"),
        ("HACK the total is rounded here", "hack", "low"),
    ]
    .map(|(description, token, priority)| (description.to_owned(), token.to_owned(), priority.to_owned()));
    assert_eq!(seen, expected);
    assert_eq!(shell.entries_field("tokens").as_array().map(Vec::len), Some(3));
}

/// Covers TASKLIST-022 and TASKLIST-061: each time the window is shown, the files that changed on the disk are read again. A task that stayed keeps its id,
/// and a new one gets an id that no task had.
#[test]
fn show_when_a_file_changed_on_the_disk_should_list_its_new_tasks_and_keep_the_ids_of_the_others() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let ids_before: HashSet<String> = shell.tasks().iter().map(|task| text_in(task, "id")).collect();
    let stayed = (shell.id_of("TODO: greet the customer"), shell.id_of("todo: empty the cart"));
    files.write("Shop/Shop.App/Cart.cs", "// HACK: a new comment above\n\n// todo: empty the cart\n");

    // Act
    let unchanged = shell.descriptions();
    shell.run(SHOW, &[]);

    // Assert
    assert_eq!(unchanged, SHOP_TASKS, "a file that another program changes is noticed when the window is shown again");
    assert_eq!(shell.descriptions().get(2..4), Some(&["HACK: a new comment above".to_owned(), "todo: empty the cart".to_owned()][..]));
    assert_eq!((shell.id_of("TODO: greet the customer"), shell.id_of("todo: empty the cart")), stayed);
    assert!(!ids_before.contains(&shell.id_of("HACK: a new comment above")), "an id is not used again");
}

/// Covers TASKLIST-023: when the solution closes its tasks go, and those of a document that stays open stay.
#[test]
fn close_solution_when_a_document_stays_open_should_keep_only_its_tasks() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.open(&files.path("Shop/Shop.App/Cart.cs"));

    // Act
    shell.close_solution();

    // Assert
    let lines = shell.copied_by_a_person(&mut window);
    let cell = |line: usize, cell: usize| lines.get(line).and_then(|text| text.split('\t').nth(cell));
    assert_eq!((lines.len(), cell(0, 1), cell(1, 1)), (2, Some("HACK the total is rounded here"), Some("todo: empty the cart")), "{lines:?}");
    assert_eq!(cell(0, 2), Some(""), "no solution, no project");
}

/// Covers TASKLIST-022 and TASKLIST-023: when the tree of the solution changes, the tasks of the files that left go and those of the new ones come.
#[test]
fn open_solution_when_another_solution_is_opened_should_list_its_tasks_instead() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let mut other = SolutionOnDisk::new();
    other.write("Shop/Depot/Shelf.cs", "// UNDONE: count the shelves\n");
    other.add_project("Depot", &["Shop/Depot/Shelf.cs"]);

    // Act
    shell.close_solution();
    let without = shell.descriptions();
    shell.open_solution(&other);

    // Assert
    assert_eq!(without, Vec::<String>::new());
    assert_eq!(shell.descriptions(), ["UNDONE: count the shelves"]);
}

/// Covers TASKLIST-010: a document that is open and belongs to no solution has its tasks listed while it is open.
#[test]
fn open_when_a_file_outside_the_solution_is_opened_should_list_its_tasks_while_it_is_open() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let loose = files.write("Shop/Apart/Loose.cs", "// HACK: nobody holds this file\n");

    // Act
    shell.open(&loose);
    let while_open = shell.descriptions();
    shell.close(&loose);

    // Assert
    let place = while_open.iter().position(|description| description == "HACK: nobody holds this file");
    assert_eq!(place, Some(6), "without a project it comes after the six tasks of the projects, and its path before that of the sample");
    assert_eq!(while_open.len(), SHOP_TASKS.len() + 1);
    assert_eq!(shell.descriptions(), SHOP_TASKS, "once it is closed its tasks are gone");
}

/// Covers TASKLIST-014: at most 100,000 tasks are kept, the first ones in the order of the list, and the state says that some are left out.
#[test]
fn show_when_there_are_more_tasks_than_the_list_keeps_should_keep_the_first_and_say_so() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Depot/A.cs", "// TODO a\n".repeat(60_000));
    files.write("Shop/Depot/B.cs", "// HACK b\n".repeat(60_000));
    files.add_project("Depot", &["Shop/Depot/A.cs", "Shop/Depot/B.cs"]);

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    assert_eq!((shell.entries_field("entryCount"), shell.entries_field("isCutOff")), (json!(100_000), json!(true)));
    let last = shell.entries_part(99_999, 5);
    let kept: Vec<(String, String)> =
        last.get("entries").and_then(Value::as_array).into_iter().flatten().map(|task| (text_in(task, "description"), text_in(task, "line"))).collect();
    assert_eq!(kept, [("HACK b".to_owned(), "40000".to_owned())], "the first hundred thousand in the order of the list");
}
