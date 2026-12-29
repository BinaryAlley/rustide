//! Integration tests for snapshots with the texts and values of a program: the command that takes one, and who may read them
//! (specs/debugger/memory-profiler.md).

use std::fs;

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::fixtures::FakeHeapRuntime;
use rustide_user_interface::{READ_PROGRAM_MEMORY, READ_PROGRAM_OUTPUT, RUN_PROGRAMS};
use rustide_workspace::fixtures::{FakeDump, FakeMemoryProfiler};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    overview::with_overview,
    profiler_limits_shell::{PROFILER, REFUSED, failure},
    profiler_shell::ProfilerShell,
    profiler_window::{click, draw, open_window},
};

/// The state with the texts and values of the open object.
const VALUES: &str = "memory-profiler.values";

/// Takes a snapshot with contents.
const TAKE: &str = "memory-profiler.take-snapshot-with-contents";

/// The commands that open what stands out in the texts and values.
const OPEN_FINDINGS: [&str; 3] = ["memory-profiler.open-equal-strings", "memory-profiler.open-nearly-empty-arrays", "memory-profiler.open-event-handlers"];

/// Returns a shell with a session of a program from whose dump a host reads [`FakeDump`].
fn shell_with_dump() -> ProfilerShell {
    shell_with(FakeDump::new())
}

/// Returns a shell with a session of a program from whose dump a host reads `dump`.
fn shell_with(dump: FakeDump) -> ProfilerShell {
    let computer = FakeMemoryProfiler::new();
    computer.add_program(30, "Shop", FakeHeapRuntime::refusing(1));
    computer.set_dump(dump);
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    shell.open_with_programs(1);
    shell.run("memory-profiler.attach", &[("process", "30")]);
    shell
}

/// Returns a shell with the overview of the snapshot of [`FakeDump::with_findings`].
fn shell_with_findings() -> ProfilerShell {
    let shell = shell_with(FakeDump::with_findings());
    shell.run(TAKE, &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell.run("memory-profiler.show-overview", &[]);
    shell.settle();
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

/// Covers MEMPROF-067 and MEMPROF-141: the overview names the equal strings, the empty array and the window that only a delegate holds, and draws them.
#[test]
fn show_overview_when_the_snapshot_has_contents_should_show_what_stands_out_in_them() {
    // Arrange
    let shell = shell_with_findings();
    let mut window = open_window(&shell);
    draw(&mut window);

    // Act
    let findings = shell.state("/overview/contents/findings");

    // Assert
    assert_eq!(findings["equalStrings"]["objects"], 2, "{findings}");
    assert_eq!(findings["equalStrings"]["largest"][0]["text"], json!(format!("\"{}\"", FakeDump::SECRET)));
    assert_eq!((&findings["nearlyEmptyArrays"]["wastedBytes"], &findings["eventHandlers"]["objects"]), (&json!(4_000), &json!(1)));
    assert_eq!(findings["eventHandlers"]["largest"][0]["type"], "Shop.Window");
    let drawn = ["memory-profiler-equal-strings", "memory-profiler-nearly-empty-arrays", "memory-profiler-event-handlers"];
    assert!(drawn.into_iter().all(|name| window.debug_bounds(name).is_some()));
}

/// Covers MEMPROF-067: a double-click on a text opens its strings, and the link of a finding with one object opens that object.
#[test]
fn open_equal_strings_when_a_finding_is_opened_should_open_its_objects() {
    // Arrange
    let shell = shell_with_findings();
    let mut window = open_window(&shell);
    draw(&mut window);

    // Act
    click(&mut window, "memory-profiler-equal-strings-0", MouseButton::Left, 2);
    shell.settle();
    let strings = (shell.state("/view"), shell.rows(0, 1).get("rowCount").cloned());
    let unknown = ["0", "2", "first"].map(|group| shell.run("memory-profiler.open-equal-strings", &[("group", group)]));
    shell.run("memory-profiler.open-event-handlers", &[]);
    shell.settle();
    let held = shell.state("/subject/address");
    shell.run("memory-profiler.open-nearly-empty-arrays", &[]);
    shell.settle();

    // Assert
    assert_eq!(strings, (json!("types"), Some(json!(1))));
    assert!(unknown.iter().all(|outcome| !failure(outcome).is_empty()), "{unknown:?}");
    assert_eq!((held, shell.state("/subject/address")), (json!("0x4000"), json!("0x5000")));
}

/// Covers MEMPROF-067: without contents the overview says how to get them, and the commands say why they cannot do anything.
#[test]
fn open_equal_strings_when_the_snapshot_has_no_contents_should_say_why() {
    // Arrange
    let shell = with_overview();
    let mut window = open_window(&shell);
    draw(&mut window);

    // Act
    let outcomes = OPEN_FINDINGS.map(|command| shell.run(command, &[]));

    // Assert
    assert!(outcomes.iter().all(|outcome| failure(outcome).contains("Take Snapshot with Contents")), "{outcomes:?}");
    assert!(window.debug_bounds("memory-profiler-contents-message").is_some());
}

/// Covers MEMPROF-068 and MEMPROF-105: the object that nothing holds opens from the overview.
#[test]
fn open_not_held_when_the_snapshot_is_of_a_dump_should_open_what_nothing_holds() {
    // Arrange
    let shell = shell_with_dump();
    shell.run(TAKE, &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell.run("memory-profiler.show-overview", &[]);
    shell.settle();
    let count = shell.state("/overview/figures/objectsThatNothingHolds");

    // Act
    shell.run("memory-profiler.open-not-held", &[]);
    shell.settle();

    // Assert
    assert_eq!((count, shell.state("/subject/address")), (json!(1), json!("0x4000")));
}

/// Covers MEMPROF-144 and MEMPROF-147: an agent without Read Program Memory learns nothing of what stands out in the texts and values, and cannot open it.
#[test]
fn open_equal_strings_when_an_agent_may_not_read_the_memory_should_be_refused() {
    // Arrange
    let shell = shell_with_findings();
    let permissions = shell.all_but(&[READ_PROGRAM_MEMORY.name]);

    // Act
    let state = shell.state_for_an_agent(&permissions, PROFILER);
    let refused = OPEN_FINDINGS.map(|command| shell.run_as_an_agent(&permissions, command, &[]));

    // Assert
    let contents = &state["overview"]["contents"];
    assert!(contents["withheld"].as_str().is_some_and(|words| words.contains(READ_PROGRAM_MEMORY.name)), "{contents}");
    assert_eq!(contents.as_object().map(serde_json::Map::len), Some(1), "{contents}");
    assert!(refused.iter().all(|outcome| failure(outcome).contains(READ_PROGRAM_MEMORY.name)), "{refused:?}");
}

/// Covers MEMPROF-059, MEMPROF-081, MEMPROF-082 and MEMPROF-083: the names of the fields stand in each view of an object that has a place for them.
#[test]
fn show_refers_to_when_the_snapshot_has_contents_should_name_the_fields() {
    // Arrange
    let shell = shell_with_findings();
    shell.run("memory-profiler.open-event-handlers", &[]);
    shell.settle();
    let names_in = |command: &'static str| {
        shell.run(command, &[]);
        shell.settle();
        shell.column("field")
    };

    // Act
    let refers_to = names_in("memory-profiler.show-refers-to");
    let line = shell.state("/line");
    let referred_to_by = names_in("memory-profiler.show-referred-to-by");
    let path = names_in("memory-profiler.show-paths");
    let holding = names_in("memory-profiler.show-what-holds-it");

    // Assert
    assert_eq!((refers_to, referred_to_by), (vec![json!("Title")], vec![json!("_target")]));
    assert!(path.contains(&json!("_target")) && holding.contains(&json!("_target")), "{path:?} {holding:?}");
    assert_eq!(shell.state("/holding/note"), json!(null));
    assert!(!line.to_string().contains("missing"), "{line}");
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

/// Covers MEMPROF-104: a dump opens like any other file, by the command for snapshots and by that for all files, and its snapshot is shown when it is read.
#[test]
fn open_file_when_the_file_is_a_dump_should_show_its_snapshot_and_leave_the_file() {
    for command in ["memory-profiler.open-file", "file.open-file"] {
        // Arrange
        let folder = TempDir::new().expect("there are temporary folders");
        let path = folder.path().join("yesterday.dmp");
        fs::write(&path, FakeDump::DUMP_BYTES).expect("the file can be written");
        let shell = shell_with_dump();

        // Act
        shell.run(command, &[("path", &path.to_string_lossy())]);
        shell.wait_until(|known| known.state("/view") == "overview");

        // Assert
        assert_eq!((shell.state("/snapshots/0/hasContents"), shell.state("/session/origin")), (json!(true), json!("file")), "{command}");
        assert_eq!(fs::read(&path).ok().as_deref(), Some(FakeDump::DUMP_BYTES), "{command}");
    }
}

/// Covers MEMPROF-045 and MEMPROF-104: a dump is not added to a session, and no snapshot is saved as one.
#[test]
fn add_file_when_the_file_is_a_dump_should_say_why_not() {
    // Arrange
    let shell = shell_with_dump();

    // Act
    let outcomes = ["memory-profiler.add-file", "memory-profiler.save-snapshot"].map(|command| shell.run(command, &[("path", "C:\\dumps\\yesterday.dmp")]));

    // Assert
    assert!(outcomes.iter().all(|outcome| failure(outcome).contains(".rtsnapshot")), "{outcomes:?}");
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
