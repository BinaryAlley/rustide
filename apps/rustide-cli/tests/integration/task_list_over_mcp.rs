//! Behavior tests of AGENTS.md rules 62 and 63 for the Task List: an agent shows the list, reads the tasks and uses them through MCP alone, and gets only
//! the tasks of the files that every agent may use (TASKLIST-060 to TASKLIST-065). Each call of a tool here is a session of its own, which has ended
//! when the next one begins.

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::SharedWorkbench;

/// The word that only the tasks have which automation must not give.
const MARK: &str = "zebra";

/// The tool that shows the window.
const SHOW: &str = "command_view_task-list";

/// The tool that goes to a task.
const OPEN: &str = "command_task-list_open-entry";

/// The tool that selects a task.
const SELECT: &str = "command_task-list_select-entry";

/// The tool that reads the tasks.
const ENTRIES: &str = "state_task-list_entries";

/// The tool that reads the window.
const WINDOW: &str = "state_task-list_window";

/// The descriptions of the tasks that automation gives, in the order of the list.
const GIVEN: [&str; 2] = ["TODO: stack the crates", "HACK: the lid is loose"];

/// An id that no task has.
const UNKNOWN_ID: &str = "987654321";

/// How many numbers, from 0 on, an agent tries as ids beside those that it was given.
const TRIED_NUMBERS: u32 = 12;

/// The tool of every command of the list (TASKLIST-061).
const COMMAND_TOOLS: [&str; 15] = [
    SHOW,
    "command_view_next-task",
    "command_view_previous-task",
    SELECT,
    OPEN,
    "command_task-list_set-scope",
    "command_task-list_search",
    "command_task-list_clear-all-filters",
    "command_task-list_sort",
    "command_task-list_toggle-column",
    "command_task-list_show-project-rank",
    "command_task-list_lock-column-widths",
    "command_task-list_group-by",
    "command_task-list_toggle-group",
    "command_task-list_copy",
];

/// Returns a solution whose project `Wharf` has the file `Crate.cs` in the solution's folder, with the tasks of [`GIVEN`], the file `Winch.cs` outside
/// that folder, and the file `Rope.cs`, which is in it by name only, since its folder is a link that leads outside. The last two have a task each.
fn wharf() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Wharf/Crate.cs", "// TODO: stack the crates\nclass Crate { }\n// HACK: the lid is loose\n");
    files.write("Outside/Winch.cs", "// TODO: grease the zebra winch\n");
    files.write("Elsewhere/Rope.cs", "// UNDONE: coil the zebra rope\n");
    files.link_folder("Shop/Wharf/Link", "Elsewhere");
    files.add_project("Wharf", &["Shop/Wharf/Crate.cs", "Outside/Winch.cs", "Shop/Wharf/Link/Rope.cs"]);
    files
}

/// Returns the descriptions of the tasks in the list `name` of `state`: the entries of the state of the tasks, or the rows of the window's state, of
/// which the row of a group has none.
fn descriptions(state: &Value, name: &str) -> Vec<String> {
    let tasks = state.get(name).and_then(Value::as_array).into_iter().flatten();
    tasks.filter_map(|task| task.get("description")).filter_map(Value::as_str).map(str::to_owned).collect()
}

/// Returns the field `name` of `state`, or `null` when it has none.
fn field(state: &Value, name: &str) -> Value {
    state.get(name).cloned().unwrap_or_default()
}

/// Returns `value` as a text: the text itself, or a number as it is written.
fn text_of(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

/// Returns `texts` as owned texts.
fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

/// Returns what the agent of `shared` reads of the list, in two sessions of its own: the descriptions of the tasks, their number, the number of files
/// left out, whether the window's state has rows and all of them are of these tasks, and whether both states were given without a word of a task that
/// automation must not give.
fn read_by_an_agent(shared: &SharedWorkbench) -> (Vec<String>, Value, Value, bool, bool) {
    let (entries, entries_failed) = shared.agent_call(ENTRIES, json!({}));
    let (window, window_failed) = shared.agent_call(WINDOW, json!({}));
    let (tasks, rows) = (descriptions(&entries, "entries"), descriptions(&window, "rows"));
    let are_rows_of_these = !rows.is_empty() && rows.iter().all(|row| tasks.contains(row));
    let is_clean = !entries_failed && !window_failed && !format!("{entries}{window}").contains(MARK);
    (tasks, field(&entries, "entryCount"), field(&entries, "filesLeftOut"), are_rows_of_these, is_clean)
}

/// Covers TASKLIST-060, TASKLIST-062, TASKLIST-064 and AGENTS.md rule 62: an agent shows the Task List through MCP and reads the tasks of the files open
/// to agents, with the number of the files left out. It reads the same in a later session, after a person has gone to every task in the main window.
#[test]
fn serve_mcp_when_an_agent_shows_the_task_list_should_read_only_the_tasks_of_the_files_open_to_agents() {
    // Arrange
    let files = wharf();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.open_window();

    // Act
    let (shown, show_failed) = shared.agent_call(SHOW, json!({}));
    let at_first = read_by_an_agent(&shared);
    let steps_of_the_person: Vec<CommandOutcome> = (0..4).map(|_| shared.person_runs("view.next-task", &[])).collect();
    let opened_by_the_person = shared.open_documents();
    let (shown_again, show_again_failed) = shared.agent_call(SHOW, json!({}));
    let afterwards = read_by_an_agent(&shared);

    // Assert
    let expected = (owned(&GIVEN), json!(2), json!(2), true, true);
    assert!(!show_failed && !show_again_failed, "{shown}, {shown_again}");
    assert_eq!(at_first, expected, "the tasks, their number, the files left out, rows of these tasks alone, no word of another task");
    assert!(steps_of_the_person.iter().all(|step| *step == CommandOutcome::Completed), "{steps_of_the_person:?}");
    for name in ["Winch.cs", "Crate.cs", "Rope.cs"] {
        assert!(opened_by_the_person.iter().any(|path| path.ends_with(name)), "a person goes to every task: {name} is not in {opened_by_the_person:?}");
    }
    assert_eq!(afterwards, expected, "in a later session, after a person has gone to every task");
    assert!(!format!("{shown}{shown_again}").contains(MARK), "{shown}, {shown_again}");
}

/// Covers TASKLIST-064, "The states do not know who reads them": an agent whose server was given the folder outside gets no task of the files there,
/// although it may open them, and its Next Task goes through the tasks that are given.
#[test]
fn serve_mcp_when_the_agent_was_given_the_folder_outside_should_read_no_task_of_the_files_there() {
    // Arrange
    let files = wharf();
    let winch = files.path("Outside/Winch.cs");
    let shared = SharedWorkbench::new(&files, vec![files.path("Outside")]).expect("the workbench can be made");
    shared.open_window();

    // Act
    let (shown, show_failed) = shared.agent_call(SHOW, json!({}));
    let at_first = read_by_an_agent(&shared);
    let steps: Vec<(Value, bool)> = (0..4).map(|_| shared.agent_call("command_view_next-task", json!({}))).collect();
    let gone_to = shared.open_documents();
    let (opened, open_failed) = shared.agent_call("command_file_open-file", json!({ "path": winch.display().to_string() }));
    let with_the_document = read_by_an_agent(&shared);

    // Assert
    let expected = (owned(&GIVEN), json!(2), json!(2), true, true);
    assert!(!show_failed, "{shown}");
    assert_eq!(at_first, expected);
    assert!(steps.iter().all(|(answer, failed)| !failed && !answer.to_string().contains(MARK)), "{steps:?}");
    assert!(!gone_to.is_empty() && gone_to.iter().all(|path| path.ends_with("Crate.cs")), "Next Task goes through the tasks given: {gone_to:?}");
    assert!(!open_failed, "the agent may open the file itself: {opened}");
    assert!(shared.open_documents().iter().any(|path| path.ends_with("Winch.cs")), "{:?}", shared.open_documents());
    assert_eq!(with_the_document, expected, "a file that is open as a document is checked like any other");
}

/// Covers TASKLIST-061, TASKLIST-065 and AGENTS.md rule 62: an agent selects, copies, groups, searches, sorts and goes to a task through MCP. No answer
/// holds a word of a task that is not given, a group without a task given is not given, and a number that is not the id of a task given is refused in
/// the words for an id that is not known.
#[test]
fn serve_mcp_when_an_agent_uses_the_commands_of_the_task_list_should_act_on_the_tasks_given_only() {
    // Arrange
    let files = wharf();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.person_runs("view.task-list", &[]);
    let (entries, _) = shared.agent_call(ENTRIES, json!({}));
    let ids: Vec<String> = entries["entries"].as_array().into_iter().flatten().map(|task| text_of(&task["id"])).collect();
    let (first, last) = (ids.first().cloned().unwrap_or_default(), ids.last().cloned().unwrap_or_default());
    let (unknown, is_unknown_refused) = shared.agent_call(OPEN, json!({ "entry": UNKNOWN_ID }));
    let calls = [
        (SELECT, json!({ "entry": first })),
        (SELECT, json!({ "entry": last, "selection": "range" })),
        ("command_task-list_copy", json!({})),
        ("command_task-list_group-by", json!({ "column": "file" })),
        ("command_task-list_search", json!({ "text": "winch" })),
        ("command_task-list_search", json!({ "text": "" })),
        ("command_task-list_sort", json!({ "column": "line", "direction": "down" })),
        (OPEN, json!({ "entry": last })),
    ];

    // Act
    let answers: Vec<(Value, bool)> = calls.iter().map(|(name, arguments)| shared.agent_call(name, arguments.clone())).collect();
    let (window, _) = shared.agent_call(WINDOW, json!({}));
    let numbers: Vec<String> = (0..TRIED_NUMBERS).map(|number| number.to_string()).filter(|number| !ids.contains(number)).collect();
    let tried: Vec<(Value, bool)> = numbers.iter().map(|number| shared.agent_call(OPEN, json!({ "entry": number }))).collect();

    // Assert
    let groups: Vec<&Value> = window["rows"].as_array().into_iter().flatten().filter(|row| row["kind"] == "group").map(|row| &row["count"]).collect();
    let unknown_message = unknown["message"].as_str().unwrap_or_default();
    assert_eq!(ids.len(), GIVEN.len(), "each task that is given has an id: {entries}");
    assert!(answers.iter().all(|(answer, failed)| !failed && !answer.to_string().contains(MARK)), "{answers:?}");
    assert_eq!(groups, [&json!(2)], "one group, of the file whose tasks are given: {window}");
    assert!(is_unknown_refused && unknown_message.contains(UNKNOWN_ID), "an id that is not known is refused with a message that names it: {unknown}");
    for (number, (answer, failed)) in numbers.iter().zip(&tried) {
        assert!(*failed, "the number {number}: {answer}");
        assert_eq!(answer["message"], json!(unknown_message.replace(UNKNOWN_ID, number)), "the number {number}");
    }
    let opened = shared.open_documents();
    assert!(!opened.is_empty() && opened.iter().all(|path| path.ends_with("Crate.cs")), "no other file was opened: {opened:?}");
}

/// Covers TASKLIST-061 and AGENTS.md rule 62: every command of the list is a tool that an agent can call, and each answers with what the command did,
/// also when the agent gives no arguments.
#[test]
fn serve_mcp_when_an_agent_calls_each_command_of_the_task_list_should_find_a_tool_that_answers() {
    // Arrange
    let files = wharf();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");

    for tool in COMMAND_TOOLS {
        // Act
        let (answer, _) = shared.agent_call(tool, json!({}));

        // Assert
        assert!(answer["kind"].is_string(), "{tool} is no tool, or does not say what it did: {answer}");
        assert!(!answer.to_string().contains(MARK), "{tool}: {answer}");
    }
}
