//! Unit tests for where a variable of a C# function can be used (VARIABLES-102).

use rustide_editor::NamedValueRoot;
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::csharp_named_value::named_value;

/// Returns what the name behind `$` stands for in the class members `code` while the program is paused at the statement behind `^`.
fn root_at_marks(code: &str) -> Option<NamedValueRoot> {
    let marked = format!("class Cart {{ {code} }}");
    let place = |mark: char| {
        let before = marked.split(mark).next().unwrap_or_default();
        ByteOffset::new(before.chars().filter(|character| !"$^".contains(*character)).map(char::len_utf8).sum())
    };
    let snapshot = TextSnapshot::new(&marked.replace(['$', '^'], ""), TextVersion::default());
    named_value(&snapshot, place('$'), place('^')).map(|value| value.root)
}

/// Covers VARIABLES-102: a variable counts only where it can be used. Elsewhere the same letters mean a member, or a variable of a block that is not running.
#[test]
fn declares_variable_when_the_name_is_in_several_blocks_should_go_by_the_block() {
    let (variable, member) = (Some(NamedValueRoot::Variable), Some(NamedValueRoot::Member));
    let cases = [
        ("the block of the pause", "void Add() { { int one = 1; ^Use($one); } { int one = 2; Use(one); } }", variable),
        ("the block beside it", "void Add() { { int one = 1; ^Use(one); } { int one = 2; Use($one); } }", None),
        ("behind the block", "void Add() { { int one = 1; } ^Use($one); }", member),
        ("the loop beside it", "void Add() { for (int one = 0; ; ) { Use($one); } for (int one = 0; ; ) { ^Use(one); } }", None),
        ("the same section", "void Add(object two) { switch (two) { case int one: ^Use($one); break; case long one: Use(one); break; } }", variable),
        ("another section", "void Add(object two) { switch (two) { case int one: ^Use(one); break; case long one: Use($one); break; } }", None),
        (
            "a declaration of another section",
            "void Add(int two) { switch (two) { case 1: int one = 1; ^Use(one); break; case 2: one = 2; Use($one); break; } }",
            variable,
        ),
        ("what a condition gives", "void Add() { if (!Get(out var one)) { return; } ^Use($one); }", variable),
    ];
    for (case, code, expected) in cases {
        // Act
        let found = root_at_marks(code);

        // Assert
        assert_eq!(found, expected, "case: {case}");
    }
}

/// Covers VARIABLES-102: the arguments of a program without a class, which nothing declares.
#[test]
fn declares_variable_when_the_statements_stand_in_no_class_should_know_the_arguments() {
    // Arrange
    let snapshot = TextSnapshot::new("Use(args);", TextVersion::default());

    // Act
    let found = named_value(&snapshot, ByteOffset::new(4), ByteOffset::new(0));

    // Assert
    assert_eq!(found.map(|value| value.root), Some(NamedValueRoot::Variable));
}
