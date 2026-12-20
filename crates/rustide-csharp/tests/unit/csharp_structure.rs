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

/// Returns the declarations with a hint in `text`: for each the text from where it begins to the end of the line, and its name.
fn hinted(text: &str) -> Vec<(String, String)> {
    let names = CSharpStructureProvider.declared_names(&TextSnapshot::new(text, TextVersion::default()));
    let begins = |start: usize| text.get(start..).and_then(|rest| rest.lines().next()).unwrap_or_default().to_owned();
    names.into_iter().map(|found| (begins(found.start.get()), text.get(found.name.start.get()..found.name.end.get()).unwrap_or_default().to_owned())).collect()
}

/// Covers REFHINT-001: which declarations have a hint, and which have none.
#[test]
fn declared_names_when_called_should_find_types_and_members_and_nothing_else() {
    for (member, names) in [
        ("void Add<T>(T item) { void Local() {} Local(); }", vec!["Add"]),
        ("void IShop.Open() {}", vec!["Open"]),
        ("Cart(int start) {}", vec!["Cart"]),
        ("int Count { get; set; }", vec!["Count"]),
        ("int this[int index] => 1;", vec!["this"]),
        ("delegate void Changed();", vec!["Changed"]),
        ("class Line { void Print() {} }", vec!["Line", "Print"]),
        ("record Size(int Width);", vec!["Size"]),
        ("record struct Size(int Width);", vec!["Size"]),
        ("struct Size { }", vec!["Size"]),
        ("interface IShop { void Open(); }", vec!["IShop", "Open"]),
        ("enum Color { Red, Green }", vec!["Color"]),
        ("int count, other;", vec![]),
        ("event Action Changed;", vec![]),
        ("event Action Changed { add { } remove { } }", vec![]),
        ("public static Cart operator +(Cart left, Cart right) => left;", vec![]),
        ("public static implicit operator int(Cart cart) => 1;", vec![]),
        ("~Cart() {}", vec![]),
        ("#if true\n    void Check() {}\n#else\n    void Skipped() {}\n#endif", vec!["Check"]),
    ] {
        // Act
        let found = hinted(&format!("namespace Shop\n{{\n  class Cart\n  {{\n    {member}\n  }}\n}}\n"));

        // Assert
        let found: Vec<&str> = found.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(found, [vec!["Cart"], names].concat(), "{member}");
    }
}

/// Covers REFHINT-001: a hint stands right above the line where the declaration itself begins.
#[test]
fn declared_names_when_there_are_attributes_and_documentation_should_begin_behind_them() {
    // Arrange
    let text = "/// <summary>A shop.</summary>\n[Serializable]\n// Open.\n[Obsolete(\"a\")]\npublic class Shop\n{\n    [Pure] public int Count() => 1;\n    /* all */ int All => 2;\n}\n";

    // Act
    let found = hinted(text);

    // Assert
    let begins: Vec<&str> = found.iter().map(|(begins, _)| begins.as_str()).collect();
    assert_eq!(begins, ["public class Shop", "public int Count() => 1;", "int All => 2;"]);
}

/// Covers REFHINT-001: all declarations of a line are found in their order, and those of broken code as far as they can be told.
#[test]
fn declared_names_when_the_text_is_broken_or_in_one_line_should_return_names_in_order() {
    for (text, expected) in [
        (String::new(), 0),
        ("class Cart { void Add() { } int Count => 1; }".to_owned(), 3),
        ("class Cart { void Add() { if ( } int Count => 1; }".to_owned(), 1),
        ("class { } void ( ) { }".to_owned(), 0),
        ("class A { ".repeat(2_000), 0),
        ("\u{0}\u{FEFF}\u{E9}\u{1D11E} class".to_owned(), 0),
    ] {
        // Act
        let names = CSharpStructureProvider.declared_names(&TextSnapshot::new(text.as_str(), TextVersion::default()));

        // Assert
        assert!(names.len() >= expected, "{names:?}");
        assert!(names.iter().all(|found| found.start <= found.name.start && found.name.start < found.name.end), "{names:?}");
        assert!(names.is_sorted_by(|first, second| first.start <= second.start), "{names:?}");
    }
}
