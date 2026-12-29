//! Unit tests for the mark of the next statement. What the service does with it is tested through the commands of a session, in the integration tests.

use std::path::Path;

use rustide_theme::Theme;

use crate::next_statement_service::{NEXT_STATEMENT, NEXT_STATEMENT_ELSEWHERE};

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

/// Covers DEBUGRUN-167 and AGENTS.md rule 16: the mark of a statement elsewhere takes the place of the ordinary one, has a fill and an arrow of its own, which
/// was drawn, and the same text color.
#[test]
fn next_statement_elsewhere_when_read_should_differ_in_its_fill_and_its_arrow_only() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let colors = Theme::dark().colors;

    // Act
    let (elsewhere, ordinary) = (&NEXT_STATEMENT_ELSEWHERE, &NEXT_STATEMENT);

    // Assert
    assert_eq!((elsewhere.id, elsewhere.order), (ordinary.id, ordinary.order));
    assert_eq!((elsewhere.fill)(&colors), colors.next_statement_elsewhere_fill);
    assert_ne!((elsewhere.fill)(&colors), (ordinary.fill)(&colors));
    assert_eq!(elsewhere.text.map(|token| token(&colors)), ordinary.text.map(|token| token(&colors)));
    assert_ne!(elsewhere.margin_icon, ordinary.margin_icon);
    assert!(elsewhere.margin_icon.is_some_and(|icon| sources.join(format!("{icon}.pcraft")).is_file()), "the arrow was not drawn");
}
