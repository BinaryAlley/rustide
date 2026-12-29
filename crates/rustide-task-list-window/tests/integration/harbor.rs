//! [`harbor`]: a solution with tasks in files that are open to agents and in files that are not, and what the tests of the limits of agents need to act as
//! an agent and to see what a person sees (TASKLIST-060 to TASKLIST-066).
//!
//! An agent's command runs as automation runs it, on behalf of an agent that was given no folders of its own. What a person sees is read off the window
//! itself, as the rows that are drawn and as the lines that the person's own Copy writes, because both states leave out what agents do not get.

use std::{fs, path::Path};

use gpui::{Modifiers, MouseButton, VisualTestContext};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, FileAccess, StatePart, StateRegistry};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::task_list_shell::{TaskListShell, click, press_on, row_selector, text_in};

/// The word that the description of every task of [`harbor`] has that automation does not give, and nothing else in the solution.
pub(crate) const MARK: &str = "zebra";

/// Copies the selected tasks (TASKLIST-043).
pub(crate) const COPY: &str = "task-list.copy";

/// Goes to the next task (TASKLIST-042).
pub(crate) const NEXT: &str = "view.next-task";

/// Goes to the previous task (TASKLIST-042).
pub(crate) const PREVIOUS: &str = "view.previous-task";

/// An id that no task has.
pub(crate) const UNKNOWN_ID: &str = "987654321";

/// What the status bar says when Next Task or Previous Task finds no task (TASKLIST-042).
pub(crate) const NO_TASK_SHOWN: &str = "The Task List shows no task.";

/// The files of [`harbor`] with comments that are open to agents.
pub(crate) const OPEN_FILES: [&str; 4] = ["Shop/Harbor.Boats/Ferry.cs", "Shop/Harbor.Boats/Tug.cs", "Shop/Harbor.Cranes/Crane.cs", "Shop/notes/Tide.cs"];

/// The files of [`harbor`] that are not open to agents: two outside the solution's folder, and one in a folder that is closed to agents by its name.
pub(crate) const CLOSED_FILES: [&str; 3] = ["Outside/Winch.cs", "Outside/Vault/Safe.cs", "Shop/Harbor.Locks/.git/Hook.cs"];

/// What the files of [`CLOSED_FILES`] hold in [`harbor`], in the same order.
const CLOSED_TEXTS: [&str; 3] =
    ["// TODO: grease the zebra winch\n", "// HACK: the zebra safe is open\n// UnresolvedMergeConflict in the zebra ledger\n", "// TODO: oil the zebra hook\n"];

/// Bytes that are no text.
pub(crate) const NO_TEXT: [u8; 12] = [b'/', b'/', b' ', b'T', b'O', b'D', b'O', 0, 0xFF, 0xFE, 0, 1];

/// The descriptions of the tasks of [`harbor`] that automation gives, in the order of TASKLIST-030.
pub(crate) const GIVEN_TASKS: [&str; 5] =
    ["TODO: paint the ferry", "HACK: the horn is stuck", "UNDONE: fuel the tug", "TODO: test the crane", "TODO: read the tide table"];

/// The descriptions of every task of [`harbor`], as a person's window lists them, in the order of TASKLIST-030. Those at the places 0, 4, 6 and 7, counted
/// from 0, are not given by automation.
pub(crate) const EVERY_TASK: [&str; 9] = [
    "UnresolvedMergeConflict in the zebra ledger",
    "TODO: paint the ferry",
    "HACK: the horn is stuck",
    "UNDONE: fuel the tug",
    "TODO: grease the zebra winch",
    "TODO: test the crane",
    "HACK: the zebra safe is open",
    "TODO: oil the zebra hook",
    "TODO: read the tide table",
];

/// What the files of [`harbor_with`] hold that are not open to agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClosedFiles {
    /// The tasks of [`EVERY_TASK`] that have the [`MARK`].
    Tasks,
    /// Code without a comment.
    NoTasks,
    /// Bytes that are no text.
    NoText,
    /// Nothing: the files are missing.
    Missing,
    /// Nothing, and no project holds them.
    NotHeld,
}

/// Returns a solution with tasks in three projects and in a file of no project:
///
/// ```text
/// Shop/Harbor.Boats/Ferry.cs       line 1: TODO: paint the ferry; line 3: HACK: the horn is stuck
/// Shop/Harbor.Boats/Tug.cs         line 2: UNDONE: fuel the tug
/// Outside/Winch.cs                 line 1: TODO: grease the zebra winch; held by Harbor.Cranes; outside the solution's folder
/// Shop/Harbor.Cranes/Crane.cs      line 1: TODO: test the crane
/// Outside/Vault/Safe.cs            line 1: HACK: the zebra safe is open; line 2: UnresolvedMergeConflict in the zebra ledger; held by Harbor.Locks
/// Shop/Harbor.Locks/.git/Hook.cs   line 1: TODO: oil the zebra hook; held by Harbor.Locks; in a folder that is closed to agents
/// Shop/notes/Tide.cs               line 1: TODO: read the tide table; in a solution folder
/// ```
pub(crate) fn harbor() -> SolutionOnDisk {
    harbor_with(ClosedFiles::Tasks)
}

/// Returns the solution of [`harbor`], whose files that are not open to agents hold what `closed` says.
pub(crate) fn harbor_with(closed: ClosedFiles) -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Harbor.Boats/Ferry.cs", "// TODO: paint the ferry\nclass Ferry { }\n// HACK: the horn is stuck\n");
    files.write("Shop/Harbor.Boats/Tug.cs", "class Tug {\n    // UNDONE: fuel the tug\n}\n");
    files.write("Shop/Harbor.Cranes/Crane.cs", "// TODO: test the crane\n");
    files.write("Shop/notes/Tide.cs", "// TODO: read the tide table\n");
    for (name, tasks) in CLOSED_FILES.into_iter().zip(CLOSED_TEXTS) {
        let contents: Option<&[u8]> = match closed {
            ClosedFiles::Tasks => Some(tasks.as_bytes()),
            ClosedFiles::NoTasks => Some(b"class Quiet { }\n"),
            ClosedFiles::NoText => Some(&NO_TEXT),
            ClosedFiles::Missing | ClosedFiles::NotHeld => None,
        };
        if let Some(contents) = contents {
            files.write(name, contents);
        }
    }
    let [winch, safe, hook] = CLOSED_FILES;
    let is_held = closed != ClosedFiles::NotHeld;
    let of_the_cranes: &[&str] = if is_held { &[winch, "Shop/Harbor.Cranes/Crane.cs"] } else { &["Shop/Harbor.Cranes/Crane.cs"] };
    let of_the_locks: &[&str] = if is_held { &[safe, hook] } else { &[] };
    files.add_project("Harbor.Boats", &["Shop/Harbor.Boats/Ferry.cs", "Shop/Harbor.Boats/Tug.cs"]);
    files.add_project("Harbor.Cranes", of_the_cranes);
    files.add_project("Harbor.Locks", of_the_locks);
    files.add_solution_item("Shop/notes/Tide.cs");
    files
}

/// Runs the command `id` with the arguments `pairs` of names and values on behalf of `origin`, as automation runs it for an agent, and lets everything it
/// started come to its end.
pub(crate) fn run_as(shell: &TaskListShell, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let outcome =
        shell.context.update(|app| CommandDispatcher::run_for(app, origin, |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)));
    shell.settle();
    outcome
}

/// Runs the command `id` as [`run_as`] does, for an agent that was given no folders of its own.
pub(crate) fn run_as_agent(shell: &TaskListShell, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    run_as(shell, CommandOrigin::Agent(None), id, pairs)
}

/// Returns whether the one on whose behalf `origin` acts may use the file at `path` at this moment, as the one place says that decides it.
pub(crate) fn is_open_to(shell: &TaskListShell, origin: CommandOrigin, path: &Path) -> bool {
    let access = shell.context.update(|app| CommandDispatcher::run_for(app, origin, |agent_app| FileAccess::now(agent_app)));
    access.check_on_disk(path).is_ok()
}

/// Returns whether an agent that was given no folders of its own may use the file at `path` at this moment: whether the file is open to agents.
pub(crate) fn is_open_to_agents(shell: &TaskListShell, path: &Path) -> bool {
    is_open_to(shell, CommandOrigin::Agent(None), path)
}

/// Removes the link `link`, not what it leads to.
///
/// # Panics
///
/// Panics when the disk refuses, which makes the test fail.
pub(crate) fn remove_link(link: &Path) {
    let removed = if cfg!(windows) { fs::remove_dir(link) } else { fs::remove_file(link) };
    assert!(removed.is_ok(), "the link {} cannot be removed: {removed:?}", link.display());
}

/// Returns `message` with "<name>" in the place of `name`, however the message writes it, so that what two commands said about two names can be compared.
pub(crate) fn without_name(message: &str, name: &str) -> String {
    message.replace(&name.replace('\\', "\\\\"), "<name>").replace(name, "<name>")
}

/// Returns what a failed command said, or an empty text for any other outcome.
pub(crate) fn refusal(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Failed { message } => message.clone(),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => String::new(),
    }
}

/// Returns the text on the clipboard.
pub(crate) fn copied(shell: &TaskListShell) -> String {
    shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
}

/// Returns the descriptions in the lines on the clipboard, which a Copy wrote while the columns were those shown at first.
pub(crate) fn copied_descriptions(shell: &TaskListShell) -> Vec<String> {
    copied(shell).lines().map(|line| line.split('\t').nth(1).unwrap_or_default().to_owned()).collect()
}

/// Returns how many rows the window draws, of tasks and of groups.
pub(crate) fn drawn_rows(window: &mut VisualTestContext) -> usize {
    window.run_until_parked();
    let mut count = 0;
    while window.debug_bounds(row_selector(count)).is_some() {
        count += 1;
    }
    count
}

/// Returns the descriptions of the tasks that a person sees in the window, top down: the person selects every row that is drawn, and the person's own Copy
/// writes them. The columns must be those shown at first.
pub(crate) fn seen_by_a_person(shell: &TaskListShell, window: &mut VisualTestContext) -> Vec<String> {
    let Some(last) = drawn_rows(window).checked_sub(1) else { return Vec::new() };
    click(window, row_selector(0));
    press_on(window, row_selector(last), MouseButton::Left, Modifiers::shift(), 1);
    shell.run(COPY, &[]);
    copied_descriptions(shell)
}

/// Returns every registered state as automation gives it, by its name: the state as it is read whole, and for a long state also as many of its entries
/// as one answer holds. The history of the clipboard is left out: it has what a person copied, whatever that is, and needs a permission of its own
/// (MCPOPTIONS-060).
pub(crate) fn every_state(shell: &TaskListShell) -> Vec<(&'static str, Value)> {
    shell.context.read(|app| {
        let read = |id: &str| {
            let whole = StateRegistry::read(app, id).unwrap_or_default();
            let part = StateRegistry::read_part(app, id, StatePart::new(Some(0), Some(StatePart::MAXIMUM_COUNT))).unwrap_or_default();
            Value::Array(vec![whole, part])
        };
        StateRegistry::states(app).into_iter().filter(|(id, _)| *id != "edit.clipboard-history").map(|(id, _)| (id, read(id))).collect()
    })
}

/// Returns the names of the states that hold the [`MARK`], which no state does that leaves out the tasks that automation does not give.
pub(crate) fn states_with_the_mark(shell: &TaskListShell) -> Vec<&'static str> {
    every_state(shell).into_iter().filter(|(_, state)| state.to_string().contains(MARK)).map(|(id, _)| id).collect()
}

/// Returns the ids of the tasks that automation gives, as commands take them, in the order of the list.
pub(crate) fn given_ids(shell: &TaskListShell) -> Vec<String> {
    shell.tasks().iter().map(|task| text_in(task, "id")).collect()
}

/// Returns `value` without the ids of its tasks and rows.
pub(crate) fn without_ids(value: Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.into_iter().map(without_ids).collect()),
        Value::Object(fields) => Value::Object(fields.into_iter().filter(|(name, _)| name != "id").map(|(name, field)| (name, without_ids(field))).collect()),
        other @ (Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)) => other,
    }
}
