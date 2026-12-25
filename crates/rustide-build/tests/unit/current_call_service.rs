//! Unit tests for the mark of the call of the current frame. What the service does with it is tested with a session, in the integration tests.

use std::path::Path;

use rustide_theme::Theme;

use crate::{current_call_service::CURRENT_CALL, next_statement_service::NEXT_STATEMENT};

/// Covers DEBUGRUN-041, THEMEDARK-720 and AGENTS.md rule 16: the mark has the colors that the theme has for it and an icon of its own that was drawn, and lies
/// under the next statement.
#[test]
fn current_call_when_read_should_name_the_colors_of_the_theme_and_an_icon_that_was_drawn() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let colors = Theme::dark().colors;

    // Act
    let look = ((CURRENT_CALL.fill)(&colors), CURRENT_CALL.text.map(|token| token(&colors)), CURRENT_CALL.margin_icon);

    // Assert
    assert_eq!(look, (colors.current_call_fill, Some(colors.current_call_text), Some("current-call")));
    assert!(sources.join("current-call.pcraft").is_file(), "the arrow was not drawn");
    assert!(CURRENT_CALL.order < NEXT_STATEMENT.order, "the next statement lies on top");
}
