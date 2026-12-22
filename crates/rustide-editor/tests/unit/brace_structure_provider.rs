//! Unit tests for [`BraceStructureProvider`].

use std::borrow::Cow;

use rustide_text::{LineIndex, TextSnapshot, TextVersion};

use crate::{BraceStructureProvider, StructureKind, StructureProvider, fixtures::FakeStructureProvider};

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

#[test]
fn regions_when_a_declaration_spans_lines_should_start_its_guides_on_the_declaration_first_line() {
    // Arrange
    let text = "class A\n{\n    [Test]\n    public void Run(\n        int first,\n        int second)\n    {\n        Go();\n    }\n}\n";
    let snapshot = TextSnapshot::new(text, TextVersion::default());

    // Act
    let regions = BraceStructureProvider.regions(&snapshot);

    // Assert
    let starts: Vec<(StructureKind, usize, usize)> =
        regions.iter().map(|region| (region.kind, region.header_line(&snapshot).get(), region.start_line(&snapshot).get())).collect();
    assert!(starts.contains(&(StructureKind::Block, 5, 3)), "EDITOR-013, EDITOR-021: glyph on the last line, guide from the name's line: {starts:?}");
    assert!(starts.contains(&(StructureKind::List, 3, 3)), "EDITOR-021: {starts:?}");
    assert!(!starts.iter().any(|(kind, _, _)| *kind == StructureKind::Statement), "a parameter list before a body is no statement");
}

#[test]
fn regions_when_a_statement_spans_lines_by_its_arguments_should_make_a_collapsible_statement() {
    // Arrange
    let text = "var made =\n    Make(\n        first,\n        second);\nCall(a,\n    b)\n    .Then();\n";

    // Act
    let statements = lines_of(text, StructureKind::Statement);

    // Assert
    assert_eq!(statements, [(0, 1, 3)], "EDITOR-088: from the statement's first line through its end");
}

#[test]
fn regions_when_a_statement_has_a_single_statement_body_should_give_no_region() {
    // Arrange
    let text = "if (ready)\n    Go();\nwhile (busy)\n    Wait();\n";
    let snapshot = TextSnapshot::new(text, TextVersion::default());

    // Act
    let regions = BraceStructureProvider.regions(&snapshot);

    // Assert
    assert_eq!(regions, [], "EDITOR-086");
}

#[test]
fn regions_when_preprocessor_blocks_are_present_should_pair_region_and_if_directives() {
    // Arrange
    let text = "#region Fields {\nint a;\n  #if DEBUG\nint b;\n  #endif\n#endregion\n#endif\n#region Open\n#pragma warning disable\n";

    // Act
    let directives = lines_of(text, StructureKind::Directive);

    // Assert
    assert_eq!(directives, [(0, 0, 5), (2, 2, 4)], "EDITOR-089 to EDITOR-091");
    assert_eq!(region_lines(text), [], "a brace in a directive's text is not a block");
}

#[test]
fn regions_when_a_line_starts_with_a_rust_attribute_should_keep_its_list() {
    // Arrange
    let text = "#[cfg(any(\n    test,\n    unix))]\nfn run() {}\n";

    // Act
    let lists = lines_of(text, StructureKind::List);

    // Assert
    assert_eq!(lists, [(0, 0, 2), (0, 0, 2)], "a # before a bracket starts no directive");
    assert_eq!(lines_of(text, StructureKind::Directive), []);
}

/// Covers TASKLIST-010: a provider that says nothing about comments knows none, so the files it serves have no tasks.
#[test]
fn comment_lines_when_the_provider_says_nothing_should_know_none() {
    // Arrange
    let text = TextSnapshot::new("// TODO: weigh the parcel\n", TextVersion::default());

    // Act
    let lines = BraceStructureProvider.comment_lines(&text);

    // Assert
    assert_eq!(lines, None);
}

/// The provider that other crates' tests use takes what follows two slashes for a comment, so that they have comments without a grammar.
#[test]
fn comment_lines_when_the_fake_provider_reads_a_text_should_take_what_follows_two_slashes() {
    // Arrange
    let text = TextSnapshot::new("int a; //  TODO: weigh the parcel  \n//\nint b;\n// HACK é\r\n", TextVersion::default());

    // Act
    let lines = FakeStructureProvider.comment_lines(&text).unwrap_or_default();

    // Assert
    let said: Vec<_> = lines.into_iter().map(|line| text.text_in(line).map(Cow::into_owned)).collect();
    assert_eq!(said, [Ok("TODO: weigh the parcel".to_owned()), Ok("HACK é".to_owned())]);
}
