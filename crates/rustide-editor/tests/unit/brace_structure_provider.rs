//! Unit tests for [`BraceStructureProvider`].

use rustide_text::{LineIndex, TextSnapshot, TextVersion};

use crate::{BraceStructureProvider, StructureKind, StructureProvider};

/// Returns each region of `kind` in `text` as its header, opening and closing lines.
fn lines_of(text: &str, kind: StructureKind) -> Vec<(usize, usize, usize)> {
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    BraceStructureProvider
        .regions(&snapshot)
        .iter()
        .filter(|region| region.kind == kind)
        .map(|region| (region.header_line(&snapshot).get(), snapshot.line_of(region.open).get(), region.close_line(&snapshot).get()))
        .collect()
}

/// Returns each block in `text` as its header, opening and closing lines.
fn region_lines(text: &str) -> Vec<(usize, usize, usize)> {
    lines_of(text, StructureKind::Block)
}

#[test]
fn regions_when_a_brace_opens_a_line_on_its_own_should_put_the_glyph_on_the_declaration() {
    // Arrange
    let text = "class Sample\n{\n    void Run()\n    {\n        Call();\n    }\n}\n";

    // Act
    let regions = region_lines(text);

    // Assert
    assert_eq!(regions, [(0, 1, 6), (2, 3, 5)]);
}

#[test]
fn regions_when_a_brace_ends_the_header_line_should_keep_the_glyph_on_that_line() {
    // Arrange
    let text = "fn run() {\n    if ready {\n        go();\n    }\n}\n";

    // Act
    let regions = region_lines(text);

    // Assert
    assert_eq!(regions, [(0, 0, 4), (1, 1, 3)]);
}

#[test]
fn regions_when_a_block_follows_a_statement_or_a_blank_line_should_start_at_its_brace() {
    // Arrange
    let text = "call();\n{\n    inner();\n}\n\n{\n}\n";

    // Act
    let regions = region_lines(text);

    // Assert
    assert_eq!(regions, [(1, 1, 3), (5, 5, 6)]);
}

#[test]
fn regions_when_braces_are_in_comments_strings_and_literals_should_ignore_them() {
    // Arrange
    let text = concat!(
        "void Run() {\n",
        "    // a { comment\n",
        "    /* a { block */ var text = \"{ \\\" {\";\n",
        "    var path = @\"C:\\{\"\"x\";\n",
        "    var brace = '{';\n",
        "    var quote = '\\'';\n",
        "}\n",
    );

    // Act
    let regions = region_lines(text);

    // Assert
    assert_eq!(regions, [(0, 0, 6)]);
}

#[test]
fn regions_when_rust_lifetimes_appear_should_still_find_the_braces() {
    // Arrange
    let text = "impl<'a> Reader<'a> {\n    fn get(&'a self) -> &'static str {\n        \"x\"\n    }\n}\n";

    // Act
    let regions = region_lines(text);

    // Assert
    assert_eq!(regions, [(0, 0, 4), (1, 1, 3)]);
}

#[test]
fn regions_when_braces_are_unmatched_or_on_one_line_should_skip_them() {
    // Arrange
    let text = "}\nvoid A() { B(); }\n{\n";

    // Act
    let regions = region_lines(text);

    // Assert
    assert_eq!(regions, Vec::<(usize, usize, usize)>::new());
}

#[test]
fn regions_when_a_parenthesized_list_spans_lines_should_give_a_list_on_its_own_line() {
    // Arrange
    let text = "Call(first,
    second);
Other(
    third
);
Single(a, b);
";

    // Act
    let lists = lines_of(text, StructureKind::List);

    // Assert
    assert_eq!(lists, [(0, 0, 1), (2, 2, 4)]);
}

#[test]
fn regions_when_called_should_order_them_by_where_they_start() {
    // Arrange
    let snapshot = TextSnapshot::new(
        "a {
  b(
  c) {
  }
}
",
        TextVersion::default(),
    );

    // Act
    let regions = BraceStructureProvider.regions(&snapshot);

    // Assert
    assert!(regions.windows(2).all(|pair| pair.first() <= pair.last()), "{regions:?}");
    assert_eq!(regions.first().map(|region| region.header_line(&snapshot)), Some(LineIndex::new(0)));
}
