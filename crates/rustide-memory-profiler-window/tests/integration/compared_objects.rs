//! Integration tests for the comparison of two snapshots object by object.

use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::{
    HeapPart, ObjectAddress, RuntimeTypeId, SurvivalEvent, SurvivedCollection, SurvivedStretch, ToldGeneration, ToldObject,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    profiler_limits_shell::{PROFILER, is_withheld},
    profiler_shell::{ProfilerShell, profiling},
};

/// The only stretch of the heap: its start and its length.
const HEAP: (u64, u64) = (0x1000, 0x80_000);

/// Returns the small heap in [`HEAP`] with the objects `added`.
fn heap_with(added: Vec<ToldObject>) -> Vec<FakeHeapStep> {
    let steps = [FakeHeapStep::Objects(2, added), FakeHeapStep::stretch(HeapPart::Generation2, HEAP.0, HEAP.1)];
    FakeHeapStep::small_heap_with(&steps, FakeHeapStep::is_collection_end)
}

/// Returns what the runtime tells of the collection of a snapshot which the list and the array of the small heap survive, but not its delegate.
fn collected() -> SurvivalEvent {
    let address = ObjectAddress::new;
    let stays = |start, length| SurvivedStretch { from: address(start), to: address(start), length };
    SurvivalEvent::Collected(SurvivedCollection {
        number: FakeHeapStep::COLLECTION,
        collected: vec![ToldGeneration { part: HeapPart::Generation2, start: address(HEAP.0), length: HEAP.1 }],
        survivors: vec![stays(0x2000, 32), stays(0x3000, 200_000)],
    })
}

/// Returns the shell with the comparison of two snapshots. Between them the delegate has died, another one has come to its place, and an array has come. The
/// objects are followed if `follows_objects` holds.
fn compared(follows_objects: bool) -> ProfilerShell {
    let shell = profiling(&heap_with(Vec::new()));
    let setting = Setting { name: "memory-profiler.follow-objects", default: false, description: "" };
    shell.context.update(|app| SettingsRegistry::set(app, &setting, follows_objects));
    let array = ToldObject { address: ObjectAddress::new(0x50_000), size: 1_000, type_id: RuntimeTypeId::new(0x12), reference_count: 0 };
    for added in [Vec::new(), vec![array]] {
        shell.computer.add_program(30, "Shop", FakeHeapRuntime::telling(&heap_with(added)));
        shell.computer.tell_survival_at_next_snapshot(vec![collected()]);
        shell.run("memory-profiler.take-snapshot", &[]);
        shell.settle();
    }
    for place in 0..2 {
        shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(place))]);
    }
    shell.run("memory-profiler.compare", &[]);
    shell.settle();
    shell
}

/// Returns the name of the row of the type `name`.
fn row_of(shell: &ProfilerShell, name: &str) -> String {
    let place = shell.column("name").iter().position(|shown| shown == name);
    place.and_then(|found| shell.column("row").get(found)?.as_str().map(str::to_owned)).unwrap_or_default()
}

/// Covers MEMPROF-043 and MEMPROF-141.
#[test]
fn run_when_the_objects_were_followed_should_list_surviving_new_and_dead_ones() {
    // Arrange
    let shell = compared(true);

    // Act
    let rows = shell.rows(0, 10);

    // Assert
    let numbers = ["surviving-objects", "new-objects", "dead-objects", "objects-difference", "surviving-bytes", "new-bytes", "dead-bytes", "bytes-difference"];
    let values = |row: &Value| numbers.map(|column| row.get(column).and_then(Value::as_i64).unwrap_or(-1));
    assert_eq!(rows.get("table"), Some(&json!("compared-objects")));
    assert_eq!(rows.pointer("/rows/0").map(values), Some([2, 2, 1, 1, 200_032, 1_024, 24, 1_000]));
    assert_eq!(rows.pointer("/rows/1").map(values), Some([1, 1, 0, 1, 200_000, 1_000, 0, 1_000]), "the array has grown most");
    let state = ["isByObject", "byTypeBecause", "survivedBytes", "newBytes", "deadBytes"].map(|field| shell.state(&format!("/comparison/{field}")));
    assert_eq!(state, [json!(true), Value::Null, json!(200_032), json!(1_024), json!(24)]);
}

/// Covers MEMPROF-046 and MEMPROF-141: the bars on the page of the session show what survived, is new and is dead, but only of the two that were compared.
#[test]
fn run_when_the_objects_were_followed_should_divide_the_bars_of_the_chosen_snapshots() {
    // Arrange
    let shell = compared(true);
    let [older, newer] = [0, 1].map(|place| shell.state(&format!("/snapshots/{place}/snapshot")));
    let choose = |place: usize| shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(place))]);

    // Act
    shell.run("memory-profiler.show-session", &[]);
    let divided = shell.state("/choice");
    shell.run("memory-profiler.clear-comparison", &[]);
    let cleared = shell.state("/choice");
    choose(0);
    choose(1);
    let chosen_again = shell.state("/choice");

    // Assert
    let piece = |label: &str, bytes: u64| json!({ "label": label, "bytes": bytes });
    let bars = json!([
        { "snapshot": older, "pieces": [piece("Survived", 200_032), piece("Dead", 24)] },
        { "snapshot": newer, "pieces": [piece("Survived", 200_032), piece("New", 1_024)] },
    ]);
    assert_eq!((divided, cleared), (json!({ "bars": bars, "line": null }), Value::Null));
    assert_eq!(chosen_again.pointer("/bars/0/pieces/0/label"), Some(&json!("Objects")));
    assert!(chosen_again.pointer("/line").and_then(Value::as_str).is_some_and(|line| line.contains("Compare the snapshots")), "{chosen_again}");
}

/// Covers MEMPROF-046: without following them the bars show the sizes alone, and the line says why.
#[test]
fn run_when_the_objects_were_not_followed_should_show_the_sizes_and_say_why() {
    // Arrange
    let shell = compared(false);

    // Act
    shell.run("memory-profiler.show-session", &[]);

    // Assert
    let choice = shell.state("/choice");
    assert_eq!(choice.pointer("/bars/1/pieces").and_then(Value::as_array).map(Vec::len), Some(1));
    assert!(choice.pointer("/line").and_then(Value::as_str).is_some_and(|line| line.contains("Follow Objects")), "{choice}");
}

/// Covers MEMPROF-043: new objects open in the newer snapshot and dead ones in the older one, and nothing else can be asked for.
#[test]
fn run_when_new_or_dead_objects_are_opened_should_open_them_where_they_are() {
    // Arrange
    let shell = compared(true);
    let (list, total) = (row_of(&shell, "Order[]"), "total".to_owned());
    let (older, newer) = (shell.state("/snapshots/0/snapshot"), shell.state("/snapshots/1/snapshot"));
    let mut opened = Vec::new();

    // Act
    for (row, set) in [(&list, "new"), (&total, "dead"), (&total, "new")] {
        let outcome = shell.run("memory-profiler.open-compared", &[("row", row), ("set", set)]);
        shell.settle();
        opened.push((outcome, shell.state("/subject/snapshot"), shell.state("/view")));
        shell.run("memory-profiler.show-comparison", &[]);
        shell.settle();
    }
    let refused = [
        shell.run("memory-profiler.open-compared", &[("row", &list), ("set", "dead")]),
        shell.run("memory-profiler.open-compared", &[("row", &list), ("set", "new"), ("side", "before")]),
        shell.run("memory-profiler.open-compared", &[("row", &list), ("set", "old")]),
        shell.run("memory-profiler.open-compared", &[("row", "compared-99"), ("set", "new")]),
        shell.run("memory-profiler.open-compared", &[("row", &list)]),
    ];

    // Assert
    let done = CommandOutcome::Completed;
    // The only dead object is shown as such (MEMPROF-064).
    let expected = [(done.clone(), newer.clone(), json!("objects")), (done.clone(), older, json!("what-holds-it")), (done, newer, json!("types"))];
    assert_eq!(opened, expected);
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
}

/// Covers MEMPROF-043: surviving objects are in both snapshots, so Rustide asks in which to open them.
#[test]
fn run_when_surviving_objects_are_opened_should_ask_in_which_snapshot() {
    for (answer, place) in [("before", Some(0)), ("after", Some(1)), ("cancel", None)] {
        // Arrange
        let shell = compared(true);
        let row = row_of(&shell, "Order[]");

        // Act
        let outcome = shell.run("memory-profiler.open-compared", &[("row", &row), ("set", "surviving")]);
        shell.answer(&outcome, answer);
        shell.settle();

        // Assert
        let Some(place) = place else {
            assert_eq!(shell.state("/view"), "compared-objects", "nothing is opened");
            continue;
        };
        assert_eq!(shell.state("/subject/snapshot"), shell.state(&format!("/snapshots/{place}/snapshot")), "answer: {answer}");
        assert_eq!(shell.column("address"), ["0x3000"], "answer: {answer}");
    }
}

/// Covers MEMPROF-044: with the setting off, as it is at first, the comparison is by type and says why.
#[test]
fn run_when_the_objects_were_not_followed_should_compare_by_type_and_say_why() {
    // Arrange
    let shell = compared(false);

    // Act
    let outcome = shell.run("memory-profiler.open-compared", &[("row", "total"), ("set", "new")]);

    // Assert
    assert_eq!((shell.state("/view"), shell.state("/comparison/isByObject")), (json!("comparison"), json!(false)));
    let reason = shell.state("/comparison/byTypeBecause").as_str().unwrap_or_default().to_owned();
    assert!(reason.contains("Follow Objects"), "{reason}");
    assert_eq!(shell.state("/comparison/survivedBytes"), Value::Null);
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.computer.survival_watch_count(), 0, "nothing is asked of the program");
}

/// Covers MEMPROF-143: an agent without Read Program Output reads nothing of the comparison and opens nothing of it, and with it does both.
#[test]
fn run_when_an_agent_opens_compared_objects_should_need_read_program_output() {
    // Arrange
    let shell = compared(true);
    let arguments = [("row", "total"), ("set", "new")];

    // Act
    let refused = shell.run_as_an_agent(&[], "memory-profiler.open-compared", &arguments);
    let (hidden, view) = (shell.state_for_an_agent(&[], PROFILER), shell.state("/view"));
    let allowed = shell.run_as_an_agent(&[READ_PROGRAM_OUTPUT.name], "memory-profiler.open-compared", &arguments);
    shell.settle();

    // Assert
    assert_ne!(refused, CommandOutcome::Completed);
    assert!(is_withheld(&hidden), "{hidden}");
    assert_eq!((view, allowed, shell.state("/view")), (json!("compared-objects"), CommandOutcome::Completed, json!("types")));
}
