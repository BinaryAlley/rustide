//! Integration tests for what automation gives of the Task List: only the tasks of files that are open to agents, while a person's window shows every task
//! (TASKLIST-060, TASKLIST-062, TASKLIST-064, and of TASKLIST-067 the path that leads through a link to somewhere else).

use rustide_commands::CommandOutcome;
use rustide_user_interface::StatePart;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    harbor::{
        CLOSED_FILES, EVERY_TASK, GIVEN_TASKS, MARK, NEXT, NO_TASK_SHOWN, NO_TEXT, OPEN_FILES, copied, drawn_rows, every_state, harbor, is_open_to_agents,
        run_as_agent, seen_by_a_person, states_with_the_mark,
    },
    task_list_shell::{ENTRIES_STATE, SHOW, TaskListShell, WINDOW_STATE, text_in},
};

/// Returns what the two states of the Task List say, as one text.
fn states_of_the_list(shell: &TaskListShell) -> String {
    every_state(shell).into_iter().filter(|(id, _)| [ENTRIES_STATE, WINDOW_STATE].contains(id)).map(|(_, state)| state.to_string()).collect()
}

/// Covers TASKLIST-060 and TASKLIST-064: the state of the tasks lists the tasks of the files that are open to agents, in the order of the list, and every
/// number counts these alone. The files that are not open to agents are counted, without their names.
#[test]
fn entries_when_some_files_are_not_open_to_agents_should_list_and_count_only_the_tasks_of_the_others() {
    // Arrange
    let files = harbor();

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    let usable = |names: &[&str]| names.iter().map(|name| is_open_to_agents(&shell, &files.path(name))).collect::<Vec<bool>>();
    assert_eq!((usable(&OPEN_FILES), usable(&CLOSED_FILES)), (vec![true; 4], vec![false; 3]), "what an agent without folders of its own may use");
    assert_eq!(shell.descriptions(), GIVEN_TASKS);
    let state = shell.entries_part(0, StatePart::MAXIMUM_COUNT);
    let field = |name: &str| state.get(name).cloned().unwrap_or_default();
    assert_eq!((field("entryCount"), field("firstEntry"), field("isCutOff")), (json!(5), json!(0), json!(false)));
    assert_eq!((field("filesLeftOut"), field("unreadFiles")), (json!(3), json!(0)), "three files are left out, and none of the others is unread");
    assert_eq!((field("hasBegun"), field("isLooking")), (json!(true), json!(false)));
    let said = states_of_the_list(&shell);
    let named: Vec<&str> = [MARK, "Winch.cs", "Safe.cs", "Hook.cs", "Harbor.Locks"].into_iter().filter(|word| said.contains(word)).collect();
    assert_eq!(named, Vec::<&str>::new(), "the files that are left out are counted without their names: {said}");
}

/// Covers TASKLIST-060 and TASKLIST-064: the positions of the long state count the tasks that are given, so no part of it reaches another task.
#[test]
fn entries_when_a_part_is_asked_for_at_every_position_should_hold_only_tasks_that_are_given() {
    // Arrange
    let files = harbor();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    for start in 0..12 {
        // Act
        let part = shell.entries_part(start, StatePart::MAXIMUM_COUNT);

        // Assert
        let said: Vec<String> = part.get("entries").and_then(Value::as_array).into_iter().flatten().map(|task| text_in(task, "description")).collect();
        assert_eq!(said, GIVEN_TASKS.get(start..).unwrap_or_default(), "from the position {start} on");
        assert_eq!(part.get("entryCount"), Some(&json!(5)), "from the position {start} on");
    }
}

/// Covers TASKLIST-062 and TASKLIST-064: the rows of the window's state are those of the tasks that are given, whoever looks at the window, while the window
/// itself draws a row for every task and a person's Copy writes them all.
#[test]
fn window_when_a_person_looks_at_every_task_should_give_automation_only_the_rows_of_the_tasks_given() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    assert_eq!(shell.row_texts(), GIVEN_TASKS);
    assert_eq!(drawn_rows(&mut window), EVERY_TASK.len(), "a person's window shows every task");
    assert_eq!(seen_by_a_person(&shell, &mut window), EVERY_TASK, "and a person's Copy writes every task");
    assert_eq!((shell.row_texts(), shell.selected()), (GIVEN_TASKS.map(str::to_owned).to_vec(), GIVEN_TASKS.map(str::to_owned).to_vec()));
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new(), "no state shows what the person has selected");
}

/// Covers TASKLIST-064: whoever asks for the list first, automation gives the same. An agent that asks first gets the tasks of the files open to agents, with
/// the number of the files left out, and when a person looks afterwards the window shows every task and automation still gives what it gave.
#[test]
fn show_when_an_agent_asks_before_any_person_should_give_what_automation_gives_once_a_person_looks() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let given = |asked: &TaskListShell| (asked.descriptions(), asked.row_texts(), asked.entries_field("filesLeftOut"), asked.entries_field("unreadFiles"));

    // Act
    let outcome = run_as_agent(&shell, SHOW, &[]);
    let to_the_agent_alone = (given(&shell), shell.entries_field("hasBegun"), shell.entries_field("isLooking"));
    let mut window = shell.open_window();
    let with_a_person = given(&shell);
    let shown_again = (run_as_agent(&shell, SHOW, &[]), given(&shell));

    // Assert
    let expected = (GIVEN_TASKS.map(str::to_owned).to_vec(), GIVEN_TASKS.map(str::to_owned).to_vec(), json!(3), json!(0));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(to_the_agent_alone, (expected.clone(), json!(true), json!(false)));
    assert_eq!(with_a_person, expected);
    assert_eq!(drawn_rows(&mut window), EVERY_TASK.len(), "the files that are not open to agents are read for the person");
    assert_eq!(shown_again, (CommandOutcome::Completed, expected), "an agent that makes the window show gains nothing by it");
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new());
}

/// Covers TASKLIST-064: whatever a person does with the list short of opening a file, no state that automation reads holds a word of a task that is not
/// given, and the states of the Task List name neither its file nor its project.
#[test]
fn states_when_a_person_sorts_groups_searches_and_selects_should_hold_no_word_of_a_task_that_is_not_given() {
    /// What the person does, one command after the other. The search finds a task that is not given, by a word that is not the mark.
    const STEPS: [(&str, &[(&str, &str)]); 13] = [
        ("task-list.toggle-column", &[("column", "path")]),
        ("task-list.toggle-column", &[("column", "column")]),
        ("task-list.sort", &[("column", "description"), ("direction", "down")]),
        ("task-list.sort", &[("column", "path"), ("direction", "up")]),
        ("task-list.group-by", &[("column", "priority")]),
        ("task-list.group-by", &[("column", "project")]),
        ("task-list.group-by", &[("column", "path")]),
        ("task-list.group-by", &[("column", "file")]),
        ("task-list.group-by", &[("column", "file")]),
        ("task-list.search", &[("text", "winch")]),
        ("task-list.set-scope", &[("scope", "open-documents")]),
        ("task-list.clear-all-filters", &[]),
        ("view.task-list", &[]),
    ];
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let mut copied_by_the_person = String::new();

    for (id, pairs) in STEPS {
        // Act
        let outcome = shell.run(id, pairs);
        seen_by_a_person(&shell, &mut window);
        copied_by_the_person.push_str(&copied(&shell));

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{id} {pairs:?}");
        assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new(), "after {id} {pairs:?}");
        let said = states_of_the_list(&shell);
        let named: Vec<&str> = ["Winch.cs", "Safe.cs", "Hook.cs", "Vault", "Harbor.Locks"].into_iter().filter(|word| said.contains(word)).collect();
        assert_eq!(named, Vec::<&str>::new(), "after {id} {pairs:?}: {said}");
    }
    assert!(EVERY_TASK.iter().all(|task| copied_by_the_person.contains(task)), "the person has seen every task: {copied_by_the_person}");
}

/// Covers TASKLIST-062 and TASKLIST-064: the row of a group counts the tasks that are given, and a group without such a task is not given, while the window
/// draws every group with every task.
#[test]
fn group_by_when_groups_hold_tasks_that_are_not_given_should_count_and_give_only_what_is_given() {
    /// The column of the groups, the numbers of tasks in the groups that are given, smallest first, and the number of rows that a person sees: every group
    /// and every task.
    const CASES: [(&str, &[u64], usize); 4] = [("priority", &[5], 11), ("project", &[1, 1, 3], 13), ("path", &[1, 1, 3], 15), ("file", &[1, 1, 1, 2], 16)];
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();

    for (column, expected_counts, expected_drawn) in CASES {
        // Act
        let outcome = run_as_agent(&shell, "task-list.group-by", &[("column", column)]);

        // Assert
        let rows = shell.rows();
        let groups: Vec<&Value> = rows.iter().filter(|row| text_in(row, "kind") == "group").collect();
        let mut counts: Vec<u64> = groups.iter().filter_map(|group| text_in(group, "count").parse().ok()).collect();
        counts.sort_unstable();
        assert_eq!(outcome, CommandOutcome::Completed, "{column}");
        assert_eq!(counts, expected_counts, "{column}: {rows:?}");
        assert_eq!(rows.len(), groups.len() + GIVEN_TASKS.len(), "{column}: every task that is given has its row, and no other: {rows:?}");
        for group in &groups {
            let (name, text) = (text_in(group, "group"), text_in(group, "text"));
            assert!(text.ends_with(&format!("({})", text_in(group, "count"))), "{column}: the row says the number that the state gives: {group}");
            let closed: Vec<&str> = ["Outside", ".git", "Harbor.Locks", "High"].into_iter().filter(|word| name.contains(word) || text.contains(word)).collect();
            assert_eq!(closed, Vec::<&str>::new(), "{column}: a group without a task that is given is not given: {group}");
        }
        assert_eq!(drawn_rows(&mut window), expected_drawn, "{column}: a person sees every group and every task");
        // The groups of the next column stand alone again.
        run_as_agent(&shell, "task-list.group-by", &[("column", column)]);
    }
}

/// Covers TASKLIST-064 with TASKLIST-005: the text of an empty list goes by what is given. When every task is in a file that is not open to agents,
/// automation says what the list says without any task, while a person sees the task.
#[test]
fn message_when_every_task_is_in_a_file_that_is_not_open_to_agents_should_say_that_there_are_no_task_comments() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Harbor.Boats/Ferry.cs", "class Ferry { }\n");
    files.write("Outside/Winch.cs", "// TODO: grease the zebra winch\n");
    files.add_project("Harbor.Boats", &["Shop/Harbor.Boats/Ferry.cs", "Outside/Winch.cs"]);
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    assert_eq!((shell.row_texts(), shell.window_state("message")), (Vec::new(), json!("No task comments.")));
    assert_eq!((shell.entries_field("entryCount"), shell.entries_field("filesLeftOut")), (json!(0), json!(1)));
    assert_eq!(drawn_rows(&mut window), 1, "a person sees the task");
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new());
}

/// Covers TASKLIST-064 with TASKLIST-005 and TASKLIST-036: when a search leaves only tasks that are not given, automation says that no task matches the
/// filters, as for a text that nothing has, while a person sees what was found.
#[test]
fn message_when_a_search_finds_only_tasks_that_are_not_given_should_say_that_no_task_matches() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    let outcome = run_as_agent(&shell, "task-list.search", &[("text", "winch")]);
    let found = (shell.row_texts(), shell.window_state("message"), shell.status(), drawn_rows(&mut window));
    run_as_agent(&shell, "task-list.search", &[("text", "nothing has this text")]);
    let not_found = (shell.row_texts(), shell.window_state("message"), shell.status(), drawn_rows(&mut window));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((&found.0, &found.1, found.3), (&Vec::new(), &json!("No task matches the filters."), 1), "one row for the person, none for automation");
    assert_eq!((&not_found.0, &not_found.1, not_found.3), (&found.0, &found.1, 0));
    assert_eq!(found.2, not_found.2, "the status text is the same whether a task that is not given matches or none does");
    assert_eq!(shell.descriptions(), GIVEN_TASKS, "the state of the tasks keeps listing every task that is given (TASKLIST-039)");
}

/// Covers TASKLIST-064 with TASKLIST-014, "every number goes by what is given": tasks of a file that is not open to agents take no place among the tasks
/// that the list keeps, so `entryCount` and `isCutOff` say nothing about them.
#[test]
fn entries_when_a_file_closed_to_agents_holds_more_tasks_than_fit_beside_the_others_should_keep_and_count_what_is_given() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Outside/Ledger.cs", "// TODO zebra\n".repeat(60_000));
    files.write("Shop/Harbor.Boats/Ferry.cs", "// HACK ferry\n".repeat(60_000));
    files.add_project("Harbor.Boats", &["Outside/Ledger.cs", "Shop/Harbor.Boats/Ferry.cs"]);

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    assert_eq!((shell.entries_field("entryCount"), shell.entries_field("isCutOff")), (json!(60_000), json!(false)));
    let last = shell.entries_part(59_999, 5);
    let kept: Vec<(String, String)> =
        last.get("entries").and_then(Value::as_array).into_iter().flatten().map(|task| (text_in(task, "description"), text_in(task, "line"))).collect();
    assert_eq!(kept, [("HACK ferry".to_owned(), "60000".to_owned())], "every task that is given is kept");
    assert_eq!(shell.entries_field("filesLeftOut"), json!(1));
}

/// Covers TASKLIST-064, "every number goes by what is given": `unreadFiles` counts the files open to agents that could not be read, and not a file that is
/// not open to them, whether it is no text or missing.
#[test]
fn entries_when_files_closed_to_agents_cannot_be_read_should_count_only_the_unread_files_that_are_open_to_them() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Harbor.Boats/Ferry.cs", "// TODO: paint the ferry\n");
    files.write("Shop/Harbor.Boats/Tug.cs", NO_TEXT);
    files.write("Outside/Winch.cs", NO_TEXT);
    files.add_project("Harbor.Boats", &["Shop/Harbor.Boats/Ferry.cs", "Shop/Harbor.Boats/Tug.cs", "Outside/Winch.cs", "Outside/Missing.cs"]);

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    assert_eq!(shell.descriptions(), ["TODO: paint the ferry"]);
    assert_eq!((shell.entries_field("unreadFiles"), shell.entries_field("filesLeftOut")), (json!(1), json!(2)), "unread: the tug; left out: the other two");
    assert_eq!(shell.entries_field("isLooking"), json!(false));
}

/// Covers TASKLIST-064, "a file that is open as a document is checked like any other": a document from the solution's folder has its tasks given, one
/// from outside has not, also not what is typed into it, and the window shows both.
#[test]
fn open_when_a_person_opens_documents_should_give_the_tasks_of_those_in_the_solutions_folder_only() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let inside = files.write("Shop/Apart/Buoy.cs", "// TODO: anchor the buoy\n");
    let outside = files.write("Outside/Loose.cs", "// HACK: the zebra rope is loose\n");

    // Act
    shell.open(&inside);
    shell.open(&outside);
    shell.edit(&outside, (0, 0), "// TODO: zebra typed just now\n");
    shell.settle();
    let while_open = (shell.descriptions(), shell.entries_field("filesLeftOut"), drawn_rows(&mut window), states_of_the_list(&shell).contains(MARK));
    shell.run("task-list.set-scope", &[("scope", "current-document")]);
    let of_the_document = (shell.row_texts(), shell.window_state("message"), drawn_rows(&mut window));
    shell.run("task-list.clear-all-filters", &[]);
    shell.close(&outside);

    // Assert
    let expected = [
        "TODO: paint the ferry",
        "HACK: the horn is stuck",
        "UNDONE: fuel the tug",
        "TODO: test the crane",
        "TODO: anchor the buoy",
        "TODO: read the tide table",
    ];
    assert_eq!(while_open, (expected.map(str::to_owned).to_vec(), json!(4), EVERY_TASK.len() + 3, false), "the person sees the three new tasks as well");
    assert_eq!(of_the_document, (Vec::new(), json!("No task matches the filters."), 2), "the active document is the one from outside");
    assert_eq!((shell.descriptions(), shell.entries_field("filesLeftOut")), (expected.map(str::to_owned).to_vec(), json!(3)), "once it is closed");
}

/// Covers TASKLIST-064 and the edge case of no open solution: no file is open to agents then, so automation gives no task of the open documents, and the
/// window shows them all.
#[test]
fn entries_when_no_solution_is_open_should_give_no_task_of_the_open_documents() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::with_nothing_open().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    shell.open(&files.path("Shop/Harbor.Boats/Ferry.cs"));
    shell.settle();
    let stepped = run_as_agent(&shell, NEXT, &[]);

    // Assert
    assert_eq!((shell.descriptions(), shell.row_texts(), shell.entries_field("entryCount")), (Vec::new(), Vec::new(), json!(0)));
    assert_eq!(shell.entries_field("filesLeftOut"), json!(1), "the open document is a file of the list that is not open to agents");
    assert_eq!(drawn_rows(&mut window), 2, "the window shows the tasks of the document");
    assert_eq!((stepped, shell.status()), (CommandOutcome::Completed, NO_TASK_SHOWN.to_owned()), "for an agent no task is shown");
    assert_eq!(shell.selected(), Vec::<String>::new());
}

/// Covers TASKLIST-064 and TASKLIST-067: links are followed before the check. A file whose path leads through a link to somewhere outside the solution's
/// folder has no task given, though its path names a place inside, and one whose link stays inside has; a person sees both.
#[test]
fn entries_when_a_path_leads_through_a_link_should_go_by_the_place_that_it_leads_to() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Harbor.Boats/Ferry.cs", "// TODO: paint the ferry\n");
    files.write("Outside/Elsewhere/Far.cs", "// TODO: zebra behind the link\n");
    files.write("Shop/Real/Near.cs", "// TODO: stay on the pier\n");
    files.link_folder("Shop/Harbor.Boats/Away", "Outside/Elsewhere");
    files.link_folder("Shop/Harbor.Boats/Home", "Shop/Real");
    let held = ["Shop/Harbor.Boats/Ferry.cs", "Shop/Harbor.Boats/Away/Far.cs", "Shop/Harbor.Boats/Home/Near.cs"];
    files.add_project("Harbor.Boats", &held);
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let usable = held.map(|name| is_open_to_agents(&shell, &files.path(name)));
    assert_eq!(usable, [true, false, true], "what an agent without folders of its own may use");
    assert_eq!(shell.descriptions(), ["TODO: paint the ferry", "TODO: stay on the pier"]);
    assert_eq!(shell.row_texts(), ["TODO: paint the ferry", "TODO: stay on the pier"]);
    assert_eq!((shell.entries_field("entryCount"), shell.entries_field("filesLeftOut")), (json!(2), json!(1)));
    assert_eq!(drawn_rows(&mut window), 3, "a person sees the task behind the link as well");
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new());
    let said = states_of_the_list(&shell);
    assert!(!said.contains("Far.cs") && !said.contains("Away") && !said.contains("Elsewhere"), "the file that is left out is not named: {said}");
}
