//! Integration tests for snapshots with the texts and values of a program: the command that takes one, and who may read them
//! (specs/debugger/memory-profiler.md).

use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::fixtures::FakeHeapRuntime;
use rustide_user_interface::{READ_PROGRAM_MEMORY, READ_PROGRAM_OUTPUT, RUN_PROGRAMS};
use rustide_workspace::fixtures::{FakeDump, FakeMemoryProfiler};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    profiler_limits_shell::{PROFILER, REFUSED, failure},
    profiler_shell::ProfilerShell,
    profiler_window::{draw, open_window},
};

/// The state with the texts and values of the open object.
const VALUES: &str = "memory-profiler.values";

/// Takes a snapshot with contents.
const TAKE: &str = "memory-profiler.take-snapshot-with-contents";

/// Returns a shell with a session of a program from whose dump a host reads [`FakeDump`].
fn shell_with_dump() -> ProfilerShell {
    let computer = FakeMemoryProfiler::new();
    computer.add_program(30, "Shop", FakeHeapRuntime::refusing(1));
    computer.set_dump(FakeDump::new());
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    shell.open_with_programs(1);
    shell.run("memory-profiler.attach", &[("process", "30")]);
    shell
}

/// Opens the first object of the type called `type_name` in the first snapshot of `shell`.
fn open_object_of(shell: &ProfilerShell, type_name: &str) {
    shell.open_snapshot(0);
    let types = shell.rows(0, 100);
    let listed = types.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let row = listed.iter().find(|row| row.to_string().contains(type_name)).and_then(|row| row.get("row")?.as_str().map(str::to_owned));
    shell.run("memory-profiler.open-type", &[("row", &row.expect("the type is listed"))]);
    shell.settle();
    let object = shell.column("row").first().and_then(Value::as_str).map(str::to_owned).expect("the type has an object");
    shell.run("memory-profiler.open-object", &[("row", &object)]);
    shell.settle();
}

/// Covers MEMPROF-084, MEMPROF-106 and MEMPROF-140: the snapshot can be opened, and the state tells the fields of an order and the text of a string.
#[test]
fn take_snapshot_with_contents_when_a_program_is_attached_should_let_a_person_read_its_values() {
    // Arrange
    let shell = shell_with_dump();

    // Act
    let taken = shell.run(TAKE, &[]);
    shell.settle();
    open_object_of(&shell, "Order");
    let order = shell.whole_state(VALUES);
    open_object_of(&shell, "String");
    let text = shell.whole_state(VALUES);

    // Assert
    assert_eq!(taken, CommandOutcome::Completed);
    assert_eq!((shell.state("/snapshots/0/state"), shell.state("/snapshots/0/hasContents")), (json!("complete"), json!(true)));
    let names: Vec<Value> = order["values"].as_array().into_iter().flatten().map(|field| field["name"].clone()).collect();
    assert_eq!((names, &order["kind"], &order["count"]), (vec![json!("Next"), json!("Count")], &json!("fields"), &json!(2)));
    assert_eq!((&order["values"][0]["value"]["text"], &order["values"][1]["value"]), (&json!(FakeDump::SECRET), &json!(FakeDump::COUNT)));
    assert_eq!((&text["kind"], &text["values"][0]["text"]), (&json!("text"), &json!(FakeDump::SECRET)));
}

/// Covers MEMPROF-106: the arrow at Take Snapshot opens a menu with both kinds of snapshots, and taking one closes it.
#[test]
fn open_taking_menu_when_a_program_is_attached_should_stay_open_until_a_snapshot_is_taken() {
    // Arrange
    let shell = shell_with_dump();
    let mut window = open_window(&shell);

    // Act
    let opened = shell.run("memory-profiler.open-taking-menu", &[]);
    draw(&mut window);
    draw(&mut window);
    let menu = shell.state("/menu");
    shell.run(TAKE, &[]);
    shell.settle();
    draw(&mut window);

    // Assert
    assert_eq!((opened, menu, shell.state("/menu")), (CommandOutcome::Completed, json!("taking"), json!(null)));
}

/// Covers MEMPROF-106: without a session there is no such menu.
#[test]
fn open_taking_menu_when_there_is_no_session_should_say_why() {
    // Arrange
    let shell = ProfilerShell::new(FakeMemoryProfiler::new()).expect("the shell starts");
    shell.open_with_programs(0);

    // Act
    let refused = shell.run("memory-profiler.open-taking-menu", &[]);

    // Assert
    assert!(!matches!(refused, CommandOutcome::Completed), "{refused:?}");
}

/// Covers MEMPROF-140: with `debugged` the command is about the program that is debugged, and there is none.
#[test]
fn take_snapshot_with_contents_when_nothing_is_debugged_should_say_why() {
    // Arrange
    let shell = shell_with_dump();

    // Act
    let outcomes = ["debugged", "another"].map(|program| shell.run(TAKE, &[("program", program)]));

    // Assert
    assert!(outcomes.iter().all(|outcome| !failure(outcome).is_empty()), "{outcomes:?}");
    assert_eq!(shell.state("/snapshots").as_array().map(Vec::len), Some(0));
}

/// Covers MEMPROF-143 and MEMPROF-144: an agent with every permission but one of the two is told that the values are withheld and by which permission, whatever
/// is open, and no other state tells a text. With both it reads them.
#[test]
fn values_when_an_agent_may_not_read_the_memory_should_be_withheld_and_told_nowhere() {
    // Arrange
    let shell = shell_with_dump();
    let without = |missing: &str| shell.state_for_an_agent(&shell.all_but(&[missing]), VALUES);
    let before = without(READ_PROGRAM_MEMORY.name);
    shell.run(TAKE, &[]);
    shell.settle();
    open_object_of(&shell, "Order");

    // Act
    let of_memory = without(READ_PROGRAM_MEMORY.name);
    let of_output = without(READ_PROGRAM_OUTPUT.name);
    let others = shell.states_for_an_agent(&shell.all_but(&[READ_PROGRAM_MEMORY.name]));
    let allowed = shell.state_for_an_agent(&[READ_PROGRAM_OUTPUT.name, READ_PROGRAM_MEMORY.name], VALUES);

    // Assert
    for (state, permission) in [(&of_memory, READ_PROGRAM_MEMORY), (&of_output, READ_PROGRAM_OUTPUT)] {
        assert!(state["withheld"].as_str().is_some_and(|words| words.contains(permission.name)), "{state}");
        assert_eq!(state.as_object().map(serde_json::Map::len), Some(1), "{state}");
    }
    assert_eq!(before, of_memory);
    let telling: Vec<&str> = others.iter().filter(|(_, state)| state.to_string().contains(FakeDump::SECRET)).map(|(id, _)| *id).collect();
    assert_eq!(telling, Vec::<&str>::new());
    assert!(allowed.to_string().contains(FakeDump::SECRET), "{allowed}");
}

/// Covers MEMPROF-142 and MEMPROF-144: with Run Programs alone an agent takes the snapshot, and learns no text by it.
#[test]
fn take_snapshot_with_contents_when_an_agent_may_run_programs_should_tell_no_text() {
    // Arrange
    let shell = shell_with_dump();
    let others = shell.all_but(&[RUN_PROGRAMS.name]);

    // Act
    let refused = shell.run_as_an_agent(&others, TAKE, &[]);
    let taken = shell.run_as_an_agent(&[RUN_PROGRAMS.name], TAKE, &[]);
    shell.settle();

    // Assert
    assert!(failure(&refused).starts_with(REFUSED) && failure(&refused).contains(RUN_PROGRAMS.name), "{refused:?}");
    assert_eq!((taken, shell.state("/snapshots/0/state")), (CommandOutcome::Completed, json!("complete")));
    assert!(!shell.whole_state(PROFILER).to_string().contains(FakeDump::SECRET));
}

/// Covers MEMPROF-102 and MEMPROF-144: an agent could read the texts in the file, so saving needs the permission for them too.
#[test]
fn save_snapshot_when_it_has_contents_should_need_the_permission_to_read_them() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let path = folder.path().join("orders.rtsnapshot");
    let shell = shell_with_dump();
    shell.run(TAKE, &[]);
    shell.settle();
    let (id, path_text) = (shell.snapshot_id(0), path.to_string_lossy().into_owned());
    let arguments = [("snapshot", id.as_str()), ("path", path_text.as_str())];

    // Act
    let refused = shell.run_as_an_agent(&shell.all_but(&[READ_PROGRAM_MEMORY.name]), "memory-profiler.save-snapshot", &arguments);
    shell.settle();
    let was_written = path.exists();
    shell.run("memory-profiler.save-snapshot", &arguments);
    shell.wait_until(|_| path.exists());

    // Assert
    assert!(failure(&refused).contains(READ_PROGRAM_MEMORY.name) && !was_written, "{refused:?}");
}
