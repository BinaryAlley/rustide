//! Behavior tests for what an agent may do on the pages (PROJPROP-050; AGENTS.md rule 63).

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::RUN_PROGRAMS;

use crate::properties_shell::{GATE, PropertiesShell};

/// An agent.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Covers PROJPROP-050: a build runs the commands of its events, so an agent sets them only with the permission.
#[test]
fn set_when_an_agent_sets_an_event_should_need_the_permission_to_run_programs() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let event: (&'static str, &[(&str, &str)]) = ("project-properties.set", &[("property", "PRE-BUILD EVENT"), ("value", "echo before")]);

    // Act
    let refused = shell.run_as(AGENT, &[], event);
    shell.wait_until_written();
    let untouched = shell.gate();
    let allowed = shell.run_as(AGENT, &[&RUN_PROGRAMS], event);

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(RUN_PROGRAMS.name)), "{refused:?}");
    assert_eq!(untouched, GATE);
    assert!(matches!(allowed, CommandOutcome::Started { .. }), "{allowed:?}");
}

/// Covers PROJPROP-050: a step back would bring the commands back that the user took out.
#[test]
fn undo_when_an_agent_would_bring_an_event_back_should_write_nothing() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    shell.change("project-properties.set", &[("property", "pre-build-event"), ("value", "echo before")]);
    shell.change("project-properties.reset", &[("property", "pre-build-event")]);
    let before = shell.gate();

    // Act
    shell.run_as(AGENT, &[], ("edit.undo", &[]));
    shell.wait_until_written();

    // Assert
    assert_eq!(shell.gate(), before);
    assert!(!before.contains("echo before"));
}

/// Covers PROJPROP-050: other properties need no permission.
#[test]
fn set_when_an_agent_sets_another_property_should_write_it() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let outcome = shell.run_as(AGENT, &[], ("project-properties.set", &[("property", "nullable"), ("value", "disable")]));
    shell.wait_until_written();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.gate(), GATE.replace("<Nullable>enable", "<Nullable>disable"));
}
