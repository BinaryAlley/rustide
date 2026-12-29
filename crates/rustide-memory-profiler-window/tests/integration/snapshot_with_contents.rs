//! Integration tests for snapshots with the texts and values of a program: the command that takes one, and who may read them
//! (specs/debugger/memory-profiler.md).

use std::fs;

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::fixtures::FakeHeapRuntime;
use rustide_user_interface::{READ_PROGRAM_MEMORY, READ_PROGRAM_OUTPUT, RUN_PROGRAMS};
use rustide_workspace::fixtures::{FakeDump, FakeMemoryProfiler, SolutionOnDisk};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    overview::with_overview,
    profiler_limits_shell::{PROFILER, REFUSED, failure},
    profiler_shell::ProfilerShell,
    profiler_window::{click, draw, open_window, resize, turn_wheel},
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
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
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
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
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
    open_object_of(&shell, "string");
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
    let listed = shell.rows(0, 10);
    let unknown = ["0", "2", "first"].map(|group| shell.run("memory-profiler.open-equal-strings", &[("group", group)]));
    shell.run("memory-profiler.open-event-handlers", &[]);
    shell.settle();
    let held = shell.state("/subject/address");
    shell.run("memory-profiler.open-nearly-empty-arrays", &[]);
    shell.settle();

    // Assert
    assert_eq!(strings, (json!("types"), Some(json!(2))), "the row of all types and the one of the strings: {listed}");
    assert_eq!(
        ["/rows/0/row", "/rows/1/name", "/rows/1/objects"].map(|at| listed.pointer(at)),
        [Some(&json!("total")), Some(&json!("string")), Some(&json!(2))]
    );
    assert!(unknown.iter().all(|outcome| !failure(outcome).is_empty()), "{unknown:?}");
    assert_eq!((held, shell.state("/subject/address")), (json!("0x4000"), json!("0x5000")));
}

/// Covers MEMPROF-008 and MEMPROF-067: the size of each finding and of each of its rows is an element of its own, for its tooltip, and a double-click on the
/// size opens the row like one beside it.
#[test]
fn simulate_click_when_the_size_of_a_finding_is_clicked_should_open_its_row() {
    // Arrange
    let shell = shell_with_findings();
    let mut window = open_window(&shell);
    draw(&mut window);
    let sizes = [
        ("memory-profiler-equal-strings", "memory-profiler-equal-strings-size"),
        ("memory-profiler-equal-strings-0", "memory-profiler-equal-strings-size-0"),
        ("memory-profiler-nearly-empty-arrays", "memory-profiler-nearly-empty-arrays-size"),
        ("memory-profiler-nearly-empty-arrays-0", "memory-profiler-nearly-empty-arrays-size-0"),
        ("memory-profiler-event-handlers", "memory-profiler-event-handlers-size"),
        ("memory-profiler-event-handlers-0", "memory-profiler-event-handlers-size-0"),
    ];
    let places = sizes.map(|(around, size)| (size, window.debug_bounds(around), window.debug_bounds(size)));

    // Act
    click(&mut window, "memory-profiler-nearly-empty-arrays-size-0", MouseButton::Left, 2);
    shell.settle();

    // Assert
    for (size, around, inside) in places {
        assert!(
            around.zip(inside).is_some_and(|(outer, inner)| inner.left() >= outer.left() && inner.right() <= outer.right()),
            "{size}: {inside:?} in {around:?}"
        );
    }
    assert_eq!(shell.state("/subject/address"), "0x5000");
}

/// Covers MEMPROF-067: in a wide window the list of a finding stands beside its sentence, and below it where there is no room for both.
#[test]
fn render_when_the_window_is_narrow_should_put_the_list_of_a_finding_below_its_sentence() {
    // Arrange
    let shell = shell_with_findings();
    let mut window = open_window(&shell);
    let mut places = |width: f32| {
        resize(&mut window, width, 900.0);
        ["memory-profiler-equal-strings-text", "memory-profiler-equal-strings-list"].map(|name| window.debug_bounds(name).unwrap_or_default())
    };

    // Act
    let ([wide_text, wide_list], [text, list]) = (places(1_600.0), places(640.0));

    // Assert
    assert!(wide_list.left() >= wide_text.right() && wide_list.top() == wide_text.top(), "{wide_text:?} {wide_list:?}");
    assert!(list.top() >= text.bottom() && list.left() == text.left(), "{text:?} {list:?}");
}

/// Covers MEMPROF-009 and MEMPROF-067: on a low page the findings keep their heights and scroll with everything else of the overview, up to its end.
#[test]
fn simulate_event_when_the_overview_with_findings_is_too_low_should_scroll_them_with_the_page() {
    // Arrange
    let shell = shell_with_findings();
    let mut window = open_window(&shell);
    let names = ["memory-profiler-equal-strings", "memory-profiler-nearly-empty-arrays", "memory-profiler-event-handlers", "memory-profiler-heap"];
    resize(&mut window, 1_400.0, 300.0);
    let page = window.debug_bounds("memory-profiler-overview").unwrap_or_default();
    let before = names.map(|name| window.debug_bounds(name).unwrap_or_default());

    // Act
    turn_wheel(&mut window, "memory-profiler-overview", -10_000.0);

    // Assert
    let after = names.map(|name| window.debug_bounds(name).unwrap_or_default());
    assert!(before.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "nothing covers another part: {before:?}");
    let [.., heap_before] = before;
    let [.., heap_after] = after;
    assert!(heap_before.bottom() > page.bottom() && heap_after.bottom() <= page.bottom(), "{heap_before:?} {heap_after:?} in {page:?}");
    for ((name, was), is) in names.into_iter().zip(before).zip(after) {
        assert_eq!((is.size.height, was.top() - is.top()), (was.size.height, heap_before.top() - heap_after.top()), "{name}");
    }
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

/// Returns what is on the clipboard.
fn clipboard(shell: &ProfilerShell) -> String {
    shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
}

/// Covers MEMPROF-081 and MEMPROF-144: the fields of an object stand above what it refers to and are copied as they are, which no agent finds in the history
/// of the clipboard.
#[test]
fn copy_value_when_an_object_has_fields_should_copy_the_value_and_keep_it_from_agents() {
    // Arrange
    let shell = shell_with_dump();
    shell.run(TAKE, &[]);
    shell.settle();
    open_object_of(&shell, "Order");
    shell.run("memory-profiler.show-refers-to", &[]);
    shell.settle();
    let mut window = open_window(&shell);
    draw(&mut window);

    // Act
    let are_drawn = ["memory-profiler-value-0", "memory-profiler-value-1"].map(|name| window.debug_bounds(name).is_some());
    click(&mut window, "memory-profiler.copy-value-value-1", MouseButton::Left, 1);
    let number = clipboard(&shell);
    shell.run("memory-profiler.copy-value", &[("row", "value-0")]);
    let text = clipboard(&shell);
    let unknown = [&[("row", "value-2")][..], &[("row", "0")], &[]].map(|arguments| shell.run("memory-profiler.copy-value", arguments));
    let states = shell.states_for_an_agent(&shell.all_but(&[READ_PROGRAM_MEMORY.name]));

    // Assert
    assert_eq!(are_drawn, [true, true]);
    assert_eq!((number, text.as_str()), (FakeDump::COUNT.to_string(), FakeDump::SECRET));
    assert!(unknown.iter().all(|outcome| !failure(outcome).is_empty()), "{unknown:?}");
    let telling: Vec<&str> = states.iter().filter(|(_, state)| state.to_string().contains(FakeDump::SECRET)).map(|(id, _)| *id).collect();
    assert_eq!(telling, Vec::<&str>::new());
}

/// Covers MEMPROF-081: the simple elements of an array stand there too, and each can be copied.
#[test]
fn copy_value_when_the_object_is_an_array_should_copy_an_element() {
    // Arrange
    let shell = shell_with_findings();
    shell.run("memory-profiler.open-nearly-empty-arrays", &[]);
    shell.settle();
    shell.run("memory-profiler.show-refers-to", &[]);
    shell.settle();
    let mut window = open_window(&shell);
    draw(&mut window);

    // Act
    let copied = shell.run("memory-profiler.copy-value", &[("row", "value-999")]);
    let behind = shell.run("memory-profiler.copy-value", &[("row", "value-1000")]);

    // Assert
    assert_eq!((copied, clipboard(&shell).as_str()), (CommandOutcome::Completed, "0"));
    assert!(!failure(&behind).is_empty(), "{behind:?}");
    // Only the rows in sight are drawn.
    assert!(window.debug_bounds("memory-profiler-value-0").is_some() && window.debug_bounds("memory-profiler-value-999").is_none());
}

/// Covers MEMPROF-084: of a long text the first 1,000 characters are shown, and more when the user asks for them; all of it is copied.
#[test]
fn show_more_text_when_a_text_is_long_should_show_more_until_all_is_shown() {
    // Arrange
    let shell = shell_with(FakeDump::with_long_text());
    shell.run(TAKE, &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell.run("memory-profiler.open-not-held", &[]);
    shell.settle();
    shell.run("memory-profiler.show-refers-to", &[]);
    shell.settle();
    let mut window = open_window(&shell);
    draw(&mut window);

    // Act
    let first = shell.whole_state(VALUES)["shownCharacters"].clone();
    click(&mut window, "memory-profiler.show-more-text-link", MouseButton::Left, 1);
    let then = shell.whole_state(VALUES)["shownCharacters"].clone();
    let refused = shell.run("memory-profiler.show-more-text", &[]);
    click(&mut window, "memory-profiler.copy-value-text", MouseButton::Left, 1);

    // Assert
    assert_eq!((first, then), (json!(1_000), json!(FakeDump::LONG_LENGTH)));
    assert!(!matches!(refused, CommandOutcome::Completed), "{refused:?}");
    assert!(window.debug_bounds("memory-profiler-value-text").is_some());
    assert_eq!(clipboard(&shell).len(), FakeDump::LONG_LENGTH);
}

/// Covers MEMPROF-081 and MEMPROF-144: without contents there are no values to copy, and an agent that may not read them copies none.
#[test]
fn copy_value_when_there_are_none_or_an_agent_may_not_read_them_should_leave_the_clipboard() {
    // Arrange
    let without_contents = with_overview();
    let shell = shell_with_dump();
    shell.run(TAKE, &[]);
    shell.settle();
    open_object_of(&shell, "Order");
    let permissions = shell.all_but(&[READ_PROGRAM_MEMORY.name]);

    // Act
    let missing = without_contents.run("memory-profiler.copy-value", &[("row", "value-0")]);
    let refused = [("memory-profiler.copy-value", &[("row", "value-0")][..]), ("memory-profiler.show-more-text", &[])]
        .map(|(command, arguments)| shell.run_as_an_agent(&permissions, command, arguments));

    // Assert
    assert!(!matches!(missing, CommandOutcome::Completed), "{missing:?}");
    assert!(refused.iter().all(|outcome| failure(outcome).contains(READ_PROGRAM_MEMORY.name)), "{refused:?}");
    assert_eq!(clipboard(&shell), "");
}

/// Returns a shell with the objects of the snapshot of [`FakeDump::with_findings`].
fn shell_with_objects() -> ProfilerShell {
    let shell = shell_with_findings();
    shell.run("memory-profiler.show-objects", &[]);
    shell.settle();
    shell
}

/// Filters the table of `shell` by `text`, and returns the addresses of its rows.
fn filtered(shell: &ProfilerShell, text: &str) -> Vec<Value> {
    shell.run("memory-profiler.filter", &[("text", text)]);
    shell.settle();
    let mut addresses = shell.column("address");
    addresses.sort_by_key(Value::to_string);
    addresses
}

/// Covers MEMPROF-062 and MEMPROF-084: a string is found by a part of its text, and has the beginning of it in its row.
#[test]
fn filter_when_a_string_has_the_text_should_find_it() {
    // Arrange
    let shell = shell_with_objects();
    let mut window = open_window(&shell);

    // Act
    let found = ["EHEI", "ge*m", "no such text"].map(|text| filtered(&shell, text));
    let named = filtered(&shell, "Window");
    let text = filtered(&shell, FakeDump::SECRET);
    draw(&mut window);

    // Assert
    let strings = vec![json!("0x2000"), json!("0x2100")];
    assert_eq!(found, [strings.clone(), strings.clone(), Vec::new()]);
    assert_eq!((named, text), (vec![json!("0x4000")], strings));
    assert_eq!(shell.column("text"), vec![json!(format!("\"{}\"", FakeDump::SECRET)); 2]);
    assert!(window.debug_bounds("memory-profiler.use-regular-expressions-button").is_some());
}

/// Covers MEMPROF-062: the text can be a regular expression, which has to match names and addresses too; a wrong one says why.
#[test]
fn use_regular_expressions_when_it_is_on_should_go_by_the_expression() {
    // Arrange
    let shell = shell_with_objects();

    // Act
    let toggled = shell.run("memory-profiler.use-regular-expressions", &[]);
    let found = ["^g.h.+m$", "^0x[45]000$", "^Wind"].map(|text| filtered(&shell, text));
    let wrong = filtered(&shell, "(");
    let message = shell.state("/table/message");
    let was_on = shell.state("/table/isExpression");
    shell.run("memory-profiler.use-regular-expressions", &[]);
    shell.settle();

    // Assert
    assert_eq!((toggled, was_on), (CommandOutcome::Completed, json!(true)));
    assert_eq!(found, [vec![json!("0x2000"), json!("0x2100")], vec![json!("0x4000"), json!("0x5000")], vec![json!("0x4000")]]);
    assert!(wrong.is_empty() && message.as_str().is_some_and(|text| !text.is_empty()), "{message}");
    assert_eq!((shell.state("/table/filter"), shell.state("/table/isExpression")), (json!("("), json!(false)));
}

/// Covers MEMPROF-062: in the tree of what an object refers to, a string is found by its text, and other tables have no expressions.
#[test]
fn filter_when_an_object_refers_to_a_string_should_find_it_by_its_text() {
    // Arrange
    let shell = shell_with_findings();
    let refused = shell.run("memory-profiler.use-regular-expressions", &[]);
    shell.run("memory-profiler.open-event-handlers", &[]);
    shell.settle();
    shell.run("memory-profiler.show-refers-to", &[]);
    shell.settle();

    // Act
    let (found, missing) = (filtered(&shell, "heim"), filtered(&shell, "heimlich"));

    // Assert
    assert!(!matches!(refused, CommandOutcome::Completed), "{refused:?}");
    assert_eq!((found, missing), (vec![json!("0x2000")], Vec::new()));
}

/// Covers MEMPROF-144: what a person has filtered by texts is told to no agent that may not read these: neither the rows, nor how many, nor by a command.
#[test]
fn rows_when_a_person_filtered_by_a_text_should_be_withheld_from_an_agent() {
    // Arrange
    let shell = shell_with_objects();
    let permissions = shell.all_but(&[READ_PROGRAM_MEMORY.name]);
    let unfiltered = shell.rows_for_an_agent(&permissions, 0, 100);
    let ask = |text: &str| {
        filtered(&shell, text);
        let commands = ["memory-profiler.select-row", "memory-profiler.open-object", "memory-profiler.open-retained", "memory-profiler.go-to-source"];
        let answers = commands.map(|command| failure(&shell.run_as_an_agent(&permissions, command, &[("row", "object-0")])).to_owned());
        let message = shell.state_for_an_agent(&permissions, PROFILER)["table"]["message"].clone();
        (shell.rows_for_an_agent(&permissions, 0, 100), message, answers)
    };

    // Act
    let (found, missing) = (ask("geh"), ask("geg"));

    // Assert
    assert_eq!((&unfiltered["rowCount"], unfiltered.to_string().contains(FakeDump::SECRET)), (&json!(5), false));
    assert!(unfiltered["texts"]["withheld"].as_str().is_some_and(|words| words.contains(READ_PROGRAM_MEMORY.name)), "{unfiltered}");
    assert_eq!(found, missing);
    let (rows, message, answers) = found;
    assert!(rows["withheld"].is_string() && rows.get("rowCount").is_none(), "{rows}");
    assert!(message.as_str().is_some_and(|words| words.contains(READ_PROGRAM_MEMORY.name)), "{message}");
    assert!(answers.iter().all(|answer| answer.contains(READ_PROGRAM_MEMORY.name)), "{answers:?}");
}

/// Covers MEMPROF-062 and MEMPROF-144: the filter of an agent that may not read texts goes by names and addresses only, so that it gets its rows, and a
/// person is told that the texts were left out.
#[test]
fn filter_when_an_agent_may_not_read_texts_should_leave_them_out() {
    // Arrange
    let shell = shell_with_objects();
    let permissions = shell.all_but(&[READ_PROGRAM_MEMORY.name]);
    let allowed = [READ_PROGRAM_OUTPUT.name, READ_PROGRAM_MEMORY.name];
    let count_for = |given: &[&'static str], text: &str| {
        shell.run_as_an_agent(given, "memory-profiler.filter", &[("text", text)]);
        shell.settle();
        shell.rows_for_an_agent(given, 0, 100)["rowCount"].clone()
    };

    // Act
    let counts = [count_for(&permissions, "geheim"), count_for(&permissions, "Window"), count_for(&allowed, "geheim")];
    count_for(&permissions, "geheim");
    let message = shell.state("/table/message");

    // Assert
    assert_eq!(counts, [json!(0), json!(1), json!(2)]);
    assert!(message.as_str().is_some_and(|words| words.contains("agent")), "{message}");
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
    let mut solution = SolutionOnDisk::new();
    solution.add_project("Shop", &["Shop/Order.cs"]);
    // Agents may write into the folder of the open solution.
    let path = solution.solution_folder().join("orders.rtsnapshot");
    let shell = shell_with_dump();
    shell.open_solution(&solution);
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
    assert!(failure(&refused).contains(READ_PROGRAM_MEMORY.name) && !was_written, "{}", failure(&refused));
}
