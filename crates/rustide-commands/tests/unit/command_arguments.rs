//! Unit tests for [`CommandArguments`].

use crate::{AgentPermission, CommandArguments, Guarded};

#[test]
fn with_when_names_are_given_should_return_their_values_in_name_order() {
    // Act
    let arguments = CommandArguments::default().with("path", "/a.sln").with("node", "key").with("path", "/b.sln");

    // Assert
    assert_eq!(arguments.get("path"), Some("/b.sln"));
    assert_eq!(arguments.get("missing"), None);
    assert_eq!(arguments.names().collect::<Vec<_>>(), ["node", "path"]);
}

#[test]
fn from_iter_when_pairs_are_given_should_hold_them() {
    // Act
    let arguments: CommandArguments = [("node".to_owned(), "key".to_owned())].into_iter().collect();

    // Assert
    assert_eq!(arguments, CommandArguments::default().with("node", "key"));
}

/// Covers DEBUGRUN-082: a command that does not ask for guarded values does not get one by accident.
#[test]
fn get_when_the_value_is_kept_from_agents_should_return_nothing() {
    // Arrange
    const NEEDED: AgentPermission = AgentPermission { name: "Read Secrets", description: "Agents may read secrets." };
    let secret = Guarded::new("token7413".to_owned(), Some(&NEEDED));

    // Act
    let arguments = CommandArguments::default().with_guarded("text", secret.clone()).with("lookIn", "everywhere");

    // Assert
    assert_eq!((arguments.get("text"), arguments.get("lookIn")), (None, Some("everywhere")));
    assert_eq!(arguments.guarded("text"), Some(&secret));
    assert_eq!(arguments.guarded("lookIn"), Some(&Guarded::open("everywhere".to_owned())));
}

#[test]
fn is_empty_when_arguments_are_given_should_be_false_also_for_a_guarded_one() {
    // Arrange
    const NEEDED: AgentPermission = AgentPermission { name: "Read Secrets", description: "Agents may read secrets." };
    let secret = Guarded::new("token7413".to_owned(), Some(&NEEDED));
    let cases = [
        ("none", CommandArguments::default(), true),
        ("one", CommandArguments::default().with("node", ""), false),
        ("a guarded one", CommandArguments::default().with_guarded("text", secret), false),
    ];

    for (case, arguments, expected) in cases {
        // Act
        let is_empty = arguments.is_empty();

        // Assert
        assert_eq!(is_empty, expected, "case: {case}");
    }
}
