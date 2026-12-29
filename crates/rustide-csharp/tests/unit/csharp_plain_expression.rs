//! Unit tests for [`plain_syntax`].

use rustide_user_interface::PlainSyntax;

use super::{assigned_target, looks_settable, plain_syntax};

/// Texts that are more or less than one expression, and expressions with something that is not on the list.
const NOT_PLAIN: &[&str] = &[
    "",
    "   ",
    "Add()",
    "boat.Rename(\"a\")",
    "prices[Add()]",
    "boat?.Name",
    "names?[0]",
    "name ?? other",
    "name!",
    "isOpen ? 1 : 2",
    "isOpen && isNew",
    "isOpen || isNew",
    "!isOpen",
    "~depth",
    "depth & 1",
    "depth | 1",
    "depth ^ 1",
    "depth << 1",
    "depth >> 1",
    "depth++",
    "--depth",
    "&depth",
    "*pointer",
    "pointer->Name",
    "depth = 5",
    "depth += 5",
    "(long)depth",
    "boat is Boat",
    "boat as Boat",
    "boat is null",
    "new Boat()",
    "new int[3]",
    "[1, 2]",
    "typeof(Boat)",
    "default",
    "default(int)",
    "sizeof(int)",
    "nameof(depth)",
    "checked(depth + 1)",
    "$\"{depth}\"",
    "x => x",
    "(1, 2)",
    "await task",
    "throw error",
    "prices[^1]",
    "prices[1..2]",
    "prices[index: 0]",
    "List<int>.Empty",
    "global::Shop.Cart",
    "int.MaxValue",
    "base.Name",
    "depth switch { _ => 1 }",
    "from price in prices select price",
    "stackalloc int[3]",
    "$exception",
    "depth depth",
    "depth +",
    "depth)",
    "(depth",
    "depth; depth",
    "depth;",
    "1; Add()",
    "depth // more",
    "depth /* more */ + 1",
    "// more",
    "depth\n#if A\n+ 1\n#endif",
    "\"open",
];

/// Covers EXPREAD-004: names, members, elements, literals and arithmetic or comparisons of these are plain, however they are written.
#[test]
fn plain_syntax_when_everything_is_on_the_list_should_say_so() {
    // Arrange
    let compounds = [
        "this",
        "this.depth",
        "boat.Owner.Name",
        "boat . Owner\n.Name",
        "prices[0]",
        "grid[row, column + 1].Name",
        "names[\"a;b\"]",
        "-depth",
        "+depth - -1",
        "(depth + 1) * 2 / 3 % 4",
        "depth < 4",
        "depth <= height",
        "depth > 4",
        "depth >= 4",
        "depth == 4",
        "name != other",
        "isOpen == true",
        "'a'",
        "1.5e3",
        "0x1F",
        "1_000UL",
        "\"a // b\"",
        "@\"a\"\"b\"",
        "null",
        "true",
    ];
    let names = ["depth", "  depth ", "@class", "größe"];

    for expression in compounds {
        // Act
        let syntax = plain_syntax(expression);

        // Assert
        assert_eq!(syntax, PlainSyntax::Compound, "{expression}");
    }
    for name in names {
        assert_eq!(plain_syntax(name), PlainSyntax::Name, "{name}");
    }
}

/// Covers EXPREAD-004: everything that is not on the list needs the language service, and so does a text that is more or less than one expression.
#[test]
fn plain_syntax_when_something_is_not_on_the_list_should_need_the_language_service() {
    for expression in NOT_PLAIN {
        // Act
        let syntax = plain_syntax(expression);

        // Assert
        assert_eq!(syntax, PlainSyntax::Other, "{expression}");
    }
}

/// Covers EXPREAD-003 and EXPREAD-004: the debugger takes an empty text for `null`, so no comparison with either goes to it without the language service.
#[test]
fn plain_syntax_when_something_is_compared_with_null_or_a_text_should_need_the_language_service() {
    // Arrange
    let expressions = ["name == null", "null != name", "name == \"\"", "(name) == ((null))", "@\"a\" == name", "(name == null) == true"];

    for expression in expressions {
        // Act
        let syntax = plain_syntax(expression);

        // Assert
        assert_eq!(syntax, PlainSyntax::Other, "{expression}");
    }
}

/// Covers EXPREAD-004 with hostile input: the longest expression that there can be is dealt with however deeply it is nested.
#[test]
fn plain_syntax_when_the_expression_is_nested_deeply_should_not_end_the_program() {
    // Arrange
    let nested = format!("{}1{}", "(".repeat(2_000), ")".repeat(2_000));
    let long = format!("1{}", "+1".repeat(2_000));

    // Act
    let syntaxes = [nested, long].map(|expression| plain_syntax(&expression));

    // Assert
    assert!(syntaxes.iter().all(|syntax| *syntax != PlainSyntax::Name), "{syntaxes:?}");
}

/// Covers VARIABLES-118: names, members and elements look as if they could be set, whatever is in them, and nothing else does.
#[test]
fn looks_settable_when_it_is_no_name_member_or_element_should_be_false() {
    // Arrange
    let settable = ["total", " total ", "@class", "basket.Label", "this.total", "prices[0]", "names[\"a\"].Length", "Make().Label", "prices[Next()]"];
    let others = ["", "total + 1", "5", "\"a\"", "Make()", "basket?.Label", "-total", "total = 1", "total; other", "total // a", "this", "(int)total"];

    // Act
    let looks = [settable.as_slice(), others.as_slice()].map(|expressions| expressions.iter().map(|text| looks_settable(text)).collect::<Vec<bool>>());

    // Assert
    assert_eq!(looks, [vec![true; settable.len()], vec![false; others.len()]]);
}

/// Covers EXPREAD-022: what an assignment sets is told as it was typed, for a simple and a compound one and for `++` and `--` on both sides, and nothing is
/// told of an expression that is no assignment as a whole.
#[test]
fn assigned_target_when_it_is_no_assignment_as_a_whole_should_be_none() {
    // Arrange
    let assignments = [
        ("total = 5", "total"),
        (" basket.Count += 2 ", "basket.Count"),
        ("prices[1] = 3", "prices[1]"),
        ("names[\"Ã¼ = 1\"] ??= text", "names[\"Ã¼ = 1\"]"),
        ("total++", "total"),
        ("--basket.Count", "basket.Count"),
        ("(total = 5)", "total"),
        ("total = count = 5", "total"),
    ];
    let others = ["", "total", "total == 5", "-total", "!isOpen", "name!", "Set(total = 5)", "(total = 5) + 1", "total = 5; count", "total = "];

    // Act
    let targets = assignments.map(|(expression, _)| assigned_target(expression));
    let nothing: Vec<_> = others.into_iter().filter_map(assigned_target).collect();

    // Assert
    assert_eq!(targets, assignments.map(|(_, target)| Some(target.to_owned())));
    assert!(nothing.is_empty(), "{nothing:?}");
}
