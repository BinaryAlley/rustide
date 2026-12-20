//! Unit tests for [`CSharpStructureProvider`]: the declarations of a C# text and what they are called (QUICKFIND-038). What a search does with them is tested
//! in `rustide`.

use rustide_editor::{BraceStructureProvider, StructureProvider};
use rustide_text::{TextSnapshot, TextVersion};

use super::{CSharpStructureProvider, MAXIMUM_DEPTH};

/// Returns the labels of the declarations in `text`, in their order.
fn labels(text: &str) -> Vec<String> {
    let blocks = CSharpStructureProvider.blocks(&TextSnapshot::new(text, TextVersion::default())).unwrap_or_default();
    blocks.into_iter().map(|block| block.label.to_string()).collect()
}

#[test]
fn blocks_when_declarations_have_special_parts_should_name_them() {
    for (member, label) in [
        ("void Add<T>(List<T> all) {}", "void Cart.Add<T>(List<T> all)"),
        ("void IShop.Open() {}", "void Cart.IShop.Open()"),
        ("int IShop.Count => 1;", "int Cart.IShop.Count"),
        ("void Add(params int[] all) {}", "void Cart.Add(int[] all)"),
        ("void Add(int first, params int[] all) {}", "void Cart.Add(int first, int[] all)"),
        ("void Add(ref int first, int second = 3) {}", "void Cart.Add(int first, int second)"),
        ("void Add(\n    int first,\n    int second) {}", "void Cart.Add(int first, int second)"),
        ("public static implicit operator int(Cart cart) => 1;", "int Cart.implicit(Cart cart)"),
        ("int first, second;", "int Cart.first"),
        ("(int X, int Y) Place() => (1, 2);", "(int X, int Y) Cart.Place()"),
    ] {
        // Act
        let found = labels(&format!("class Cart\n{{\n    {member}\n}}\n"));

        // Assert
        assert_eq!(found, ["Cart", label], "{member}");
    }
}

/// Types are found wherever they are, in each other and beside each other, and one with type parameters has them in its name.
#[test]
fn blocks_when_types_are_nested_should_be_in_the_order_of_the_text() {
    // Act
    let found = labels("namespace Shop.Core { class Cart<T> { class Line { int count; } } enum Color { Red } }\nclass Other(int start) { }\n");

    // Assert
    assert_eq!(found, ["Shop.Core", "Cart<T>", "Cart<T>.Line", "int Cart<T>.Line.count", "Color", "Color.Red", "Other(int start)"]);
}

/// A text that cannot be read as C# has declarations as far as they can be told, and nothing is too deep.
#[test]
fn blocks_when_the_text_is_hostile_should_still_return_some() {
    for (text, expected) in [
        (String::new(), 0),
        ("} } class Cart { void Add( }".to_owned(), 0),
        ("class Cart { void Add() { if ( } int count; }".to_owned(), 1),
        ("\u{0}\u{FEFF}é𝄞 class".to_owned(), 0),
        ("class A { ".repeat(2_000), 0),
        (format!("{}{}", "class A { ".repeat(300), "} ".repeat(300)), 1),
    ] {
        // Act
        let count = labels(&text).len();

        // Assert
        assert!(count >= expected && count <= MAXIMUM_DEPTH + 1, "{count} blocks in {:?}", text.chars().take(40).collect::<String>());
    }
}

/// What the compiler leaves out is no declaration.
#[test]
fn blocks_when_a_directive_leaves_code_out_should_leave_it_out_too() {
    // Act
    let found = labels("#if NEVER\nclass Old { }\n#endif\nclass New { }\n");

    // Assert
    assert_eq!(found, ["New"]);
}

/// The regions stay those of the braces.
#[test]
fn regions_when_called_should_be_those_of_the_braces() {
    // Arrange
    let text = TextSnapshot::new("class Cart\n{\n    void Add()\n    {\n    }\n}\n", TextVersion::default());

    // Act
    let regions = CSharpStructureProvider.regions(&text);

    // Assert
    assert_eq!((regions.len(), &regions), (2, &BraceStructureProvider.regions(&text)));
}
