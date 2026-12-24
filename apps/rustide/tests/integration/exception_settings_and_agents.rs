//! Hostile-input tests for what an agent may do with the exception settings (specs/debugger/running-and-stepping.md, DEBUGRUN-064 and DEBUGRUN-073, with ADR
//! 0006). They were written from the specification by a test author (AGENTS.md rule 48), before the settings existed: all of them wait for the feature
//! "exception settings".

use rustide_commands::{AgentAccess, CommandOutcome};
use serde_json::Value;

use crate::{
    debug_limits_shell::{AGENT, DebugLimitsShell, failure, is_done},
    edit_shell::told_by,
};

/// Says whether the program pauses when an exception of a type is thrown.
const SET_BREAK: &str = "debug.set-exception-break";

/// Puts back which types the program pauses at.
const RESTORE: &str = "debug.restore-exception-defaults";

/// The state with the groups, the types and whether each breaks.
const SETTINGS: &str = "debug.exception-settings";

/// A type of exception that every .NET program has.
const KNOWN_TYPE: &str = "System.FormatException";

/// How many types of its own an agent names one after the other.
const TYPE_COUNT: usize = 3_000;

/// Returns the exception settings as an agent without any permission reads them.
fn settings(shell: &DebugLimitsShell) -> Value {
    shell.state_for(AGENT, SETTINGS)
}

/// Returns whether `outcome` is one that a command may end with that was given a strange type: it is done, or it failed with a message.
fn is_done_or_told(outcome: &CommandOutcome) -> bool {
    is_done(outcome) || !failure(outcome).is_empty()
}

/// Covers DEBUGRUN-064, DEBUGRUN-073 and ADR 0006, point 8: both commands are registered as harmless, and the one for a type takes the type and whether it
/// breaks. Waits for the feature "exception settings".
#[test]
fn create_when_called_should_register_the_commands_of_the_exception_settings_as_harmless() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");

    // Act
    let registrations = [SET_BREAK, RESTORE].map(|id| shell.registration(id));

    // Assert
    let accesses = registrations.each_ref().map(|registration| registration.as_ref().map(|(access, _)| *access));
    assert_eq!(accesses, [Some(AgentAccess::Harmless); 2], "{SET_BREAK} and {RESTORE}");
    let parameters = registrations.into_iter().next().flatten().map_or_default(|(_, parameters)| parameters);
    assert!(["type", "on"].iter().all(|name| parameters.contains(name)), "{SET_BREAK} takes {parameters:?}");
}

/// Covers DEBUGRUN-064 and DEBUGRUN-073: with every permission off, an agent switches the pause at a type on and off and puts the defaults back, each at once
/// and without a question, and reads in the state what came of it. No permission is on afterwards. Waits for the feature "exception settings".
#[test]
fn run_when_an_agent_has_no_permission_should_change_and_restore_the_exception_settings() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let at_first = settings(&shell);

    // Act
    let switching_on = shell.run_as_an_agent(&[], SET_BREAK, &[("type", KNOWN_TYPE), ("on", "true")]);
    let while_on = settings(&shell);
    let switching_off = shell.run_as_an_agent(&[], SET_BREAK, &[("type", KNOWN_TYPE), ("on", "false")]);
    let while_off = settings(&shell);
    let restoring = shell.run_as_an_agent(&[], RESTORE, &[]);
    let restored = settings(&shell);

    // Assert
    for (id, outcome) in [(SET_BREAK, switching_on), (SET_BREAK, switching_off), (RESTORE, restoring)] {
        assert!(is_done(&outcome), "{id}: {}", told_by(&outcome));
    }
    assert!(!at_first.is_null(), "the state is registered");
    assert_ne!(while_on, while_off, "the state says whether the type breaks");
    assert!(while_on.to_string().contains(KNOWN_TYPE), "the state names the type that breaks: {while_on}");
    assert_eq!(restored, at_first, "the defaults are back");
    assert_eq!(shell.permissions_on(), Vec::<&str>::new());
}

/// Covers DEBUGRUN-064 with DEBUGRUN-082: the exception settings are the same for every program. While one is paused at an exception of its own, the state
/// tells an agent nothing of it: not the type, the message or the module of the exception, and not the name of the program. Waits for the feature "exception
/// settings".
#[test]
fn state_when_a_program_is_paused_at_an_exception_should_tell_an_agent_nothing_of_the_program() {
    // Arrange
    let (shell, _program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "exception").expect("the program pauses");

    // Act
    let read = settings(&shell);

    // Assert
    let text = read.to_string().to_lowercase();
    assert!(!read.is_null(), "the state is registered");
    for word in ["giraffe", "zeta", "harbor", "pier"] {
        assert!(!text.contains(word), "the state holds {word}: {read}");
    }
}

/// Covers DEBUGRUN-064 with arguments that are missing, empty or neither on nor off: the command fails with a message and the settings stay as they are. Waits
/// for the feature "exception settings".
#[test]
fn run_when_an_agent_names_no_type_or_no_choice_should_fail_with_a_message_and_change_nothing() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let very_long = "true".repeat(25_000);
    let arguments: [Vec<(&str, &str)>; 10] = [
        vec![],
        vec![("type", KNOWN_TYPE)],
        vec![("on", "true")],
        vec![("type", ""), ("on", "true")],
        vec![("type", KNOWN_TYPE), ("on", "")],
        vec![("type", KNOWN_TYPE), ("on", "maybe")],
        vec![("type", KNOWN_TYPE), ("on", "-1")],
        vec![("type", KNOWN_TYPE), ("on", "true false")],
        vec![("type", KNOWN_TYPE), ("on", "true\0")],
        vec![("type", KNOWN_TYPE), ("on", &very_long)],
    ];
    let before = shell.left_alone();

    for (index, pairs) in arguments.iter().enumerate() {
        // Act
        let outcome = shell.run_as_an_agent(&[], SET_BREAK, pairs);

        // Assert
        assert!(!failure(&outcome).is_empty(), "the arguments number {index}: {outcome:?}");
        assert_eq!(shell.left_alone(), before, "the arguments number {index}: something changed");
    }
}

/// Covers DEBUGRUN-064 with types that no program has: with control characters, with characters that turn the direction of writing, and with 100,000
/// characters. Each is refused with a message and changes nothing, or is taken, and Restore Defaults brings back what was there at first. Waits for the feature
/// "exception settings".
#[test]
fn run_when_an_agent_names_a_strange_type_should_refuse_or_take_it_and_be_able_to_restore_the_defaults() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let at_first = settings(&shell);
    let very_long = format!("Harbor.{}", "A".repeat(100_000));
    let types =
        ["Harbor.\0Exception", "Harbor.Exception\r\nSystem.Exception", "\u{1b}[31mHarbor.Exception", "\u{7f}\u{85}", "\u{202e}noitpecxE", very_long.as_str()];

    for (index, name) in types.into_iter().enumerate() {
        let before = settings(&shell);

        // Act
        let outcome = shell.run_as_an_agent(&[], SET_BREAK, &[("type", name), ("on", "true")]);

        // Assert
        assert!(is_done_or_told(&outcome), "the type number {index}: {outcome:?}");
        if !is_done(&outcome) {
            assert_eq!(settings(&shell), before, "the type number {index}: it was refused and something changed");
        }
    }
    let restoring = shell.run_as_an_agent(&[], RESTORE, &[]);
    assert!(is_done(&restoring), "{}", told_by(&restoring));
    assert_eq!(settings(&shell), at_first);
}

/// Covers DEBUGRUN-064 with thousands of types: each is taken or refused with a message, a type that every program has can be switched afterwards, and Restore
/// Defaults brings back what was there at first. Waits for the feature "exception settings".
#[test]
fn run_when_an_agent_names_thousands_of_types_should_take_or_refuse_each_and_go_on_working() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let at_first = settings(&shell);

    // Act
    let outcomes: Vec<CommandOutcome> =
        (0..TYPE_COUNT).map(|number| shell.start_for(AGENT, &[], SET_BREAK, &[("type", &format!("Harbor.Exception{number}")), ("on", "true")])).collect();
    shell.settle();
    let [while_on, while_off] = ["true", "false"].map(|on| {
        let outcome = shell.run_as_an_agent(&[], SET_BREAK, &[("type", KNOWN_TYPE), ("on", on)]);
        (is_done(&outcome), settings(&shell))
    });
    let restoring = shell.run_as_an_agent(&[], RESTORE, &[]);

    // Assert
    let strange = outcomes.iter().find(|outcome| !is_done_or_told(outcome));
    assert!(strange.is_none(), "{strange:?}");
    assert!(while_on.0 && while_off.0 && while_on.1 != while_off.1, "a type that every program has can no longer be switched");
    assert!(is_done(&restoring), "{}", told_by(&restoring));
    assert_eq!(settings(&shell), at_first);
}
