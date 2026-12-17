//! Unit tests for [`TreeSitterClassifier`].

use std::sync::Arc;

use crate::{Classification, SyntaxError, SyntaxExtension, TreeSitterClassifier, fixtures::FakeSyntaxExtension};

/// The classifications the queries in these tests capture.
const CLASSIFICATIONS: [Classification; 3] = [Classification::new("comment"), Classification::new("string"), Classification::new("keyword.control")];

#[test]
fn new_when_the_query_does_not_parse_should_return_invalid_query() {
    // Act
    let result = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, "(comment @comment", &CLASSIFICATIONS);

    // Assert
    assert!(matches!(result, Err(SyntaxError::InvalidQuery { .. })), "unexpected result: {result:?}");
}

#[test]
fn new_when_the_query_names_a_node_the_grammar_lacks_should_return_invalid_query() {
    // Act
    let result = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, "(no_such_node) @comment", &CLASSIFICATIONS);

    // Assert
    assert!(matches!(result, Err(SyntaxError::InvalidQuery { .. })), "unexpected result: {result:?}");
}

#[test]
fn new_when_a_capture_is_not_one_of_the_classifications_should_return_unknown_capture() {
    // Arrange
    let query = "(comment) @comment\n(string_literal) @string.verbatim";

    // Act
    let result = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, query, &CLASSIFICATIONS);

    // Assert
    assert_eq!(result.map(|_| ()), Err(SyntaxError::UnknownCapture { name: "string.verbatim".to_owned() }));
}

#[test]
fn new_when_every_capture_is_a_classification_should_return_a_classifier() {
    // Arrange
    let query = "(comment) @comment\n(string_literal) @string\n\"if\" @keyword.control";

    // Act
    let result = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, query, &CLASSIFICATIONS);

    // Assert
    assert_eq!(result.map(|_| ()), Ok(()));
}

#[test]
fn new_when_a_helper_capture_is_not_one_of_the_classifications_should_return_a_classifier() {
    // Arrange
    let query = "((comment) @comment @_note (#match? @_note \"^//\"))";

    // Act
    let result = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, query, &CLASSIFICATIONS);

    // Assert
    assert_eq!(result.map(|_| ()), Ok(()));
}

#[test]
fn with_extension_when_given_an_extension_and_a_valid_query_should_return_a_classifier() {
    // Arrange
    let extension: Arc<dyn SyntaxExtension> = Arc::new(FakeSyntaxExtension::default());

    // Act
    let result = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, "(comment) @comment", &CLASSIFICATIONS, Some(extension));

    // Assert
    assert_eq!(result.map(|_| ()), Ok(()));
}

#[test]
fn with_extension_when_the_query_is_not_valid_should_return_invalid_query() {
    // Arrange
    let cases = [("the query does not parse", "(comment @comment"), ("the query names a node the grammar lacks", "(no_such_node) @comment")];

    for (case, query) in cases {
        let extension: Arc<dyn SyntaxExtension> = Arc::new(FakeSyntaxExtension::default());

        // Act
        let result = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, query, &CLASSIFICATIONS, Some(extension));

        // Assert
        assert!(matches!(result, Err(SyntaxError::InvalidQuery { .. })), "case: {case}, unexpected result: {result:?}");
    }
}

#[test]
fn with_extension_when_a_capture_is_not_one_of_the_classifications_should_return_unknown_capture() {
    // Arrange
    let extension: Arc<dyn SyntaxExtension> = Arc::new(FakeSyntaxExtension::default());

    // Act
    let result = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, "(comment) @string.verbatim", &CLASSIFICATIONS, Some(extension));

    // Assert
    assert_eq!(result.map(|_| ()), Err(SyntaxError::UnknownCapture { name: "string.verbatim".to_owned() }));
}
