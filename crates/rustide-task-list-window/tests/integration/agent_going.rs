//! Integration tests for the commands of an agent that go to a task: the disk is asked before a file opens, and the commands take effect in the order in
//! which they ran (TASKLIST-076).

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, FileAccess};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::{
    harbor::{GIVEN_TASKS, NEXT, NO_TASK_SHOWN, PREVIOUS, harbor, remove_link, run_as_agent},
    task_list_shell::{OPEN, TaskListShell, text_in},
};

/// Returns the paths of the open documents.
fn open_documents(shell: &TaskListShell) -> Vec<String> {
    let documents = shell.state("shell.documents");
    documents.get("documents").and_then(Value::as_array).into_iter().flatten().map(|document| text_in(document, "path")).collect()
}

/// Runs the command `id` with the arguments `pairs` for an agent that was given no folders of its own. What it starts in the background has not run yet.
fn start_as_agent(shell: &TaskListShell, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let run = |agent_app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app);
    shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run))
}

/// Covers TASKLIST-076: the commands of an agent that go to a task take effect one after the other, also when the next one runs before the disk was asked
/// for the one before. Each begins at the task that the one before it selected.
#[test]
fn next_task_when_an_agent_runs_commands_before_the_disk_was_asked_should_take_every_step_in_order() {
    // Arrange
    let files = harbor();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let tide = shell.id_of("TODO: read the tide table");

    // Act
    let outcomes = [
        start_as_agent(&shell, NEXT, &[]),
        start_as_agent(&shell, NEXT, &[]),
        start_as_agent(&shell, PREVIOUS, &[]),
        start_as_agent(&shell, OPEN, &[("entry", &tide)]),
        start_as_agent(&shell, NEXT, &[]),
        start_as_agent(&shell, NEXT, &[]),
    ];
    let before_the_disk_was_asked = (shell.selected(), open_documents(&shell));
    shell.settle();

    // Assert
    assert!(outcomes.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{outcomes:?}");
    assert_eq!(before_the_disk_was_asked, (Vec::new(), Vec::new()), "no file opens for an agent before the disk was asked");
    assert_eq!(shell.selected(), GIVEN_TASKS.get(1..2).unwrap_or_default(), "the first task follows the last one, and the second follows it");
    assert_eq!(shell.caret().map(|(path, _)| path), Some(files.path("Shop/Harbor.Boats/Ferry.cs")));
}

/// Covers TASKLIST-076 with TASKLIST-067: when the link of a task's file leads outside by the time an agent goes to the task, the command has run, nothing
/// is opened or selected, and the status bar says why in the sentence that the agent would get for the file.
#[test]
fn open_entry_when_the_link_of_a_given_task_leads_outside_by_now_should_open_nothing_and_say_why_in_the_status_bar() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Harbor.Boats/Ferry.cs", "// TODO: paint the ferry\n");
    files.write("Shop/Real/Linked.cs", "// TODO: stay on the pier\n");
    files.write("Outside/Elsewhere/Linked.cs", "// TODO: zebra behind the link\n");
    files.link_folder("Shop/Harbor.Boats/Link", "Shop/Real");
    files.add_project("Harbor.Boats", &["Shop/Harbor.Boats/Ferry.cs", "Shop/Harbor.Boats/Link/Linked.cs"]);
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let linked = shell.id_of("TODO: stay on the pier");
    remove_link(&files.path("Shop/Harbor.Boats/Link"));
    files.link_folder("Shop/Harbor.Boats/Link", "Outside/Elsewhere");
    let of_an_agent = shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| FileAccess::now(agent_app)));
    let why = of_an_agent.check_on_disk(&files.path("Shop/Harbor.Boats/Link/Linked.cs")).err();

    // Act
    let outcome = run_as_agent(&shell, OPEN, &[("entry", &linked)]);

    // Assert
    assert_ne!(linked, "", "a task behind a link that stays in the solution's folder is given");
    assert_eq!(outcome, CommandOutcome::Completed, "the command returns before the disk was asked");
    assert_eq!((Some(shell.status()), why.is_some()), (why, true), "the status bar says why the file may not be used");
    assert_eq!((open_documents(&shell), shell.selected()), (Vec::new(), Vec::new()), "nothing is opened and nothing selected");
}

/// Covers TASKLIST-076 with TASKLIST-065: Next Task of an agent passes over a task whose file leads outside by now, and when that is so for every task
/// the status bar says that no task is shown, with nothing opened and nothing selected.
#[test]
fn next_task_when_the_links_of_all_given_tasks_lead_outside_by_now_should_say_that_no_task_is_shown() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Real/Linked.cs", "// TODO: stay on the pier\n// TODO: mend the net\n");
    files.write("Outside/Elsewhere/Linked.cs", "// TODO: zebra behind the link\n// TODO: zebra in the net\n");
    files.add_project("Harbor.Boats", &["Shop/Harbor.Boats/Link/Linked.cs"]);
    files.link_folder("Shop/Harbor.Boats/Link", "Shop/Real");
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let given_before = shell.descriptions();
    remove_link(&files.path("Shop/Harbor.Boats/Link"));
    files.link_folder("Shop/Harbor.Boats/Link", "Outside/Elsewhere");

    // Act
    let outcome = run_as_agent(&shell, NEXT, &[]);

    // Assert
    assert_eq!(given_before, ["TODO: stay on the pier", "TODO: mend the net"]);
    assert_eq!((outcome, shell.status()), (CommandOutcome::Completed, NO_TASK_SHOWN.to_owned()));
    assert_eq!((open_documents(&shell), shell.selected()), (Vec::new(), Vec::new()), "nothing is opened and nothing selected");
}
