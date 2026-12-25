//! Tests for what an agent learns of a debugged program through Diagnostic Tools in the whole application, and for what its commands of a later stage answer
//! (specs/debugger/diagnostic-tools.md, DIAGTOOLS-071, DIAGTOOLS-122, DIAGTOOLS-139, DIAGTOOLS-143 and DIAGTOOLS-147; DEBUGRUN-082; ADR 0006), written from the
//! specification by a session that knows no implementation.

use std::collections::BTreeSet;

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, StateRegistry};
use serde_json::Value;

use crate::debug_limits_shell::{AGENT, DebugLimitsShell, failure, is_done};

/// The state with the events.
const EVENTS: &str = "debug.diagnostic-events";

/// The state of the window.
const WINDOW: &str = "diagnostic-tools.window";

/// A word that only the program writes.
const SECRET: &str = "quokka";

/// The commands of a later stage. The first needs the permission to run programs already (DIAGTOOLS-147).
const LATER_COMMANDS: [&str; 6] = [
    "diagnostic-tools.record-cpu-profile",
    "diagnostic-tools.toggle-counters",
    "diagnostic-tools.settings",
    "diagnostic-tools.show-counters",
    "diagnostic-tools.show-memory-usage",
    "diagnostic-tools.show-cpu-usage",
];

/// Returns every permission there is but the one to read what a program writes.
fn all_but_reading(shell: &DebugLimitsShell) -> Vec<&'static str> {
    shell.every_permission().into_iter().filter(|name| *name != READ_PROGRAM_OUTPUT.name).collect()
}

/// Returns every registered state with its value as an agent reads it while exactly `permissions` are on.
fn states_for_an_agent(shell: &DebugLimitsShell, permissions: &[&'static str]) -> Vec<(&'static str, Value)> {
    let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
    shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, AGENT, names_on, |agent_app| {
            let states = StateRegistry::states(agent_app);
            states.into_iter().map(|(id, _)| (id, StateRegistry::read(agent_app, id).unwrap_or_default())).collect()
        })
    })
}

/// Returns the states in which an agent for whom exactly `permissions` are on reads `word`, whatever its capitals.
fn states_telling(shell: &DebugLimitsShell, permissions: &[&'static str], word: &str) -> Vec<&'static str> {
    let all = states_for_an_agent(shell, permissions);
    all.into_iter().filter(|(_, state)| state.to_string().to_lowercase().contains(word)).map(|(id, _)| id).collect()
}

/// Covers DIAGTOOLS-122, DIAGTOOLS-139 and DIAGTOOLS-143 with DEBUGRUN-082: the program writes a word to both of its outputs, and the person selects its events
/// and searches for a part of the word. No state of the application tells the word to an agent without Read Program Output, also with every other permission.
/// With it the events do.
#[test]
fn states_when_the_program_writes_should_tell_an_agent_its_words_only_with_the_permission() {
    // Arrange
    let (shell, program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "breakpoint").expect("the program pauses");
    let others = all_but_reading(&shell);
    program.write("stdout", &format!("{SECRET} pays 4\n"));
    program.write("stderr", &format!("no change for {SECRET}\n"));
    let count = |waiting: &DebugLimitsShell| waiting.state(EVENTS).to_string().matches(SECRET).count();
    let is_listed = shell.wait_until(|waiting| count(waiting) == 2);
    let steps: [(&'static str, &[(&str, &str)]); 7] = [
        ("view.diagnostic-tools", &[]),
        ("diagnostic-tools.show-events", &[]),
        ("diagnostic-tools.reset-view", &[]),
        ("diagnostic-tools.select-event", &[("event", "1")]),
        ("diagnostic-tools.search-events", &[("text", "quokk")]),
        ("diagnostic-tools.select-event", &[("event", "2")]),
        ("diagnostic-tools.search-events", &[("text", "")]),
    ];
    let mut told = Vec::new();

    for (id, pairs) in steps {
        // Act
        let outcome = shell.run_as_a_person(id, pairs);

        // Assert
        assert!(is_done(&outcome), "{id} {pairs:?}: {outcome:?}");
        for permissions in [&[][..], &others] {
            told.extend(states_telling(&shell, permissions, SECRET).into_iter().map(|state| format!("{state} after {id} {pairs:?}")));
        }
    }
    assert!(is_listed, "{}", shell.state(EVENTS));
    assert!(told.is_empty(), "what tells an agent the word:\n{}", told.join("\n"));
    assert!(states_telling(&shell, &[READ_PROGRAM_OUTPUT.name], SECRET).contains(&EVENTS));
}

/// Covers DIAGTOOLS-071 and DIAGTOOLS-122: the program pauses at an exception whose type and message only the program knows. The event tells an agent that it
/// stopped at one and where, and nothing of what was thrown.
#[test]
fn events_when_the_program_pauses_at_an_exception_should_not_tell_an_agent_what_was_thrown() {
    // Arrange
    let (shell, _program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "exception").expect("the program pauses");
    let others = all_but_reading(&shell);
    shell.run_as_a_person("view.diagnostic-tools", &[]);

    // Act
    let selected = shell.run_as_an_agent(&others, "diagnostic-tools.select-event", &[("event", "0")]);

    // Assert
    let is_listed = shell.wait_until(|waiting| waiting.state_for(AGENT, EVENTS).to_string().contains("Stop at Exception: Pier.cs line 6"));
    assert!(is_done(&selected) && is_listed, "{selected:?} {}", shell.state_for(AGENT, EVENTS));
    for permissions in [&[][..], &others] {
        let telling = states_telling(&shell, permissions, "giraffe");
        assert!(!telling.iter().any(|state| state.contains("diagnostic")), "{telling:?} with {permissions:?}");
    }
}

/// Covers DIAGTOOLS-147 with AGENTS.md rule 30 and ADR 0006, points 2 and 3: in a paused session no command of a later stage answers an agent as if it had
/// worked, whatever is allowed, and none changes the events, the window, the documents or asks something. The one that will slow down the program is
/// refused without Run Programs, also when everything else is allowed.
#[test]
fn later_commands_when_an_agent_runs_them_should_never_answer_as_if_they_had_worked() {
    // Arrange
    let (shell, _program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "breakpoint").expect("the program pauses");
    let every = shell.every_permission();
    let all_but_running: Vec<&'static str> = every.iter().copied().filter(|name| *name != RUN_PROGRAMS.name).collect();
    let left_alone = || [EVENTS, "shell.question", "shell.documents", "debug.session"].map(|state| shell.state(state));
    let window = || ["selectedTab", "tabs", "graphs", "summary"].map(|field| shell.state(WINDOW).get(field).cloned());
    let before = (left_alone(), window());

    for (index, id) in LATER_COMMANDS.into_iter().enumerate() {
        for permissions in [&[][..], &all_but_running, &every] {
            // Act
            let outcome = shell.run_as_an_agent(permissions, id, &[]);

            // Assert
            if index < 1 && !permissions.contains(&RUN_PROGRAMS.name) {
                assert!(failure(&outcome).contains(RUN_PROGRAMS.name), "{id} with {} permissions: {outcome:?}", permissions.len());
            } else {
                assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{id} with {} permissions: {outcome:?}", permissions.len());
            }
            assert_eq!((left_alone(), window()), before, "{id} with {} permissions", permissions.len());
        }
    }
}

/// Covers DIAGTOOLS-081 and DIAGTOOLS-147 with MEMPROF-037 and MEMPROF-142: Take Snapshot is implemented, and at a pause it fails and says that the program has
/// to run, to a person as to an agent with Run Programs. Without that permission it names it, whatever else is allowed. No document opens, and nothing is
/// asked.
#[test]
fn take_snapshot_when_the_program_is_paused_should_fail_and_say_why() {
    // Arrange
    let (shell, _program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "breakpoint").expect("the program pauses");
    let all_but_running: Vec<&'static str> = shell.every_permission().into_iter().filter(|name| *name != RUN_PROGRAMS.name).collect();
    let left_alone = || [EVENTS, "shell.question", "shell.documents", "debug.session"].map(|state| shell.state(state));
    let before = left_alone();
    let take = "diagnostic-tools.take-snapshot";

    // Act
    let of_a_person = shell.run_as_a_person(take, &[]);
    let allowed = shell.run_as_an_agent(&[RUN_PROGRAMS.name], take, &[]);
    let refused = [&[][..], &all_but_running].map(|permissions| shell.run_as_an_agent(permissions, take, &[]));
    let is_implemented = shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(take)));

    // Assert
    for outcome in [&of_a_person, &allowed] {
        assert!(!failure(outcome).is_empty() && !failure(outcome).contains(RUN_PROGRAMS.name), "{outcome:?} {}", failure(outcome));
    }
    assert!(refused.iter().all(|outcome| failure(outcome).contains(RUN_PROGRAMS.name)), "{refused:?}");
    assert_eq!(left_alone(), before);
    assert!(is_implemented, "{take} is marked as not implemented");
}
