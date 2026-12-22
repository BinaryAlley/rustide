//! Integration tests for files that change sides while the Task List is there: a file that was open to agents is so no more, or the other way round, because
//! the solution was closed or replaced, a folder was closed to agents or a link was changed (TASKLIST-061, TASKLIST-064, with TASKLIST-067).

use std::{collections::BTreeSet, path::Path, time::Duration};

use rustide_commands::CommandOutcome;
use rustide_user_interface::{ClosedFolder, ClosedFolders};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::json;

use crate::{
    harbor::{
        EVERY_TASK, GIVEN_TASKS, NEXT, NO_TASK_SHOWN, UNKNOWN_ID, drawn_rows, given_ids, harbor, is_open_to_agents, refusal, remove_link, run_as_agent,
        states_with_the_mark,
    },
    task_list_shell::{OPEN, SHOW, TaskListShell, text_in},
};

/// What an agent is told about a file in the folder that a test closes.
const CLOSED_BY_THE_TEST: &str = "This did not run. The test has closed this folder to AI agents.";

/// How often the tests let a tenth of a second pass while they watch what automation gives: longer than the list waits before it looks again.
const WATCHED_PAUSES: usize = 40;

/// Returns what automation gives at this moment though it must not: the tasks of files that an agent without folders of its own may not use now, and the
/// rows of the window that are of no task that the state of the tasks lists.
fn given_wrongly(shell: &TaskListShell) -> Vec<String> {
    let tasks = shell.tasks();
    let ids: BTreeSet<String> = tasks.iter().map(|task| text_in(task, "id")).collect();
    let of_closed_files = tasks.iter().filter(|task| !is_open_to_agents(shell, Path::new(&text_in(task, "file")))).map(|task| format!("the task {task}"));
    let rows = shell.rows();
    let of_no_task = rows.iter().filter(|row| text_in(row, "kind") == "task" && !ids.contains(&text_in(row, "id"))).map(|row| format!("the row {row}"));
    of_closed_files.chain(of_no_task).collect()
}

/// Lets everything that waits happen one step at a time, also what waits for a moment, and returns what automation gave on the way though it must not.
fn given_wrongly_while_settling(shell: &TaskListShell) -> Vec<String> {
    let mut wrongly = given_wrongly(shell);
    for _ in 0..WATCHED_PAUSES {
        while shell.context.executor().tick() {
            wrongly.extend(given_wrongly(shell));
        }
        shell.context.executor().advance_clock(Duration::from_millis(100));
        wrongly.extend(given_wrongly(shell));
    }
    wrongly.sort();
    wrongly.dedup();
    wrongly
}

/// Covers TASKLIST-061 and TASKLIST-064, with the edge case of no open solution: once the solution is closed no file is open to agents, so automation
/// gives no task of a document that stays open, though the window still shows it; the id that its task had is not known any more, and when the solution
/// is open again the task has a new one.
#[test]
fn close_solution_when_a_document_stays_open_should_give_none_of_its_tasks_and_number_them_anew_afterwards() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.open(&files.path("Shop/Harbor.Boats/Tug.cs"));
    let (before, ids_before) = (shell.id_of("UNDONE: fuel the tug"), given_ids(&shell));
    let unknown = refusal(&run_as_agent(&shell, OPEN, &[("entry", UNKNOWN_ID)]));

    // Act
    shell.close_solution();
    let without = (shell.descriptions(), shell.row_texts(), shell.entries_field("entryCount"), drawn_rows(&mut window));
    let refused = refusal(&run_as_agent(&shell, OPEN, &[("entry", &before)]));
    let stepped = (run_as_agent(&shell, NEXT, &[]), shell.status());
    shell.open_solution(&files);
    let after = shell.id_of("UNDONE: fuel the tug");

    // Assert
    assert_eq!(without, (Vec::new(), Vec::new(), json!(0), 1), "automation gives no task, and the window shows the one of the open document");
    assert!(!before.is_empty() && unknown.contains(UNKNOWN_ID), "the task was given before, and an id that is not known is refused: {before}, {unknown}");
    assert_eq!(refused, unknown.replace(UNKNOWN_ID, &before), "the id of before is refused in the words for an id that is not known");
    assert_eq!(stepped, (CommandOutcome::Completed, NO_TASK_SHOWN.to_owned()), "for an agent no task is shown");
    assert_eq!(shell.descriptions(), GIVEN_TASKS, "with the solution open again");
    assert!(!after.is_empty() && !ids_before.contains(&after), "the task has a new id, which no task had: {after} among {ids_before:?}");
}

/// Covers TASKLIST-064, "when the folders change": while another solution is opened, automation gives at no moment a task of a file that agents may not
/// use at that moment, and none at all right after the change. A document of the first solution that stays open has no task given afterwards, because
/// it lies outside the folder of the other one, and the window shows it.
#[test]
fn open_solution_when_another_solution_is_opened_should_give_no_task_of_a_file_outside_its_folder_at_any_moment() {
    // Arrange
    let files = harbor();
    let mut other = SolutionOnDisk::new();
    other.write("Shop/Lighthouse/Lamp.cs", "// TODO: trim the lamp\n");
    other.add_project("Lighthouse", &["Shop/Lighthouse/Lamp.cs"]);
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.open(&files.path("Shop/Harbor.Boats/Tug.cs"));
    let load = other.load();

    // Act
    shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(load, context)));
    let at_once = (shell.descriptions(), shell.row_texts());
    let wrongly = given_wrongly_while_settling(&shell);
    shell.settle();

    // Assert
    assert_eq!(at_once, (Vec::new(), Vec::new()), "no task is given until every file was checked again");
    assert_eq!(wrongly, Vec::<String>::new());
    assert_eq!((shell.descriptions(), shell.row_texts()), (vec!["TODO: trim the lamp".to_owned()], vec!["TODO: trim the lamp".to_owned()]));
    assert_eq!(shell.entries_field("filesLeftOut"), json!(1), "the document that stayed open is not open to agents any more");
    assert_eq!(drawn_rows(&mut window), 2, "the window shows the task of the open document as well");
}

/// Covers TASKLIST-061 and TASKLIST-064, "when the folders change": when a folder is closed to agents, automation gives no task until every file was
/// checked again, and then those of the files that are still open to agents, with the ids they had. The tasks in the closed folder are not given any
/// more, their ids are not known, and a person's window shows them as before.
#[test]
fn close_when_a_folder_is_closed_to_agents_should_give_no_task_until_every_file_was_checked_again() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let (tug, crane) = (shell.id_of("UNDONE: fuel the tug"), shell.id_of("TODO: test the crane"));
    let unknown = refusal(&run_as_agent(&shell, OPEN, &[("entry", UNKNOWN_ID)]));
    let boats = files.path("Shop/Harbor.Boats");

    // Act
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(boats, CLOSED_BY_THE_TEST)));
    let at_once = (shell.descriptions(), shell.row_texts());
    let wrongly = given_wrongly_while_settling(&shell);
    shell.settle();
    let refused = refusal(&run_as_agent(&shell, OPEN, &[("entry", &tug)]));

    // Assert
    assert_eq!(at_once, (Vec::new(), Vec::new()), "no task is given until every file was checked again");
    assert_eq!(wrongly, Vec::<String>::new());
    assert_eq!(shell.descriptions(), ["TODO: test the crane", "TODO: read the tide table"]);
    assert_eq!(shell.row_texts(), ["TODO: test the crane", "TODO: read the tide table"]);
    let left_out = shell.entries_field("filesLeftOut").as_u64();
    assert_eq!(shell.entries_field("entryCount"), json!(2));
    assert!(left_out > Some(3), "more files are left out than the three of before: {left_out:?}");
    assert_eq!(shell.id_of("TODO: test the crane"), crane, "a task whose file stayed open to agents keeps its id");
    assert!(!tug.is_empty() && unknown.contains(UNKNOWN_ID), "the task was given before, and an id that is not known is refused: {tug}, {unknown}");
    assert_eq!(refused, unknown.replace(UNKNOWN_ID, &tug), "the id of a task in the closed folder is refused in the words for an id that is not known");
    assert_eq!(drawn_rows(&mut window), EVERY_TASK.len(), "a person's window shows every task as before");
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new());
}

/// Covers TASKLIST-061, TASKLIST-064 and TASKLIST-067: a link that led into the solution's folder leads outside by the time the files are read again.
/// Automation then gives no task of the file, neither the one it had nor one of what is behind the link now, and when the link leads back the task has
/// a new id.
#[test]
fn show_when_a_link_leads_outside_by_now_should_give_no_task_of_the_file_and_a_new_id_once_it_leads_back() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Harbor.Boats/Ferry.cs", "// TODO: paint the ferry\n");
    files.write("Shop/Real/Linked.cs", "// TODO: stay on the pier\n");
    files.write("Outside/Elsewhere/Linked.cs", "// TODO: zebra behind the link, in a longer file\n");
    files.link_folder("Shop/Harbor.Boats/Link", "Shop/Real");
    files.add_project("Harbor.Boats", &["Shop/Harbor.Boats/Ferry.cs", "Shop/Harbor.Boats/Link/Linked.cs"]);
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let (before, ids_before) = (shell.id_of("TODO: stay on the pier"), given_ids(&shell));
    let unknown = refusal(&run_as_agent(&shell, OPEN, &[("entry", UNKNOWN_ID)]));
    let link = files.path("Shop/Harbor.Boats/Link");

    // Act
    remove_link(&link);
    files.link_folder("Shop/Harbor.Boats/Link", "Outside/Elsewhere");
    shell.run(SHOW, &[]);
    let outside = (shell.descriptions(), shell.row_texts(), shell.entries_field("filesLeftOut"), drawn_rows(&mut window), states_with_the_mark(&shell));
    let refused = refusal(&run_as_agent(&shell, OPEN, &[("entry", &before)]));
    let after_going = states_with_the_mark(&shell);
    remove_link(&link);
    files.link_folder("Shop/Harbor.Boats/Link", "Shop/Real");
    shell.run(SHOW, &[]);
    let after = shell.id_of("TODO: stay on the pier");

    // Assert
    let ferry = vec!["TODO: paint the ferry".to_owned()];
    assert_eq!(outside, (ferry.clone(), ferry, json!(1), 2, Vec::new()), "the person sees the task behind the link, and automation gives none of the file");
    assert!(!before.is_empty() && unknown.contains(UNKNOWN_ID), "the task was given at first, and an id that is not known is refused: {before}, {unknown}");
    assert_eq!(refused, unknown.replace(UNKNOWN_ID, &before), "the id of before is refused in the words for an id that is not known");
    assert_eq!(after_going, Vec::<&str>::new(), "nothing of the file outside is shown");
    assert_eq!(shell.descriptions(), ["TODO: paint the ferry", "TODO: stay on the pier"], "once the link leads back");
    assert!(!after.is_empty() && !ids_before.contains(&after), "the task has a new id, which no task had: {after} among {ids_before:?}");
}
