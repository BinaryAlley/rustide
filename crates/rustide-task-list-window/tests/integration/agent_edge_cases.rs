//! Integration tests for cases at the edges of what automation gives, as the spec settles them: paths that lead through links, a selection of tasks that
//! are not given, and a document without a solution (TASKLIST-060, TASKLIST-064, TASKLIST-065).

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    harbor::{COPY, GIVEN_TASKS, NEXT, PREVIOUS, copied_descriptions, drawn_rows, harbor, run_as_agent, states_with_the_mark},
    task_list_shell::{SELECT, TaskListShell, click, row_selector, text_in},
};

/// Covers TASKLIST-060 and TASKLIST-064: a file is open to agents only when the name of its path and the place that its links lead to both allow it, so
/// a file that is named outside the solution's folder is left out though a link leads into the folder. The path of a task is the one that the solution
/// names, not where a link leads. A file of a kind that takes no part is not counted as left out.
#[test]
fn entries_state_when_the_paths_of_files_lead_through_links_should_go_by_the_name_and_by_where_it_leads() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Harbor.Boats/Ferry.cs", "// TODO: paint the ferry\n");
    files.write("Shop/Real/Linked.cs", "// TODO: stay on the pier\n");
    files.write("Shop/Inner/Inner.cs", "// TODO: zebra behind the door\n");
    files.write("Outside/Notes.txt", "// TODO: zebra note\n");
    files.link_folder("Shop/Harbor.Boats/Link", "Shop/Real");
    files.link_folder("Outside/Door", "Shop/Inner");
    files.add_project("Harbor.Boats", &["Shop/Harbor.Boats/Ferry.cs", "Shop/Harbor.Boats/Link/Linked.cs", "Outside/Door/Inner.cs", "Outside/Notes.txt"]);
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    let entries = shell.state("task-list.entries");

    // Assert
    let given = entries.get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    let places: Vec<(String, String)> = given.iter().map(|entry| (text_in(entry, "description"), text_in(entry, "file"))).collect();
    let named = |relative: &str| files.path(relative).display().to_string();
    let expected = [
        ("TODO: paint the ferry".to_owned(), named("Shop/Harbor.Boats/Ferry.cs")),
        ("TODO: stay on the pier".to_owned(), named("Shop/Harbor.Boats/Link/Linked.cs")),
    ];
    assert_eq!(places, expected, "the tasks of the files whose names and links stay in the solution's folder, under the paths that the solution names");
    assert_eq!(entries.get("filesLeftOut"), Some(&json!(1)), "the file behind the door outside is left out, and the text file takes no part");
    assert_eq!(drawn_rows(&mut window), 3, "a person's window shows the task behind the door as well");
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new());
}

/// Covers TASKLIST-065: for an agent the tasks that are not given are not there, selected or not. After a person selected one alone, a range of an
/// agent holds the named task alone, Next Task begins at the first task given, and Previous Task at the last one.
#[test]
fn select_entry_when_the_task_selected_last_is_not_given_should_act_for_an_agent_as_with_nothing_selected() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let crane = shell.id_of("TODO: test the crane");
    let (first, last) = (GIVEN_TASKS.first().copied().unwrap_or_default(), GIVEN_TASKS.last().copied().unwrap_or_default());

    // Act
    click(&mut window, row_selector(5));
    let ranging = run_as_agent(&shell, SELECT, &[("entry", &crane), ("selection", "range")]);
    shell.run(COPY, &[]);
    let after_the_range = copied_descriptions(&shell);
    click(&mut window, row_selector(5));
    let forwards = (run_as_agent(&shell, NEXT, &[]), shell.selected());
    click(&mut window, row_selector(5));
    let backwards = (run_as_agent(&shell, PREVIOUS, &[]), shell.selected());

    // Assert
    assert_eq!(ranging, CommandOutcome::Completed);
    assert_eq!(after_the_range, ["TODO: test the crane"], "the range holds the named task alone, and the person's task is unselected with it");
    assert_eq!(forwards, (CommandOutcome::Completed, vec![first.to_owned()]), "Next Task begins at the first task given");
    assert_eq!(backwards, (CommandOutcome::Completed, vec![last.to_owned()]), "Previous Task begins at the last task given");
}

/// Covers TASKLIST-064 and the edge case of no open solution: automation gives no task of a document that stays open, so the state of the window has
/// the text of a list without tasks in place of rows, while the window shows the tasks of the document.
#[test]
fn window_state_when_no_solution_is_open_and_a_document_has_tasks_should_give_the_text_of_a_list_without_tasks() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.open(&files.path("Shop/Harbor.Boats/Tug.cs"));

    // Act
    shell.close_solution();

    // Assert
    assert_eq!((shell.row_texts(), shell.descriptions()), (Vec::new(), Vec::new()), "automation gives no row and no task");
    assert_eq!(shell.window_state("message"), json!("No task comments."));
    assert_eq!(drawn_rows(&mut window), 1, "the window shows the task of the open document");
}
