//! Integration tests for the allocations of a session, as the commands and the state have them (MEMPROF-090 to MEMPROF-099).

use std::time::Duration;

use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::{
    AllocatedType, AllocationEvent, AllocationSample, HeapPart, ObjectAddress, RuntimeMethodId, RuntimeModuleId, RuntimeTypeId, SurvivalEvent,
    SurvivedCollection, SurvivedStretch, ToldAllocations, ToldGeneration, ToldMethod, ToldMethods, ToldModule,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, RUN_PROGRAMS, Setting, SettingsRegistry, StatePart, StateRegistry};
use rustide_workspace::fixtures::FakeMemoryProfiler;
use serde_json::{Value, json};

use crate::{
    profiler_limits_shell::{ALLOCATIONS, is_withheld},
    profiler_shell::{ProfilerShell, profiling},
};

/// The first address of the method with which the thread starts.
const START: u64 = 0x1000;

/// The first address of a method that it calls.
const MIDDLE: u64 = 0x2000;

/// The first address of a method that both of them call.
const INNER: u64 = 0x3000;

/// The method with the number `number`, which is `type_name`.`name` in the assembly with the number `module`.
fn method((number, module): (u64, u64), start: u64, type_name: &str, name: &str) -> ToldMethod {
    ToldMethod {
        id: RuntimeMethodId::new(number),
        module_id: RuntimeModuleId::new(module),
        start,
        length: 0x100,
        type_name: type_name.to_owned(),
        name: name.to_owned(),
        signature: String::new(),
    }
}

/// Returns what the runtime tells of the methods.
fn methods() -> AllocationEvent {
    let module = |id, name: &str| ToldModule { id: RuntimeModuleId::new(id), name: name.to_owned() };
    AllocationEvent::MethodsTold(ToldMethods {
        methods: vec![
            method((1, 1), START, "Shop.Program", "Main"),
            method((2, 1), MIDDLE, "Shop.Orders.Cart", "Fill"),
            method((3, 2), INNER, "Store.Reader", "Read"),
        ],
        modules: vec![module(1, "Shop"), module(2, "Store")],
    })
}

/// Returns what the runtime tells of allocations: each with its time in milliseconds, its type, its calls with the innermost first and its bytes. The number of
/// a type is that of the small heap.
fn allocated(samples: &[(u64, u64, &[u64], u64)]) -> AllocationEvent {
    let named = |(id, name): (u64, &str)| AllocatedType { id: RuntimeTypeId::new(id), name: name.to_owned() };
    let sample = |(place, (time, type_id, _, bytes)): (usize, &(u64, u64, &[u64], u64))| AllocationSample {
        time: Duration::from_millis(*time),
        type_id: RuntimeTypeId::new(*type_id),
        thread_id: 7,
        stack: Some(place),
        bytes: *bytes,
    };
    AllocationEvent::Allocated(ToldAllocations {
        types: [(0x11, "Shop.OrderAction"), (0x12, "Shop.Order[]")].map(named).to_vec(),
        stacks: samples.iter().map(|(_, _, calls, _)| calls.to_vec()).collect(),
        samples: samples.iter().enumerate().map(sample).collect(),
        lost_count: 0,
    })
}

/// Returns a shell with a session that records, and in which the program has allocated 1,000 bytes of arrays and 60 bytes of delegates by the inner method and
/// 300 bytes of arrays by the middle one.
fn recorded() -> ProfilerShell {
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.record-allocations", &[]);
    let calls: &[u64] = &[INNER, MIDDLE, START];
    shell
        .computer
        .tell_allocations(vec![allocated(&[(0, 0x12, calls, 1_000), (0, 0x11, &[INNER, START], 60), (5_000, 0x12, &[MIDDLE, START], 300)]), methods()]);
    shell.context.run_until_parked();
    shell
}

/// Returns what stands at `pointer` in the state of the allocations with its first hundred rows.
fn state(shell: &ProfilerShell, pointer: &str) -> Value {
    let part = StatePart::new(Some(0), Some(100));
    let state = shell.context.read(|app| StateRegistry::read_part(app, ALLOCATIONS, part)).unwrap_or_default();
    state.pointer(pointer).cloned().unwrap_or_default()
}

/// Runs the command `id` with `pairs`, which has to work, and waits for the answer.
fn ask(shell: &ProfilerShell, id: &'static str, pairs: &[(&str, &str)]) {
    let outcome = shell.run(id, pairs);
    assert_eq!(outcome, CommandOutcome::Completed, "{id} {pairs:?}");
    shell.wait_until(|waiting| state(waiting, "/question/state") != "working");
}

/// Asks for everything in a time that is longer than any test.
fn ask_for_everything(shell: &ProfilerShell) {
    ask(shell, "memory-profiler.show-allocations", &[("start", "0"), ("end", "100000000")]);
}

/// Returns the names and the bytes of the rows.
fn rows(shell: &ProfilerShell) -> Vec<(String, u64)> {
    let listed = state(shell, "/rows").as_array().cloned().unwrap_or_default();
    let text = |row: &Value| row.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    listed.iter().map(|row| (text(row), row.get("bytes").and_then(Value::as_u64).unwrap_or_default())).collect()
}

/// Returns the row of what is called `name`, as the commands take it.
fn row_of(shell: &ProfilerShell, name: &str) -> String {
    let listed = state(shell, "/rows").as_array().cloned().unwrap_or_default();
    let found = listed.iter().find(|row| row.get("name").is_some_and(|shown| shown == name));
    found.and_then(|row| row.get("row")?.as_str().map(str::to_owned)).unwrap_or_default()
}

/// Returns `pairs` with names that are owned.
fn owned<const COUNT: usize>(pairs: [(&str, u64); COUNT]) -> Vec<(String, u64)> {
    pairs.into_iter().map(|(name, bytes)| (name.to_owned(), bytes)).collect()
}

/// Covers MEMPROF-097, MEMPROF-140 and MEMPROF-141: recording begins and ends by commands, and the state says how it goes and why something is not possible.
#[test]
fn run_when_allocations_are_recorded_should_tell_how_that_goes() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    let at_first = ["/recording/isRecording", "/start/isEnabled", "/stop/isEnabled", "/question"].map(|pointer| state(&shell, pointer));
    let stopped_too_early = shell.run("memory-profiler.stop-recording-allocations", &[]);

    // Act
    let begun = shell.run("memory-profiler.record-allocations", &[]);
    shell.computer.tell_allocations(vec![allocated(&[(0, 0x12, &[INNER], 10)])]);
    let going_on = ["/recording/isRecording", "/recording/samples", "/start/isEnabled", "/recording/stretches/0/end"].map(|pointer| state(&shell, pointer));
    let begun_twice = shell.run("memory-profiler.record-allocations", &[]);
    let ended = shell.run("memory-profiler.stop-recording-allocations", &[]);

    // Assert
    assert_eq!(at_first, [json!(false), json!(true), json!(false), Value::Null]);
    assert_eq!((begun, ended), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(going_on, [json!(true), json!(1), json!(false), Value::Null]);
    assert!([stopped_too_early, begun_twice].iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })));
    assert!(state(&shell, "/recording/stretches/0/end").is_u64() && !shell.computer.is_watching_allocations());
}

/// Covers MEMPROF-097: with the setting a session records from its beginning on.
#[test]
fn run_when_the_setting_is_on_should_record_from_the_beginning_of_the_session() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    computer.add_program(30, "Shop", FakeHeapRuntime::telling(&[]));
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    let setting = Setting { name: "memory-profiler.record-allocations", default: false, description: "" };
    shell.context.update(|app| SettingsRegistry::set(app, &setting, true));
    shell.open_with_programs(1);

    // Act
    shell.run("memory-profiler.attach", &[("process", "30")]);

    // Assert
    assert_eq!((state(&shell, "/recording/isRecording"), shell.computer.is_watching_allocations()), (json!(true), true));
}

/// Covers MEMPROF-090, MEMPROF-091 and MEMPROF-099: types and methods of a stretch of time, those of one of them, and that few samples are rough.
#[test]
fn run_when_types_and_methods_are_asked_for_should_list_the_largest_first() {
    // Arrange
    let shell = recorded();

    // Act
    ask_for_everything(&shell);
    let (types, total) = (rows(&shell), state(&shell, "/question/total"));
    let array = row_of(&shell, "Shop.Order[]");
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "methods")]);
    let methods = rows(&shell);
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "methods"), ("of", &array)]);
    let (of_array, about) = (rows(&shell), state(&shell, "/question/of/name"));
    ask(&shell, "memory-profiler.show-allocations", &[("start", "1000"), ("end", "100000000")]);
    let later = rows(&shell);

    // Assert
    assert_eq!(types, owned([("Shop.Order[]", 1_300), ("Shop.OrderAction", 60)]));
    assert_eq!(total, json!({ "bytes": 1_360, "samples": 3, "isRough": true }));
    assert_eq!(methods, owned([("Store.Reader.Read", 1_060), ("Shop.Orders.Cart.Fill", 300)]));
    assert_eq!((of_array, about), (owned([("Store.Reader.Read", 1_000), ("Shop.Orders.Cart.Fill", 300)]), json!("Shop.Order[]")));
    assert_eq!(later, owned([("Shop.Order[]", 300)]));
}

/// Covers MEMPROF-092 and MEMPROF-099: the calls from each thread downwards with total and own bytes, the types at a call, and the callers from below.
#[test]
fn run_when_calls_are_asked_for_should_tell_them_as_trees() {
    // Arrange
    let shell = recorded();
    ask_for_everything(&shell);

    // Act
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "calls")]);
    let (calls, all) = (rows(&shell), state(&shell, "/rows"));
    let filling = row_of(&shell, "Shop.Orders.Cart.Fill");
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "types"), ("of", &filling)]);
    let types_there = rows(&shell);
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "merged-calls")]);
    let merged = rows(&shell);
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "callers")]);
    let callers = rows(&shell);

    // Assert
    let expected =
        [("Thread 7", 1_360), ("Shop.Program.Main", 1_360), ("Shop.Orders.Cart.Fill", 1_300), ("Store.Reader.Read", 60), ("Store.Reader.Read", 1_000)];
    assert_eq!(calls, owned(expected));
    let of_filling = ["/2/own/bytes", "/2/firstBelow", "/2/countBelow", "/0/thread"].map(|pointer| all.pointer(pointer).cloned().unwrap_or_default());
    assert_eq!(of_filling, [300, 4, 1, 7].map(|number| json!(number)));
    assert_eq!(types_there, owned([("Shop.Order[]", 300)]), "only what the call has allocated itself");
    assert_eq!(merged.first(), Some(&("Shop.Program.Main".to_owned(), 1_360)));
    assert_eq!(callers.first(), Some(&("Store.Reader.Read".to_owned(), 1_060)));
}

/// Covers MEMPROF-092 and MEMPROF-099: a part that is taken out stays in the list, marked, counts in nothing else, and comes back.
#[test]
fn run_when_a_part_is_taken_out_should_leave_it_out_of_the_numbers() {
    // Arrange
    let shell = recorded();
    ask_for_everything(&shell);
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "parts"), ("kind", "assembly")]);
    let store = row_of(&shell, "Store");

    // Act
    ask(&shell, "memory-profiler.toggle-allocation-part", &[("row", &store)]);
    let (parts, marks) = (rows(&shell), [0, 1].map(|row| state(&shell, &format!("/rows/{row}/isTakenOut"))));
    let total = state(&shell, "/question/total/bytes");
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "methods")]);
    let (methods, taken_out) = (rows(&shell), state(&shell, "/question/takenOut"));
    ask(&shell, "memory-profiler.toggle-allocation-part", &[("row", &store)]);

    // Assert
    assert_eq!((parts, marks), (owned([("Store", 1_060), ("Shop", 300)]), [json!(true), json!(false)]));
    assert_eq!((total, methods), (json!(300), owned([("Shop.Orders.Cart.Fill", 300)])));
    assert_eq!(taken_out, json!([{ "row": store, "name": "Store" }]));
    assert_eq!(rows(&shell).len(), 2);
}

/// Covers MEMPROF-097: a question about a time in which nothing was recorded says so.
#[test]
fn run_when_nothing_was_recorded_should_say_so() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());

    // Act
    ask_for_everything(&shell);

    // Assert
    assert_eq!((state(&shell, "/question/recorded"), state(&shell, "/rowCount")), (json!("nothing"), json!(0)));
    assert!(state(&shell, "/question/message").is_string());
}

/// Covers MEMPROF-140 and MEMPROF-124: what makes no sense is refused, and the answer stays.
#[test]
fn run_when_the_arguments_make_no_sense_should_be_refused() {
    // Arrange
    let shell = recorded();
    let before_any = shell.run("memory-profiler.show-allocations-by", &[("view", "types")]);
    ask_for_everything(&shell);
    let before = state(&shell, "");

    // Act
    let show = |pairs: &[(&str, &str)]| shell.run("memory-profiler.show-allocations", pairs);
    let by = |pairs: &[(&str, &str)]| shell.run("memory-profiler.show-allocations-by", pairs);
    let toggle = |pairs: &[(&str, &str)]| shell.run("memory-profiler.toggle-allocation-part", pairs);
    let outcomes = [
        before_any,
        show(&[]),
        show(&[("start", "5")]),
        show(&[("start", "5"), ("end", "5")]),
        show(&[("start", "0"), ("end", "5"), ("snapshot", "1")]),
        show(&[("snapshot", "424242")]),
        show(&[("before", "1")]),
        show(&[("before", "1"), ("after", "1")]),
        by(&[]),
        by(&[("view", "everything")]),
        by(&[("view", "types"), ("of", "type-424242")]),
        by(&[("view", "types"), ("of", "Shop.Order[]")]),
        by(&[("view", "types"), ("kind", "assembly")]),
        by(&[("view", "parts"), ("kind", "method")]),
        by(&[("view", "parts"), ("of", "type-0")]),
        by(&[("view", "collected")]),
        toggle(&[]),
        toggle(&[("row", "type-0")]),
        toggle(&[("row", "part-assembly-424242")]),
    ];

    // Assert
    let accepted: Vec<usize> = (0..).zip(&outcomes).filter(|(_, outcome)| !matches!(outcome, CommandOutcome::Failed { .. })).map(|(place, _)| place).collect();
    assert!(accepted.is_empty(), "{accepted:?} {outcomes:?}");
    assert_eq!(state(&shell, ""), before);
}

/// Covers MEMPROF-140: closing ends the question, and what was recorded stays.
#[test]
fn run_when_the_allocations_are_closed_should_keep_the_record() {
    // Arrange
    let shell = recorded();
    shell.run("memory-profiler.show-allocations", &[("start", "0"), ("end", "10")]);

    // Act
    let closed = shell.run("memory-profiler.close-allocations", &[]);
    let after = (state(&shell, "/question"), state(&shell, "/recording/samples"));
    let closed_twice = shell.run("memory-profiler.close-allocations", &[]);

    // Assert
    assert_eq!((closed, after), (CommandOutcome::Completed, (Value::Null, json!(3))));
    assert!(matches!(closed_twice, CommandOutcome::Failed { .. }));
}

/// Covers MEMPROF-090 and MEMPROF-095: between two compared snapshots it is told what was collected of what was allocated, which needs followed objects.
#[test]
fn run_when_two_snapshots_are_compared_should_tell_what_was_collected() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    let setting = Setting { name: "memory-profiler.follow-objects", default: false, description: "" };
    shell.context.update(|app| SettingsRegistry::set(app, &setting, true));
    let address = ObjectAddress::new;
    let heap = ToldGeneration { part: HeapPart::Generation2, start: address(0x1000), length: 0x80_000 };
    let stays = |start, length| SurvivedStretch { from: address(start), to: address(start), length };
    for _ in 0..2 {
        let steps = FakeHeapStep::small_heap_with(&[FakeHeapStep::stretch(HeapPart::Generation2, 0x1000, 0x80_000)], FakeHeapStep::is_collection_end);
        shell.computer.add_program(30, "Shop", FakeHeapRuntime::telling(&steps));
        shell.computer.tell_survival_at_next_snapshot(vec![SurvivalEvent::Collected(SurvivedCollection {
            number: FakeHeapStep::COLLECTION,
            collected: vec![heap],
            // The delegate dies, and another one comes to its place.
            survivors: vec![stays(0x2000, 32), stays(0x3000, 200_000)],
        })]);
        shell.run("memory-profiler.take-snapshot", &[]);
        shell.settle();
    }
    let [before, after] = [0, 1].map(|place| shell.snapshot_id(place));
    ask(&shell, "memory-profiler.show-allocations", &[("before", &before), ("after", &after)]);
    let not_compared = shell.run("memory-profiler.show-allocations-by", &[("view", "collected")]);
    for id in [&before, &after] {
        shell.run("memory-profiler.choose-snapshot", &[("snapshot", id)]);
    }
    shell.run("memory-profiler.compare", &[]);
    shell.settle();

    // Act
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "collected")]);

    // Assert
    assert!(matches!(not_compared, CommandOutcome::Failed { .. }));
    assert_eq!((state(&shell, "/question/view"), state(&shell, "/question/state")), (json!("collected"), json!("finished")));
    let asked = ["before", "after"].map(|side| state(&shell, &format!("/question/{side}")).to_string());
    assert_eq!((asked, state(&shell, "/question/recorded")), ([before, after], json!("nothing")));
}

/// Covers MEMPROF-141, MEMPROF-143 and MEMPROF-147: an agent without Read Program Output reads nothing of the allocations and cannot ask, and one without Run
/// Programs cannot record.
#[test]
fn run_when_an_agent_has_no_permission_should_tell_and_do_nothing() {
    // Arrange
    let shell = recorded();
    ask_for_everything(&shell);

    // Act
    let withheld = shell.state_for_an_agent(&[RUN_PROGRAMS.name], ALLOCATIONS);
    let told = shell.state_for_an_agent(&[READ_PROGRAM_OUTPUT.name], ALLOCATIONS);
    let refused = [
        shell.run_as_an_agent(&[RUN_PROGRAMS.name], "memory-profiler.show-allocations-by", &[("view", "methods")]),
        shell.run_as_an_agent(&[READ_PROGRAM_OUTPUT.name], "memory-profiler.stop-recording-allocations", &[]),
    ];

    // Assert
    assert!(is_withheld(&withheld), "{withheld}");
    assert_eq!(told.pointer("/rows/0/name"), Some(&json!("Shop.Order[]")));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!((state(&shell, "/question/view"), state(&shell, "/recording/isRecording")), (json!("types"), json!(true)));
}
