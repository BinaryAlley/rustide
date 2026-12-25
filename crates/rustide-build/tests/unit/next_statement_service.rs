//! Unit tests for the mark of the next statement. What the service does with it is tested through the commands of a session, in the integration tests.

use std::path::Path;

use rustide_theme::Theme;

use crate::next_statement_service::NEXT_STATEMENT;

#[cfg(windows)]
#[path = "next_statement_on_another_computer.rs"]
mod on_another_computer;

/// Covers DEBUGRUN-040 and AGENTS.md rule 16: the mark has the fill and the text color that the theme has for the next statement, and its arrow is an
/// icon that was drawn, another one than that of Show Next Statement on the toolbar.
#[test]
fn next_statement_when_read_should_name_the_colors_of_the_theme_and_an_icon_that_was_drawn() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let colors = Theme::dark().colors;

    // Act
    let look = ((NEXT_STATEMENT.fill)(&colors), NEXT_STATEMENT.text.map(|token| token(&colors)), NEXT_STATEMENT.margin_icon);

    // Assert
    assert_eq!(look, (colors.next_statement_fill, Some(colors.next_statement_text), Some("next-statement")));
    assert!(sources.join("next-statement.pcraft").is_file(), "the arrow was not drawn");
}
