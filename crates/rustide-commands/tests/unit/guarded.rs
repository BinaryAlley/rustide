//! Unit tests for [`Guarded`]: nothing that is made of a guarded value is open (DEBUGRUN-082).

use crate::{AgentPermission, Guarded, ReadingNeeds};

/// What an agent needs to read the values of the tests.
const NEEDED: AgentPermission = AgentPermission { name: "Read Secrets", description: "Agents may read secrets." };

/// Something else that an agent can need.
const OTHER: AgentPermission = AgentPermission { name: "Read Others", description: "Agents may read others." };

/// A value that is kept from agents.
const SECRET: &str = "token7413";

/// Returns [`SECRET`], guarded.
fn secret() -> Guarded<String> {
    Guarded::new(SECRET.to_owned(), Some(&NEEDED))
}

/// Covers DEBUGRUN-082: a value keeps its needs through everything that is made of it, and gets those of others besides.
#[test]
fn needs_when_something_is_made_of_a_guarded_value_should_stay() {
    // Arrange
    let needed = ReadingNeeds::from(Some(&NEEDED));

    // Act
    let (mapped, told, joined) = (secret().map(|text| text.len()), secret().with_value("nothing was found"), secret().also_needing(Some(&OTHER)));

    // Assert
    assert_eq!((*mapped.unguarded(), mapped.needs()), (SECRET.len(), &needed));
    assert_eq!((*told.unguarded(), told.needs()), ("nothing was found", &needed));
    assert_eq!((joined.unguarded().as_str(), joined.needs()), (SECRET, &needed.and(Some(&OTHER))));
}

/// Covers DEBUGRUN-082: only what everybody may read can be kept.
#[test]
fn into_open_when_the_value_is_guarded_should_return_nothing() {
    // Act
    let kept = [secret(), Guarded::open("typed".to_owned()), Guarded::from("written")].map(Guarded::into_open);

    // Assert
    assert_eq!(kept, [None, Some("typed".to_owned()), Some("written".to_owned())]);
}

/// Covers DEBUGRUN-082: a log does not get the value.
#[test]
fn fmt_when_the_value_is_guarded_should_leave_it_out() {
    // Act
    let [guarded, open] = [secret(), Guarded::open(SECRET.to_owned())].map(|value| format!("{value:?}"));

    // Assert
    assert!(!guarded.contains(SECRET) && guarded.contains(NEEDED.name), "{guarded}");
    assert!(open.contains(SECRET), "{open}");
}
