//! Unit tests for [`LaterRestore`].

use rustide_commands::CommandOrigin;
use rustide_workspace::{EvaluationCause, EvaluationClearance, EvaluationGate, EvaluationWork};

use crate::later_restore::LaterRestore;

/// An agent.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Returns what somebody has asked for in the order of `origins`.
fn asked_by(origins: &[CommandOrigin]) -> LaterRestore {
    let mut later = LaterRestore::default();
    for origin in origins {
        later.add(*origin, clearance());
    }
    later
}

/// Returns a clearance to build.
fn clearance() -> EvaluationClearance {
    EvaluationGate::default().decide(EvaluationCause::Person, EvaluationWork::Build).expect("a person may always")
}

/// Returns whether a person and whether an agent has asked for `later`.
fn askers(later: LaterRestore) -> (bool, bool) {
    (later.is_for_person(), later.into_agent().is_some())
}

#[test]
fn add_when_somebody_asks_should_keep_persons_and_agents_apart() {
    let cases = [
        (&[][..], (false, false)),
        (&[CommandOrigin::User][..], (true, false)),
        (&[CommandOrigin::Rustide][..], (true, false)),
        (&[AGENT, AGENT][..], (false, true)),
        (&[CommandOrigin::User, AGENT][..], (true, true)),
    ];
    for (origins, expected) in cases {
        // Act
        let later = asked_by(origins);

        // Assert
        assert_eq!(later.is_empty(), origins.is_empty(), "{origins:?}");
        assert_eq!(askers(later), expected, "{origins:?}");
    }
}

#[test]
fn cancel_when_an_agent_does_it_should_leave_what_a_person_asked_for() {
    for (origin, expected) in [(CommandOrigin::User, (false, false)), (AGENT, (true, false))] {
        // Arrange
        let mut later = asked_by(&[CommandOrigin::User, AGENT]);

        // Act
        later.cancel(origin);

        // Assert
        assert_eq!(askers(later), expected, "{origin:?}");
    }
}

#[test]
fn put_back_when_others_have_asked_meanwhile_should_have_all_of_them() {
    let both = [CommandOrigin::User, AGENT];
    for (before, meanwhile) in [(&both[..], &[][..]), (&[][..], &both[..]), (&both[..1], &both[1..]), (&both[1..], &both[..1])] {
        // Arrange
        let mut later = asked_by(meanwhile);

        // Act
        later.put_back(asked_by(before));

        // Assert
        assert_eq!(askers(later), (true, true), "{before:?} and {meanwhile:?}");
    }
}
