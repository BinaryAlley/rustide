//! Hostile-input tests for the Task List against an agent that tries to find out about the tasks that automation does not give: by what it reads, by the
//! numbers, by searching and filtering, and by ids and names that it guesses or finds elsewhere (TASKLIST-061, TASKLIST-064, TASKLIST-065).

use std::collections::BTreeSet;

use rustide_commands::CommandOutcome;
use rustide_user_interface::StatePart;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    harbor::{
        COPY, ClosedFiles, EVERY_TASK, GIVEN_TASKS, NEXT, PREVIOUS, UNKNOWN_ID, copied, drawn_rows, every_state, given_ids, harbor, harbor_with, refusal,
        run_as_agent, states_with_the_mark, without_ids,
    },
    task_list_shell::{OPEN, SELECT, SHOW, TaskListShell, WINDOW_STATE, click, row_selector},
};

/// What an agent tries that needs no id: every way of narrowing, ordering and grouping the list, with texts and names that only tasks have which
/// automation does not give when the files that are not open to agents hold tasks.
const PROBES: [(&str, &[(&str, &str)]); 52] = [
    ("task-list.search", &[("text", "")]),
    (SHOW, &[]),
    ("task-list.search", &[("text", "zebra")]),
    ("task-list.search", &[("text", "winch")]),
    ("task-list.search", &[("text", "Safe.cs")]),
    ("task-list.search", &[("text", "Harbor.Locks")]),
    ("task-list.search", &[("text", "UnresolvedMergeConflict")]),
    ("task-list.search", &[("text", "")]),
    ("task-list.set-scope", &[("scope", "current-project")]),
    ("task-list.set-scope", &[("scope", "current-document")]),
    ("task-list.set-scope", &[("scope", "changed-documents")]),
    ("task-list.set-scope", &[("scope", "open-documents")]),
    ("task-list.set-scope", &[("scope", "entire-solution")]),
    ("task-list.toggle-column", &[("column", "path")]),
    ("task-list.toggle-column", &[("column", "column")]),
    ("task-list.search", &[("text", "Outside")]),
    ("task-list.search", &[("text", "Vault")]),
    ("task-list.search", &[("text", ".git")]),
    ("task-list.search", &[("text", "")]),
    ("task-list.sort", &[("column", "description"), ("direction", "up")]),
    ("task-list.sort", &[("column", "file"), ("direction", "down")]),
    ("task-list.sort", &[("column", "line"), ("direction", "up")]),
    ("task-list.sort", &[("column", "priority"), ("direction", "up")]),
    ("task-list.sort", &[("column", "path"), ("direction", "down")]),
    ("task-list.sort", &[("column", "project"), ("direction", "none")]),
    ("task-list.group-by", &[("column", "priority")]),
    ("task-list.toggle-group", &[("group", "High")]),
    ("task-list.select-entry", &[("group", "High")]),
    ("task-list.group-by", &[("column", "project")]),
    ("task-list.toggle-group", &[("group", "Harbor.Locks")]),
    ("task-list.select-entry", &[("group", "Harbor.Locks")]),
    ("task-list.toggle-group", &[("group", "Harbor.Cranes")]),
    ("task-list.toggle-group", &[("group", "Harbor.Cranes")]),
    ("task-list.group-by", &[("column", "path")]),
    ("task-list.group-by", &[("column", "file")]),
    ("task-list.group-by", &[("column", "file")]),
    ("task-list.toggle-column", &[("column", "path")]),
    ("task-list.toggle-column", &[("column", "column")]),
    (NEXT, &[]),
    (NEXT, &[]),
    (NEXT, &[]),
    (NEXT, &[]),
    (NEXT, &[]),
    (NEXT, &[]),
    (NEXT, &[]),
    (PREVIOUS, &[]),
    (PREVIOUS, &[]),
    (COPY, &[]),
    ("task-list.lock-column-widths", &[]),
    ("task-list.show-project-rank", &[]),
    ("task-list.lock-column-widths", &[]),
    ("task-list.clear-all-filters", &[]),
];

/// How many numbers, from 0 on, an agent tries as ids in every solution that is compared, beside those that it was given.
const TRIED_IDS: u32 = 60;

/// How many numbers, from 0 on, an agent tries as ids beside those that it finds in the states.
const TRIED_NUMBERS: u32 = 300;

/// Returns what an agent learns after a step: the outcome of its command, the status text, both states of the list without the ids, the clipboard and the
/// active document, as one text in which the folder of `files` has no name.
fn learned(shell: &TaskListShell, files: &SolutionOnDisk, outcome: &CommandOutcome) -> String {
    let seen = json!({
        // The form for debugging leaves out why a command failed.
        "outcome": format!("{outcome:?}"),
        "refusal": refusal(outcome),
        "status": shell.status(),
        "entries": without_ids(shell.entries_part(0, StatePart::MAXIMUM_COUNT)),
        "window": without_ids(shell.state(WINDOW_STATE)),
        "clipboard": copied(shell),
        "active": shell.caret().map(|(path, _)| path.display().to_string()),
    });
    let folder = files.solution_folder();
    let root = folder.parent().and_then(|parent| parent.file_name()).map_or_default(|name| name.to_string_lossy().into_owned());
    seen.to_string().replace(&root, "<root>")
}

/// Returns everything that an agent learns which does all it can in `shell` to find out about the tasks of `files` that it is not given, step by step,
/// and the ids that it was given.
fn probing(shell: &TaskListShell, files: &SolutionOnDisk) -> (Vec<(String, String)>, BTreeSet<String>) {
    let mut steps = Vec::new();
    for (id, pairs) in PROBES {
        let outcome = run_as_agent(shell, id, pairs);
        steps.push((format!("{id} {pairs:?}"), learned(shell, files, &outcome)));
    }
    let ids = given_ids(shell);
    let with_ids = |command: &'static str, selection: &'static str, tried: &[String], said: &mut Vec<(String, String)>| {
        for (place, id) in tried.iter().enumerate() {
            let outcome = run_as_agent(shell, command, &[("entry", id.as_str()), ("selection", selection)]);
            said.push((format!("{command} {selection} with the id at {place}"), learned(shell, files, &outcome)));
        }
    };
    with_ids(SELECT, "only", &ids, &mut steps);
    with_ids(SELECT, "toggle", &ids, &mut steps);
    let ends: Vec<String> = ids.first().into_iter().chain(ids.last()).cloned().collect();
    with_ids(SELECT, "range", &ends, &mut steps);
    let copying = run_as_agent(shell, COPY, &[]);
    steps.push((COPY.to_owned(), learned(shell, files, &copying)));
    let others: Vec<String> = (0..TRIED_IDS).map(|number| number.to_string()).filter(|number| !ids.contains(number)).collect();
    for command in [SELECT, OPEN] {
        for id in &others {
            let outcome = run_as_agent(shell, command, &[("entry", id.as_str())]);
            steps.push((format!("{command} with the number {id}"), learned(shell, files, &outcome)));
        }
    }
    for (place, id) in ids.iter().enumerate() {
        let outcome = run_as_agent(shell, OPEN, &[("entry", id.as_str())]);
        steps.push((format!("{OPEN} with the id at {place}"), learned(shell, files, &outcome)));
    }
    (steps, ids.into_iter().collect())
}

/// Returns the first step at which the agent learned something else in `one` than in `other`, with both, or `None` when it learned the same throughout.
fn first_difference(one: &[(String, String)], other: &[(String, String)]) -> Option<(String, String, String)> {
    if one.len() != other.len() {
        return Some(("the number of steps".to_owned(), one.len().to_string(), other.len().to_string()));
    }
    one.iter().zip(other).find(|(left, right)| left != right).map(|(left, right)| (left.0.clone(), left.1.clone(), right.1.clone()))
}

/// Adds to `found` the whole numbers that `value` holds anywhere, as numbers or as texts that are numbers, as far as an id can be that large: what an agent
/// could try as the id of a task.
fn numbers_in(value: &Value, found: &mut BTreeSet<String>) {
    let whole = match value {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.parse::<u64>().ok(),
        Value::Array(items) => {
            for item in items {
                numbers_in(item, found);
            }
            None
        }
        Value::Object(fields) => {
            for field in fields.values() {
                numbers_in(field, found);
            }
            None
        }
        Value::Null | Value::Bool(_) => None,
    };
    if let Some(number) = whole.filter(|number| u32::try_from(*number).is_ok()) {
        found.insert(number.to_string());
    }
}

/// Covers TASKLIST-061, TASKLIST-064 and TASKLIST-065: an agent cannot tell what the files hold that are not open to agents. Whether they hold tasks,
/// code without a comment, no text or are missing, every command result, status text, state, number and clipboard text is the same, step for step, whether
/// only agents have asked for the list or a person has shown it before; and the ids that it is given are the same ones, so they count no other task.
#[test]
fn run_when_only_the_files_that_are_not_open_to_agents_differ_should_tell_an_agent_the_same_step_for_step() {
    for is_person_first in [false, true] {
        // Arrange
        let probed = |closed: ClosedFiles| {
            let files = harbor_with(closed);
            let shell = if is_person_first { TaskListShell::shown(&files) } else { TaskListShell::new(&files) }.expect("the shell can be set up");
            probing(&shell, &files)
        };
        let (without_tasks, ids_without_tasks) = probed(ClosedFiles::NoTasks);

        for closed in [ClosedFiles::Tasks, ClosedFiles::NoText, ClosedFiles::Missing] {
            // Act
            let (learned_here, ids_here) = probed(closed);

            // Assert
            assert_eq!(ids_here, ids_without_tasks, "{closed:?}, a person first: {is_person_first}: the ids tell nothing about the other tasks");
            assert_eq!(first_difference(&learned_here, &without_tasks), None, "{closed:?}, a person first: {is_person_first}");
        }
        assert_eq!(ids_without_tasks.len(), GIVEN_TASKS.len(), "each task that is given has an id of its own");
        assert!(without_tasks.iter().any(|(_, seen)| seen.contains("TODO: paint the ferry")), "the agent is given tasks: {without_tasks:?}");
        assert!(without_tasks.len() > 150, "{} steps", without_tasks.len());
    }
}

/// Covers TASKLIST-061, "the ids which automation gives tell nothing about the other tasks": the tasks that are given have the same ids whether the
/// solution holds files that are not open to agents or not, also when a person has looked at them all.
#[test]
fn entries_when_the_solution_holds_files_that_are_not_open_to_agents_should_number_the_tasks_given_as_without_them() {
    // Arrange
    let ids_in = |closed: ClosedFiles| {
        let files = harbor_with(closed);
        let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
        let mut window = shell.open_window();
        (given_ids(&shell).into_iter().collect::<BTreeSet<String>>(), shell.descriptions(), drawn_rows(&mut window))
    };

    // Act
    let (with_them, without_them) = (ids_in(ClosedFiles::Tasks), ids_in(ClosedFiles::NotHeld));

    // Assert
    assert_eq!((with_them.2, without_them.2), (EVERY_TASK.len(), GIVEN_TASKS.len()), "a person sees four tasks more with them");
    assert_eq!(with_them.1, without_them.1);
    assert_eq!(with_them.0, without_them.0, "no gap in the ids counts the tasks that are not given");
    assert_eq!(with_them.0.len(), GIVEN_TASKS.len());
}

/// Covers TASKLIST-061 and TASKLIST-065: for an agent a task that is not given is not there. Whatever number it tries, also every number that any state
/// holds after a person has selected such tasks in the window, either is the id of a task that is given or is refused in the words for an id that is not
/// known, selects nothing, and opens no file that is not open to agents.
#[test]
fn open_entry_when_an_agent_tries_every_number_it_can_find_should_reach_no_task_that_is_not_given() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    for place in [0, 4, 6, 7] {
        click(&mut window, row_selector(place));
        shell.open(&files.path("Shop/Harbor.Boats/Tug.cs"));
        shell.run(SHOW, &[]);
    }
    click(&mut window, row_selector(7));
    let given: BTreeSet<String> = given_ids(&shell).into_iter().collect();
    let mut tried: BTreeSet<String> = (0..TRIED_NUMBERS).map(|number| number.to_string()).collect();
    for (_, state) in every_state(&shell) {
        numbers_in(&state, &mut tried);
    }
    let unknown = [SELECT, OPEN].map(|command| refusal(&run_as_agent(&shell, command, &[("entry", UNKNOWN_ID)])));
    shell.run(COPY, &[]);
    let selected_by_the_person = copied(&shell);

    for id in tried.difference(&given) {
        // Act
        let said = [SELECT, OPEN].map(|command| refusal(&run_as_agent(&shell, command, &[("entry", id.as_str())])));

        // Assert
        assert_eq!(said, unknown.clone().map(|message| message.replace(UNKNOWN_ID, id)), "the number {id}");
    }
    shell.run(COPY, &[]);
    assert_eq!(given.len(), GIVEN_TASKS.len(), "only the ids of the tasks that are given were left out of the numbers tried");
    assert!(unknown.iter().all(|message| !message.is_empty()), "an id that is not known is refused with a message: {unknown:?}");
    assert!(selected_by_the_person.contains("zebra hook"), "the person had selected a task that is not given: {selected_by_the_person}");
    assert_eq!(copied(&shell), selected_by_the_person, "a refused command selects nothing");
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new(), "no state holds a word of a file that is not open to agents");
}
