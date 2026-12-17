//! Unit tests for [`CommandArguments`].

use crate::CommandArguments;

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
