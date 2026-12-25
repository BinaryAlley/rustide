//! Tests for what an agent learns of what a program writes and throws from Diagnostic Tools (specs/debugger/diagnostic-tools.md, DIAGTOOLS-121, DIAGTOOLS-122
//! and DIAGTOOLS-139; DEBUGRUN-082; ADR 0006), written from the specification by a session that knows no implementation.
//!
//! Most of them compare two programs that do the same at the same times and differ only in their words. Whatever differs for an agent tells of the words.

use std::{collections::BTreeSet, time::Duration};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_diagnostic_tools_window::{PauseKind, Resumption};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{
    diagnostic_events::agent_with_folder,
    diagnostic_shell::{DiagnosticShell, texts},
};

/// The state with the events.
const EVENTS: &str = "debug.diagnostic-events";

/// The words of a program in the text of its exception and in two lines of its output, one of which has nothing of the others.
const WORDS: [&str; 3] = ["Shop.QuokkaException: the quokka has escaped", "quokka 617", "nothing"];

/// The words of the other program, which are longer and shorter and hold nothing of [`WORDS`].
const OTHER_WORDS: [&str; 3] = ["Shop.PearException", "7 pears are left in the basket, and nobody knows for whom they are", "x"];

/// A command with the names and the values of its arguments.
type Step<'text> = (&'static str, &'text [(&'text str, &'text str)]);

/// Returns the shell after a session with a breakpoint at 2 seconds, an exception and two lines of output with `words` after it, and a step at 4 seconds, where
/// the program stands. The numbers of the events are 0 to 4 in this order.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_words(words: [&str; 3]) -> Result<DiagnosticShell, String> {
    let shell = DiagnosticShell::new()?;
    shell.run_session(1_000);
    shell.pause(2_000, PauseKind::Breakpoint, 20);
    shell.collect(|tools, context| {
        tools.go_on(Resumption::Continue, context);
        tools.add_exception(Duration::from_millis(2_500), Some(7), words[0], context);
        tools.add_output(Duration::from_millis(3_000), None, words[1], context);
        tools.add_output(Duration::from_millis(3_200), None, words[2], context);
    });
    shell.pause(4_000, PauseKind::Step, 21);
    shell.run("diagnostic-tools.reset-view", &[]);
    Ok(shell)
}

/// Returns every permission there is but the one to read what a program writes.
fn all_but_reading(shell: &DiagnosticShell) -> Vec<&'static str> {
    let every = shell.context.read(|app| CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect::<Vec<_>>());
    every.into_iter().filter(|name| *name != READ_PROGRAM_OUTPUT.name).collect()
}

/// Runs the command `id` with the arguments `pairs` for `agent` while exactly `permissions` are on.
fn run_as_an_agent(shell: &DiagnosticShell, agent: CommandOrigin, permissions: &[&'static str], (id, pairs): Step<'_>) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, agent, names_on, |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
    });
    shell.context.run_until_parked();
    outcome
}

/// Returns the events as `agent` reads them while exactly `permissions` are on.
fn events_for_an_agent(shell: &DiagnosticShell, agent: CommandOrigin, permissions: &[&'static str]) -> Value {
    let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
    let read = shell.context.update(|app| CommandDispatcher::run_with_permissions(app, agent, names_on, |agent_app| StateRegistry::read(agent_app, EVENTS)));
    read.unwrap_or_default()
}

/// Returns all that an agent can learn while exactly `permissions` are on: every state, the events in several parts, and which commands of the window can run,
/// each with its name.
fn learned(shell: &DiagnosticShell, permissions: &[&'static str]) -> Vec<(String, Value)> {
    let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
    shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| {
            let states = StateRegistry::states(agent_app);
            let mut all: Vec<(String, Value)> =
                states.into_iter().map(|(id, _)| (id.to_owned(), StateRegistry::read(agent_app, id).unwrap_or_default())).collect();
            for (start, count) in [(0, 0), (0, 1), (1, 2), (3, 1_000), (usize::MAX, usize::MAX)] {
                let part = StateRegistry::read_part(agent_app, EVENTS, StatePart::new(Some(start), Some(count)));
                all.push((format!("{EVENTS} from {start}, {count} items"), part.unwrap_or_default()));
            }
            let commands = CommandDispatcher::commands(agent_app);
            all.extend(commands.iter().map(|command| (format!("{:?}", command.id), json!(CommandDispatcher::is_enabled(agent_app, command.id)))));
            all
        })
    })
}

/// Returns what differs between the two shells for an agent for whom exactly `permissions` are on.
fn differences(shells: &[DiagnosticShell; 2], permissions: &[&'static str]) -> Vec<String> {
    let [one, other] = shells.each_ref().map(|shell| learned(shell, permissions));
    let differing = one.iter().zip(&other).filter(|(first, second)| first != second);
    differing.map(|((name, first), (_, second))| format!("{name}:\n    {first}\n    {second}")).collect()
}

/// Covers DIAGTOOLS-122 and DIAGTOOLS-139 with DEBUGRUN-082 (nor its length): a person selects, filters and searches in the events of two programs that differ
/// only in what they write and throw. After each step an agent without Read Program Output learns the same of both, also with every other permission: from the
/// list, the numbers of the kinds, those of the summary, and which commands can run.
#[test]
fn states_when_a_person_works_with_the_events_should_not_tell_an_agent_what_the_program_wrote() {
    // Arrange
    let shells = [WORDS, OTHER_WORDS].map(|words| shell_with_words(words).expect("the shell opens"));
    let others = all_but_reading(&shells[0]);
    let steps: [Step<'_>; 19] = [
        ("diagnostic-tools.show-events", &[]),
        ("diagnostic-tools.select-event", &[("event", "2")]),
        ("diagnostic-tools.search-events", &[("text", "quokka")]),
        ("diagnostic-tools.open-filter-menu", &[]),
        ("diagnostic-tools.toggle-event-kind", &[("kind", "output")]),
        ("diagnostic-tools.close-menu", &[]),
        ("diagnostic-tools.toggle-event-kind", &[("kind", "output")]),
        ("diagnostic-tools.select-time", &[("start", "2400"), ("end", "3100")]),
        ("diagnostic-tools.show-summary", &[]),
        ("diagnostic-tools.search-events", &[("text", "617")]),
        ("diagnostic-tools.search-events", &[("text", "nobody has this")]),
        ("diagnostic-tools.reset-view", &[]),
        ("diagnostic-tools.search-events", &[("text", "exception")]),
        ("diagnostic-tools.search-events", &[("text", "")]),
        ("diagnostic-tools.toggle-event-kind", &[("kind", "exception")]),
        ("diagnostic-tools.search-events", &[("text", "escaped")]),
        ("diagnostic-tools.toggle-event-kind", &[("kind", "exception")]),
        ("diagnostic-tools.select-stretch", &[("event", "4")]),
        ("diagnostic-tools.search-events", &[("text", "")]),
    ];
    let mut told = Vec::new();
    let mut has_differed = false;

    for (id, pairs) in steps {
        // Act
        let outcomes = shells.each_ref().map(|shell| shell.run(id, pairs));

        // Assert
        assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed], "{id} {pairs:?}");
        has_differed |= shells[0].events().len() != shells[1].events().len();
        for permissions in [&[][..], &others] {
            told.extend(differences(&shells, permissions).into_iter().map(|difference| format!("after {id} {pairs:?}: {difference}")));
        }
    }
    assert!(has_differed, "the person's searches find the same in both");
    assert!(told.is_empty(), "what tells an agent of the words:\n{}", told.join("\n"));
}

/// Covers DIAGTOOLS-139 with ADR 0006, point 6: an agent without Read Program Output searches, selects and filters by itself, to find out by what its commands
/// answer and change whether a word is there. Both programs answer alike.
#[test]
fn commands_when_an_agent_probes_for_words_should_answer_alike_whatever_the_program_wrote() {
    // Arrange
    let shells = [WORDS, OTHER_WORDS].map(|words| shell_with_words(words).expect("the shell opens"));
    let others = all_but_reading(&shells[0]);
    let after_each_search: [Step<'_>; 14] = [
        ("diagnostic-tools.select-event", &[("event", "1")]),
        ("diagnostic-tools.go-to-source", &[]),
        ("diagnostic-tools.select-event", &[("event", "2")]),
        ("diagnostic-tools.select-event", &[("event", "3")]),
        ("diagnostic-tools.select-event", &[("event", "0")]),
        ("diagnostic-tools.go-to-source", &[]),
        ("diagnostic-tools.select-event", &[("event", "99")]),
        ("diagnostic-tools.select-stretch", &[("event", "2")]),
        ("diagnostic-tools.select-stretch", &[("event", "4")]),
        ("diagnostic-tools.open-filter-menu", &[]),
        ("diagnostic-tools.toggle-event-kind", &[("kind", "output")]),
        ("diagnostic-tools.toggle-event-kind", &[("kind", "exception")]),
        ("diagnostic-tools.toggle-event-kind", &[("kind", "step")]),
        ("diagnostic-tools.reset-view", &[]),
    ];
    let mut told = Vec::new();

    for permissions in [&[][..], &others] {
        for word in ["quokka", "617", "x", "nobody has this", ""] {
            let searching = [("text", word)];
            let search: Step<'_> = ("diagnostic-tools.search-events", &searching);
            for step in [search].into_iter().chain(after_each_search) {
                // Act
                let [one, other] = shells.each_ref().map(|shell| run_as_an_agent(shell, CommandOrigin::Agent(None), permissions, step));

                // Assert
                if one != other {
                    told.push(format!("searching {word:?}, {step:?} answers {one:?} and {other:?}"));
                }
                told.extend(differences(&shells, permissions).into_iter().map(|difference| format!("searching {word:?}, after {step:?}: {difference}")));
            }
        }
    }
    assert!(told.is_empty(), "what tells an agent of the words:\n{}", told.join("\n"));
}

/// Covers DIAGTOOLS-122 and DIAGTOOLS-139 with ADR 0006, points 3 and 6: with Read Program Output alone an agent whose folder holds the file of
/// the pauses (DIAGTOOLS-148) reads the texts and what a search finds, and without it none of them again, whatever it has read before.
#[test]
fn events_state_when_the_permission_is_on_should_give_an_agent_the_texts_until_it_is_off() {
    // Arrange
    let shell = shell_with_words(WORDS).expect("the shell opens");
    let agent = agent_with_folder(&shell);
    let reading = [READ_PROGRAM_OUTPUT.name];

    // Act
    let all = events_for_an_agent(&shell, agent, &reading);
    let search = run_as_an_agent(&shell, agent, &reading, ("diagnostic-tools.search-events", &[("text", "quokka")]));
    let found = events_for_an_agent(&shell, agent, &reading);
    let without = events_for_an_agent(&shell, agent, &all_but_reading(&shell));

    // Assert
    assert_eq!(texts(&all, "/events", "event"), shell_with_words(WORDS).expect("the shell opens").events());
    assert_eq!((all.get("eventCount"), search), (Some(&json!(5)), CommandOutcome::Completed));
    assert_eq!((found.get("eventCount"), texts(&found, "/events", "event").len()), (Some(&json!(2)), 2), "{found}");
    assert_eq!((without.get("eventCount"), without.get("events")), (Some(&Value::Null), Some(&json!([]))), "{without}");
    assert!(without.get("withheld").and_then(Value::as_str).is_some_and(|text| text.contains(READ_PROGRAM_OUTPUT.name)), "{without}");
}

/// Covers DIAGTOOLS-121 and DIAGTOOLS-122: the numbers of memory, of the processor and of collections are none of the words of the program. An agent reads
/// them without a permission as the person has them.
#[test]
fn states_when_an_agent_may_not_read_output_should_give_it_the_numbers_all_the_same() {
    // Arrange
    let shell = shell_with_words(WORDS).expect("the shell opens");
    shell.collect(|tools, context| tools.add_collection(Duration::from_millis(900), 2, context));

    // Act
    let of_agent = learned(&shell, &[]);

    // Assert
    for state in ["debug.diagnostic-tools", "debug.diagnostic-memory", "debug.diagnostic-processor"] {
        let read = of_agent.iter().find(|(id, _)| id == state).map(|(_, value)| value.clone());
        assert_eq!(read, Some(shell.state(state, "")), "{state}");
    }
    assert_eq!(shell.collected("/collectionCount"), 1);
    assert!(shell.part("debug.diagnostic-memory", 0, 200).get("valueCount").and_then(Value::as_u64).is_some_and(|count| count > 0));
}
