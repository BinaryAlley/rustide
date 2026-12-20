//! Unit tests for [`parse_text`].

use rustide_text::{TextSnapshot, TextVersion};

use super::parse_text;
use crate::{Classification, fixtures::FakeSyntaxExtension};

/// The grammar gets the whole text, but not what the extension of the language keeps from it.
#[test]
fn parse_text_when_the_extension_hides_lines_should_leave_them_out() {
    let text = TextSnapshot::new("class One { }\nclass Two { }\nclass Three { }\n", TextVersion::default());
    for (hidden, expected) in [("class Two", 2), ("nothing", 3)] {
        // Arrange
        let extension = FakeSyntaxExtension::default();
        extension.hide_lines_starting_with(hidden, Classification::new("comment"));

        // Act
        let tree = parse_text(tree_sitter_c_sharp::LANGUAGE, &extension, &text).expect("the text can be parsed");

        // Assert
        let written = tree.root_node().to_sexp();
        assert_eq!(written.matches("(class_declaration").count(), expected, "{written}");
    }
}
