use super::*;

/// Covers DIAGTOOLS-143: every line is one, whatever its end, and empty ones are left out.
#[test]
fn add_when_the_text_has_several_lines_should_return_each_that_is_not_empty() {
    // Arrange
    let mut lines = OutputLines::default();

    // Act
    let found = lines.add("3 items\r\n\n  \ntotal 12\n");

    // Assert
    assert_eq!(found.iter().map(|line| line.trim()).collect::<Vec<_>>(), ["3 items", "total 12"]);
    assert_eq!(lines.finish(), None);
}

/// Covers DIAGTOOLS-143: a line that arrives in pieces is one line.
#[test]
fn add_when_a_line_comes_in_pieces_should_return_it_once_it_has_ended() {
    // Arrange
    let mut lines = OutputLines::default();

    // Act
    let found = ["tot", "al", " 12\nNa", "me: "].map(|piece| lines.add(piece));

    // Assert
    assert_eq!(found, [vec![], vec![], vec!["total 12".to_owned()], vec![]]);
    assert_eq!(lines.finish(), Some("Name: ".to_owned()));
    assert_eq!(lines.finish(), None);
}

/// Covers DIAGTOOLS-111: a program can write without ever ending a line.
#[test]
fn add_when_a_line_never_ends_should_keep_only_its_beginning() {
    // Arrange
    let mut lines = OutputLines::default();

    // Act
    for _ in 0..LINE_LIMIT {
        lines.add("\u{E4}\u{1F600}x");
    }

    // Assert
    let kept = lines.finish().unwrap_or_default();
    assert!(kept.starts_with("\u{E4}\u{1F600}x") && kept.len() <= LINE_LIMIT && kept.len() > LINE_LIMIT / 2, "{}", kept.len());
}
