//! Unit tests for [`SymbolResultScope`].

use crate::symbol_result_scope::SymbolResultScope;

/// Covers FINDREF-017: every scope of the box is found by the name that commands and the state give it, and nothing else is.
#[test]
fn from_name_when_given_the_name_of_a_scope_should_return_it() {
    // Arrange
    let names = SymbolResultScope::ALL.map(SymbolResultScope::name);

    // Act
    let found = names.map(SymbolResultScope::from_name);

    // Assert
    assert_eq!(found, SymbolResultScope::ALL.map(Some));
    assert_eq!(names, ["entire-solution", "current-project", "current-document", "changed-documents", "open-documents"]);
    assert_eq!(SymbolResultScope::from_name("external-sources"), None);
}
