//! Tests for what an agent may do with the Memory Profiler, and what it learns of the programs and their memory (specs/debugger/memory-profiler.md,
//! MEMPROF-142, MEMPROF-143, MEMPROF-145, MEMPROF-147 and MEMPROF-148; MCPOPTIONS-040 to MCPOPTIONS-043; ADR 0006), written from the specification by a session
//! that knows no implementation.

use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::fixtures::FakeHeapStep;
use rustide_user_interface::{DELETE_FILES, READ_PROGRAM_OUTPUT, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    profiler_limits_shell::{
        Arguments, PROFILER, READING, REFUSED, ROWS, RUNNING, SECRET_PROCESS, beginning_of, computer_with, difference, failure, heap_named, is_withheld,
        secret_program, tells_a_secret,
    },
    profiler_shell::{ProfilerShell, profiling},
};

/// The characters of [`disguised`] that no name may show.
const DISGUISING: [char; 5] = ['\n', '\r', '\u{1B}', '\u{202E}', '\u{2067}'];

/// Returns `name` with [`DISGUISING`] in it.
fn disguised(name: &str) -> String {
    format!("{name}{}end", DISGUISING.iter().collect::<String>())
}

/// Walks a person through the document of a program with the number `process`: the list, attaching, a snapshot, its types and objects, what holds one of them,
/// a name, a second snapshot, the comparison, and the questions before deleting and closing. Calls `look` with the name of each step after it.
fn walk(shell: &ProfilerShell, process: &str, mut look: impl FnMut(&str)) {
    let mut step = |name: &'static str, id: &'static str, pairs: Arguments<'_>| {
        let outcome = shell.run(id, pairs);
        shell.settle();
        assert!(!matches!(outcome, CommandOutcome::Failed { .. } | CommandOutcome::Unknown), "{name}: {outcome:?} {}", failure(&outcome));
        look(name);
    };
    shell.open_with_programs(1);
    step("the list", "memory-profiler.select-row", &[("row", &format!("program-{process}"))]);
    step("a searched list", "memory-profiler.filter", &[("text", process)]);
    step("attached", "memory-profiler.attach", &[("process", process)]);
    step("a snapshot", "memory-profiler.take-snapshot", &[]);
    let first = shell.snapshot_id(0);
    step("its overview", "memory-profiler.open-snapshot", &[("snapshot", &first)]);
    step("its generations", "memory-profiler.show-generations", &[]);
    step("its types", "memory-profiler.show-types", &[]);
    step("grouped types", "memory-profiler.group-types", &[("grouping", "namespace")]);
    step("a plain list", "memory-profiler.group-types", &[("grouping", "plain-list")]);
    step("searched types", "memory-profiler.filter", &[("text", "numb")]);
    step("all types", "memory-profiler.filter", &[("text", "")]);
    step("a selected type", "memory-profiler.select-row", &[("row", "type-2")]);
    step("its objects", "memory-profiler.open-type", &[]);
    let row = shell.column("row").first().and_then(Value::as_str).unwrap_or_default().to_owned();
    step("what holds an object", "memory-profiler.open-object", &[("row", &row)]);
    shell.wait_until(|waiting| waiting.state("/holding/state") == "found");
    step("a selected box", "memory-profiler.select-row", &[("row", "shared-0")]);
    step("what it refers to", "memory-profiler.show-refers-to", &[]);
    step("what refers to it", "memory-profiler.show-referred-to-by", &[]);
    step("its paths", "memory-profiler.show-paths", &[]);
    step("its merged paths", "memory-profiler.show-merged-paths", &[]);
    step("what it retains", "memory-profiler.open-retained", &[]);
    step("a renamed snapshot", "memory-profiler.rename-snapshot", &[("snapshot", &first), ("name", "Dunnart")]);
    step("a second snapshot", "memory-profiler.take-snapshot", &[]);
    let second = shell.snapshot_id(1);
    step("one chosen", "memory-profiler.choose-snapshot", &[("snapshot", &first)]);
    step("both chosen", "memory-profiler.choose-snapshot", &[("snapshot", &second)]);
    step("the comparison", "memory-profiler.compare", &[]);
    step("the question before deleting", "memory-profiler.delete-snapshot", &[("snapshot", &first)]);
    step("the canceled question", "window.answer-question", &[("question", &shell.question_number()), ("answer", "cancel")]);
    step("the question before closing", "window.close-document", &[]);
}

/// Covers MEMPROF-143 with MEMPROF-038, MEMPROF-100 and ADR 0006, point 6: a person works with the Memory Profiler in every way there is. After each step both
/// of its states are withheld as a whole from an agent without Read Program Output, also with every other permission, and no other state, such as the tabs, the
/// question or the status bar, tells a name, a number or a size.
#[test]
fn states_when_a_person_works_with_the_memory_profiler_should_tell_an_agent_nothing_of_it() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    let others = shell.all_but(&[READ_PROGRAM_OUTPUT.name]);
    let mut told: Vec<String> = [&[][..], &others].into_iter().flat_map(|permissions| shell.what_tells(permissions)).collect();
    let mut seen_by_the_person = Vec::new();

    // Act
    walk(&shell, SECRET_PROCESS, |step| {
        seen_by_the_person.push(tells_a_secret(&format!("{}{}", shell.whole_state(PROFILER), shell.rows(0, 100))));
        for permissions in [&[][..], &others] {
            told.extend(shell.what_tells(permissions).into_iter().map(|place| format!("{step}: {place}")));
        }
    });

    // Assert
    assert!(seen_by_the_person.iter().all(|is_seen| *is_seen), "the person does not see the program: {seen_by_the_person:?}");
    assert!(told.is_empty(), "{} places tell an agent something:\n{}", told.len(), told.join("\n"));
}

/// Covers MEMPROF-143 with MEMPROF-147: two programs with other names, types, sizes and numbers of objects. At every step an agent without Read Program Output
/// reads the same of both in all states, and sees the same commands as enabled.
#[test]
fn states_when_another_program_is_looked_at_should_be_the_same_for_an_agent() {
    // Arrange
    let other = heap_named(["Shop.A", "Shop.B", "Shop.C[]", "Shop.D"], "s_a", 0x60_000, 64);
    let programs = [(secret_program(), SECRET_PROCESS), (computer_with(30, "Shop", &other), "30")];
    let ids: Vec<&'static str> = READING.iter().chain(&RUNNING).map(|(id, _)| *id).collect();

    // Act
    let [first, second] = programs.map(|(computer, process)| {
        let shell = ProfilerShell::new(computer).expect("the shell starts");
        let others = shell.all_but(&[READ_PROGRAM_OUTPUT.name]);
        let mut reads = Vec::new();
        walk(&shell, process, |step| {
            reads.push((step.to_owned(), shell.states_for_an_agent(&others), shell.enablement_for_an_agent(&ids)));
        });
        reads
    });

    // Assert
    let mut differing = Vec::new();
    for ((step, states, enabled), (_, other_states, other_enabled)) in first.iter().zip(&second) {
        let pairs = states.iter().zip(other_states).filter(|(one, two)| one != two);
        differing.extend(pairs.map(|((id, one), (_, two))| format!("{step}: {id}: {}", difference(one, two))));
        if enabled != other_enabled {
            differing.push(format!("{step}: what is enabled"));
        }
    }
    assert_eq!(first.len(), second.len());
    assert!(differing.is_empty(), "{} differences for an agent:\n{}", differing.len(), differing.join("\n"));
}

/// Covers MEMPROF-143 with LONGSTATE-012: whichever part of the rows an agent without Read Program Output asks for, it gets the same, without a document, with
/// the list of programs and with a snapshot.
#[test]
fn read_part_when_an_agent_asks_for_any_rows_should_withhold_them_in_the_same_words() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    let parts = [(0, 0), (0, 1), (0, 100), (2, 1), (99, 5), (usize::MAX, usize::MAX)];
    let read = || parts.map(|(start, count)| shell.rows_for_an_agent(&[], start, count));

    // Act
    let without_a_document = read();
    shell.open_with_programs(1);
    let with_programs = read();
    shell.look_at(SECRET_PROCESS);
    let with_types = read();

    // Assert
    let all: Vec<Value> = without_a_document.into_iter().chain(with_programs).chain(with_types).collect();
    assert!(all.iter().all(is_withheld), "{all:?}");
    assert!(all.iter().all(|value| Some(value) == all.first()), "{all:?}");
}

/// Covers MEMPROF-147 with MCPOPTIONS-040 and MCPOPTIONS-043: what shows, searches, sorts, chooses or renames is refused to an agent without Read Program
/// Output in the same words, whatever the arguments, whatever is open and whatever else is allowed. Nothing changes for the person.
#[test]
fn reading_commands_when_an_agent_may_not_read_should_be_refused_and_change_nothing() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    let others = shell.all_but(&[READ_PROGRAM_OUTPUT.name]);
    let mut wrong = Vec::new();
    let mut refusals = Vec::new();
    let mut try_all = |what_is_open: &str| {
        for (id, pairs) in READING {
            for permissions in [&[][..], &others] {
                for arguments in [pairs, &[], &[("row", "nothing"), ("snapshot", "x")]] {
                    let before = shell.left_alone();

                    // Act
                    let outcome = shell.run_as_an_agent(permissions, id, arguments);
                    shell.settle();

                    // Assert
                    let refusal = failure(&outcome).to_owned();
                    if !(refusal.starts_with(REFUSED) && refusal.contains(READ_PROGRAM_OUTPUT.name)) {
                        wrong.push(format!("{id} {arguments:?} with {} permissions, {what_is_open}: {outcome:?} {refusal}", permissions.len()));
                    }
                    if shell.left_alone() != before {
                        wrong.push(format!("{id} {arguments:?}, {what_is_open}: something changed"));
                    }
                    refusals.push(refusal);
                }
            }
        }
    };

    try_all("without a document");
    shell.open_with_programs(1);
    try_all("with the list of programs");
    shell.look_at(SECRET_PROCESS);
    try_all("with a snapshot");
    refusals.sort();
    refusals.dedup();
    assert!(wrong.is_empty(), "{} that are not refused as they should:\n{}", wrong.len(), wrong.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
    assert_eq!(refusals.len(), 1, "{refusals:?}");
}

/// Covers MEMPROF-142 and MEMPROF-147: attaching, detaching, taking and canceling are refused without Run Programs, whatever else is allowed, and nothing
/// changes.
#[test]
fn running_commands_when_an_agent_may_not_run_programs_should_be_refused_and_change_nothing() {
    // Arrange
    let listing = ProfilerShell::new(secret_program()).expect("the shell starts");
    listing.open_with_programs(1);
    let attached = ProfilerShell::new(secret_program()).expect("the shell starts");
    attached.look_at(SECRET_PROCESS);

    for shell in [&listing, &attached] {
        let others = shell.all_but(&[RUN_PROGRAMS.name]);
        for (id, pairs) in RUNNING {
            for permissions in [&[][..], &others] {
                let before = shell.left_alone();

                // Act
                let outcome = shell.run_as_an_agent(permissions, id, pairs);
                shell.settle();

                // Assert
                let refusal = failure(&outcome);
                assert!(refusal.starts_with(REFUSED) && refusal.contains(RUN_PROGRAMS.name), "{id} with {} permissions: {outcome:?}", permissions.len());
                assert_eq!(shell.left_alone(), before, "{id}: something changed");
            }
        }
    }
}

/// Covers MEMPROF-142 and MEMPROF-147: with Run Programs alone an agent attaches by the number of the process, takes a snapshot, cancels one and detaches, and
/// the person sees it. No answer tells what the program is called or holds.
#[test]
fn running_commands_when_an_agent_may_run_programs_should_work_and_tell_nothing() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    let running = [RUN_PROGRAMS.name];
    let run = |id, pairs| shell.run_as_an_agent(&running, id, pairs);
    let opening = run("debug.memory-profiler", &[]);
    shell.wait_until(|waiting| waiting.rows(0, 1).get("rowCount") == Some(&json!(1)));

    // Act
    let attaching = run("memory-profiler.attach", &[("process", SECRET_PROCESS)]);
    let attached = shell.state("/session/connection");
    assert_eq!(attached, "attached", "{}", failure(&attaching));
    let taking = run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    let taken = shell.state("/snapshots/0/state");
    shell.computer.hold_memory_question(1);
    run("memory-profiler.take-snapshot", &[]);
    shell.wait_until(|waiting| waiting.state("/snapshots/1/progress/stage") == "readingObjects");
    let canceling = shell.run_as_an_agent(&running, "memory-profiler.cancel-snapshot", &[("snapshot", &shell.snapshot_id(1))]);
    let left = shell.state("/snapshots").as_array().map(Vec::len);
    shell.computer.answer_memory_question();
    let wrong = [run("memory-profiler.cancel-snapshot", &[("snapshot", "424242")]), run("memory-profiler.attach", &[("process", "424242")])];
    let detaching = run("memory-profiler.detach", &[]);

    // Assert
    assert_eq!([&opening, &attaching, &taking, &canceling, &detaching], [&CommandOutcome::Completed; 5]);
    assert_eq!((attached, taken, left), (json!("attached"), json!("complete"), Some(1)));
    assert_eq!(shell.state("/session/connection"), "detached");
    assert!(wrong.iter().all(|outcome| !failure(outcome).is_empty() && !tells_a_secret(failure(outcome))), "{wrong:?}");
}

/// Covers MEMPROF-147: the row that a person has selected is nothing that an agent without Read Program Output may use. Without a number it is told to give
/// one, in the same words whether a row is selected or not, and nothing is attached to. With both permissions the row counts.
#[test]
fn attach_when_an_agent_gives_no_process_should_take_the_selected_row_only_if_it_may_read() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    shell.open_with_programs(1);

    // Act
    let without_a_row = shell.run_as_an_agent(&[RUN_PROGRAMS.name], "memory-profiler.attach", &[]);
    shell.run("memory-profiler.select-row", &[("row", &format!("program-{SECRET_PROCESS}"))]);
    let with_a_row = shell.run_as_an_agent(&[RUN_PROGRAMS.name], "memory-profiler.attach", &[]);
    let attached_to = shell.state("/session");
    let with_both = shell.run_as_an_agent(&[RUN_PROGRAMS.name, READ_PROGRAM_OUTPUT.name], "memory-profiler.attach", &[]);

    // Assert
    assert!(!failure(&with_a_row).is_empty() && !tells_a_secret(failure(&with_a_row)), "{with_a_row:?}");
    assert_eq!((&with_a_row, attached_to), (&without_a_row, Value::Null));
    assert_eq!((with_both, shell.state("/session/connection")), (CommandOutcome::Completed, json!("attached")));
}

/// Covers MEMPROF-142 and MEMPROF-147 with QUESTION-063 and QUESTION-062: without Delete Files no question opens. With it alone the question opens and the
/// agent answers it. The question tells the agent neither the name nor the size of the snapshot (MEMPROF-143).
#[test]
fn delete_snapshot_when_an_agent_asks_should_need_delete_files() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    shell.look_at(SECRET_PROCESS);
    let id = shell.snapshot_id(0);
    shell.run("memory-profiler.rename-snapshot", &[("snapshot", &id), ("name", "Dunnart")]);
    let others = shell.all_but(&[DELETE_FILES.name]);
    let deleting = [DELETE_FILES.name];
    let before = shell.left_alone();

    // Act
    let refused = [&[][..], &others].map(|permissions| shell.run_as_an_agent(permissions, "memory-profiler.delete-snapshot", &[("snapshot", &id)]));
    let after_refusal = shell.left_alone();
    let asking = shell.run_as_an_agent(&deleting, "memory-profiler.delete-snapshot", &[("snapshot", &id)]);
    let (question, number) = (shell.state_for_an_agent(&deleting, "shell.question"), shell.question_number());
    let answering = shell.run_as_an_agent(&deleting, "window.answer-question", &[("question", &number), ("answer", "delete")]);

    // Assert
    assert!(refused.iter().all(|outcome| failure(outcome).starts_with(REFUSED) && failure(outcome).contains(DELETE_FILES.name)), "{refused:?}");
    assert_eq!(after_refusal, before);
    assert!(matches!(asking, CommandOutcome::Asked { .. }), "{asking:?}");
    assert!(question.get("id").is_some_and(Value::is_u64) && !tells_a_secret(&question.to_string()), "{question}");
    assert_eq!((answering, shell.state("/snapshots")), (CommandOutcome::Completed, json!([])));
}

/// Covers MEMPROF-142 with MCPOPTIONS-041: Delete Files is switched off while the question that an agent has caused is open. Its answer is refused, and the
/// snapshot stays. It can still cancel (ADR 0006, point 4).
#[test]
fn answer_question_when_the_permission_was_switched_off_meanwhile_should_keep_the_snapshot() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    let id = shell.snapshot_id(0);
    let asking = shell.run_as_an_agent(&[DELETE_FILES.name], "memory-profiler.delete-snapshot", &[("snapshot", &id)]);
    let (number, others) = (shell.question_number(), shell.all_but(&[DELETE_FILES.name]));

    // Act
    let answering = shell.run_as_an_agent(&others, "window.answer-question", &[("question", &number), ("answer", "delete")]);
    let kept = shell.state("/snapshots").as_array().map(Vec::len);
    let canceling = shell.run_as_an_agent(&[], "window.answer-question", &[("question", &number), ("answer", "cancel")]);

    // Assert
    assert!(matches!(asking, CommandOutcome::Asked { .. }), "{asking:?}");
    assert!(failure(&answering).starts_with(REFUSED) && failure(&answering).contains(DELETE_FILES.name), "{answering:?}");
    assert_eq!((kept, canceling), (Some(1), CommandOutcome::Completed));
    let closed = shell.whole_state("shell.question");
    assert_eq!([closed.get("id"), closed.get("kind"), closed.get("answers")], [Some(&Value::Null), Some(&Value::Null), Some(&json!([]))], "{closed}");
}

/// Covers MEMPROF-142 and MEMPROF-100 with QUESTION-063: closing a document asks an agent as it asks a person. The answer that gives up the snapshots needs
/// Delete Files, whatever else is allowed.
#[test]
fn close_document_when_an_agent_closes_it_with_snapshots_should_need_delete_files_for_the_answer() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    shell.look_at(SECRET_PROCESS);
    let others = shell.all_but(&[DELETE_FILES.name]);

    // Act
    let closing = shell.run_as_an_agent(&[], "window.close-document", &[]);
    let question = shell.state_for_an_agent(&[DELETE_FILES.name], "shell.question");
    let number = shell.question_number();
    let answers =
        [&[][..], &others].map(|permissions| shell.run_as_an_agent(permissions, "window.answer-question", &[("question", &number), ("answer", "close")]));
    let kept = shell.titles().len();
    let allowed = shell.run_as_an_agent(&[DELETE_FILES.name], "window.answer-question", &[("question", &number), ("answer", "close")]);

    // Assert
    assert!(matches!(closing, CommandOutcome::Asked { .. }), "{closing:?}");
    assert!(question.get("id").is_some_and(Value::is_u64) && !tells_a_secret(&question.to_string()), "{question}");
    assert!(answers.iter().all(|outcome| failure(outcome).starts_with(REFUSED) && failure(outcome).contains(DELETE_FILES.name)), "{answers:?}");
    assert_eq!((kept, allowed, shell.titles().len()), (1, CommandOutcome::Completed, 0));
}

/// Covers MEMPROF-142 with MEMPROF-125: working out the retained sizes although too little memory is free is refused to an agent with every permission.
#[test]
fn work_out_retained_sizes_when_an_agent_asks_should_be_refused_whatever_is_allowed() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.computer.set_free_memory([u64::MAX, u64::MAX, 512 * 1024 * 1024]);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    let (id, all, before) = (shell.snapshot_id(0), shell.all_but(&[]), shell.left_alone());

    for permissions in [&[][..], &all] {
        // Act
        let outcome = shell.run_as_an_agent(permissions, "memory-profiler.work-out-retained-sizes", &[("snapshot", &id)]);
        let with_nonsense = shell.run_as_an_agent(permissions, "memory-profiler.work-out-retained-sizes", &[("row", "nothing"), ("snapshot", "x")]);
        shell.settle();

        // Assert
        assert!(failure(&outcome).starts_with(REFUSED), "with {} permissions: {outcome:?}", permissions.len());
        assert_eq!(with_nonsense, outcome);
        assert_eq!(shell.state("/snapshots/0/state"), "withoutRetainedSizes");
        assert_eq!(shell.left_alone(), before);
    }
}

/// Covers MEMPROF-141, MEMPROF-143 and MEMPROF-147: with Read Program Output alone an agent finds what holds the largest object, and reads at each step what
/// the person has.
#[test]
fn reading_commands_when_an_agent_may_read_should_work_as_for_a_person() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    shell.look_at(SECRET_PROCESS);
    let reading = [READ_PROGRAM_OUTPUT.name];
    let object = || shell.column("row").first().and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut outcomes = Vec::new();
    let mut differing = Vec::new();
    let mut run = |id, pairs: Arguments<'_>| {
        outcomes.push((id, shell.run_as_an_agent(&reading, id, pairs)));
        shell.settle();
        let (of_agent, of_person) = (shell.state_for_an_agent(&reading, PROFILER), shell.whole_state(PROFILER));
        if of_agent != of_person || shell.rows_for_an_agent(&reading, 0, 100) != shell.rows(0, 100) {
            differing.push(id);
        }
    };

    // Act
    run("memory-profiler.open-snapshot", &[("snapshot", &shell.snapshot_id(0))]);
    run("memory-profiler.show-types", &[]);
    run("memory-profiler.filter", &[("text", "numbat")]);
    run("memory-profiler.select-row", &[("row", "type-2")]);
    run("memory-profiler.open-type", &[]);
    run("memory-profiler.sort", &[("column", "bytes"), ("direction", "down")]);
    run("memory-profiler.open-object", &[("row", &object())]);
    shell.wait_until(|waiting| waiting.state("/holding/state") == "found");
    let root = shell.rows_for_an_agent(&reading, 1, 1).pointer("/rows/0/field").cloned();
    run("memory-profiler.show-types", &[]);
    run("memory-profiler.rename-snapshot", &[("snapshot", &shell.snapshot_id(0)), ("name", "Dunnart")]);
    run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(0))]);
    run("memory-profiler.clear-comparison", &[]);

    // Assert
    assert!(outcomes.iter().all(|(_, outcome)| *outcome == CommandOutcome::Completed), "{outcomes:?}");
    assert_eq!((root, differing), (Some(json!("s_echidna")), Vec::<&str>::new()));
    assert_eq!(shell.state("/snapshots/0/name"), "Dunnart");
}

/// Covers MEMPROF-142 with MCPOPTIONS-041: all permissions are switched off while the snapshot that an agent has begun is taken. It goes on to its end; the
/// agent can neither cancel it nor read how far it is.
#[test]
fn take_snapshot_when_the_permissions_are_switched_off_meanwhile_should_go_on() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    shell.open_with_programs(1);
    let all = shell.all_but(&[]);
    let attaching = shell.run_as_an_agent(&all, "memory-profiler.attach", &[("process", SECRET_PROCESS)]);
    assert_eq!(shell.state("/session/connection"), "attached", "{}", failure(&attaching));
    shell.computer.hold_memory_question(1);
    let taking = shell.run_as_an_agent(&all, "memory-profiler.take-snapshot", &[]);
    shell.wait_until(|waiting| waiting.state("/snapshots/0/progress/stage") == "readingObjects");

    // Act
    let canceling = shell.run_as_an_agent(&[], "memory-profiler.cancel-snapshot", &[("snapshot", &shell.snapshot_id(0))]);
    let told = shell.what_tells(&[]);
    shell.computer.answer_memory_question();
    shell.settle();

    // Assert
    assert_eq!((taking, shell.state("/snapshots/0/state")), (CommandOutcome::Completed, json!("complete")));
    assert!(failure(&canceling).starts_with(REFUSED) && failure(&canceling).contains(RUN_PROGRAMS.name), "{canceling:?}");
    assert!(told.is_empty(), "{}", told.join("\n"));
}

/// Covers MEMPROF-147: what gives nothing away works for an agent without any permission, and what comes of it is withheld.
#[test]
fn harmless_commands_when_an_agent_has_no_permission_should_work_and_tell_nothing() {
    // Arrange
    let shell = ProfilerShell::new(secret_program()).expect("the shell starts");
    let commands: [(&'static str, Arguments<'_>); 3] =
        [("debug.memory-profiler", &[]), ("memory-profiler.refresh-programs", &[]), ("memory-profiler.move-splitter", &[("share", "0.4")])];

    for (id, pairs) in commands {
        // Act
        let outcome = shell.run_as_an_agent(&[], id, pairs);
        shell.wait_until(|waiting| waiting.rows(0, 1).get("rowCount") == Some(&json!(1)));

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{id}");
        assert_eq!(shell.what_tells(&[]), Vec::<String>::new(), "{id}");
    }
}

/// Covers MEMPROF-148 with MEMPROF-143 and MEMPROF-145: a program that calls itself, its types and its static field by names with line breaks and changes of
/// direction. No state holds such a character, for the person or for an agent that may read. Each stands as U+FFFD, and a row is known by its number.
#[test]
fn states_when_names_disguise_themselves_should_show_replacement_characters() {
    // Arrange
    let names = ["Den.One", "Den.Two", "Den.Three[]", "Den.Four"].map(disguised);
    let heap = heap_named(names.each_ref().map(String::as_str), &disguised("s_field"), 0x60_000, 7_000_000);
    let shell = ProfilerShell::new(computer_with(30, &disguised("Den"), &heap)).expect("the shell starts");
    let reading = [READ_PROGRAM_OUTPUT.name];
    let (mut disguising, mut shown, mut rows) = (Vec::new(), Vec::new(), Vec::new());

    // Act
    walk(&shell, "30", |step| {
        let of_person = [PROFILER, ROWS, "shell.documents", "shell.question", "shell.status-bar"].map(|state| (state, shell.whole_state(state)));
        for (state, value) in of_person.into_iter().chain(shell.states_for_an_agent(&reading)) {
            if holds_a_disguise(&value) {
                disguising.push(format!("{step}: {state}: {}", beginning_of(&value.to_string())));
            }
        }
        shown.extend(shell.column("name"));
        rows.extend(shell.column("row"));
    });

    // Assert
    assert!(disguising.is_empty(), "{} places:\n{}", disguising.len(), disguising.join("\n"));
    assert!(shown.iter().any(|name| name.as_str().is_some_and(|text| text.contains("Three") && text.contains('\u{FFFD}'))), "{shown:?}");
    assert!(rows.iter().all(|row| row.as_str().is_some_and(|text| text.is_ascii() && !text.contains("Den"))), "{rows:?}");
}

/// Returns whether a text in `value`, at any depth, holds one of [`DISGUISING`].
fn holds_a_disguise(value: &Value) -> bool {
    let is_in_the_text = value.as_str().is_some_and(|text| text.contains(DISGUISING));
    let is_in_a_field = value.as_object().is_some_and(|fields| fields.values().any(holds_a_disguise));
    is_in_the_text || is_in_a_field || value.as_array().is_some_and(|items| items.iter().any(holds_a_disguise))
}

/// Covers MEMPROF-145 and MEMPROF-148: the runtime tells with which file its program began. The agent that may read gets the name of the file, made harmless
/// and cut, and not its folder.
#[test]
fn rows_when_a_program_tells_a_strange_file_should_have_a_short_name_without_the_folder() {
    // Arrange
    let computer = computer_with(20, "dotnet", &FakeHeapStep::small_heap());
    computer.set_entry_assembly(20, &format!("/srv/hidden-folder/{}{}.dll", disguised("Mail"), "a".repeat(10_000)));
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    shell.open_with_programs(1);
    shell.wait_until(|waiting| waiting.column("name").first().is_some_and(|name| name != "dotnet"));

    // Act
    let rows = shell.rows_for_an_agent(&[READ_PROGRAM_OUTPUT.name], 0, 10);

    // Assert
    let name = rows.pointer("/rows/0/name").and_then(Value::as_str).unwrap_or_default();
    assert!(name.starts_with("Mail\u{FFFD}") && name.chars().count() <= 4_096, "{} characters: {}", name.chars().count(), beginning_of(name));
    assert!(!holds_a_disguise(&rows) && !rows.to_string().contains("hidden-folder"), "{}", beginning_of(&rows.to_string()));
}
