//! Unit tests for [`crate::csharp_navigation`]: the types and members a C# text offers to the navigation bar (DOCWELL-042, DOCWELL-046).

use rustide_editor::{NavigationMember, NavigationOutline, NavigationType, StructureProvider};
use rustide_language::{Accessibility, CompletionItemKind};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::csharp_structure::CSharpStructureProvider;

/// Returns the navigation outline of `text`.
fn outline(text: &str) -> NavigationOutline {
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    CSharpStructureProvider.navigation_outline(&snapshot).expect("the C# grammar parses every text")
}

/// Returns the types of `text` in the outline's order.
fn types(text: &str) -> Vec<NavigationType> {
    outline(text).types().to_vec()
}

/// Returns the first type of `text`.
fn first_type(text: &str) -> NavigationType {
    types(text).into_iter().next().expect("the text declares a type")
}

/// Returns the members of the first type of `text`.
fn members(text: &str) -> Vec<NavigationMember> {
    first_type(text).members
}

/// Returns `(signature, kind, accessibility)` of each member of the first type of `text`.
fn shown(text: &str) -> Vec<(String, CompletionItemKind, Accessibility)> {
    members(text).into_iter().map(|member| (member.signature, member.kind, member.accessibility)).collect()
}

/// Returns the signature of each member of the first type of `text`.
fn signatures(text: &str) -> Vec<String> {
    members(text).into_iter().map(|member| member.signature).collect()
}

/// Covers DOCWELL-042: a documentation comment above a member belongs to that member and the one above a type to that type.
#[test]
fn navigation_outline_when_the_caret_is_in_a_documentation_comment_should_include_the_declaration_after_it() {
    // Arrange
    let text = "/// <summary>A cart.</summary>\npublic class Cart\n{\n    /// <summary>Adds an item.</summary>\n    public void Add(int count) { }\n}\n";
    let found = outline(text);
    let type_comment = ByteOffset::new(text.find("A cart").expect("the text has the type comment"));
    let member_comment = ByteOffset::new(text.find("Adds an item").expect("the text has the member comment"));

    // Act
    let at_type_comment = found.type_at(type_comment);
    let at_member_comment = found.type_at(member_comment).and_then(|navigation_type| navigation_type.member_at(member_comment));

    // Assert
    assert_eq!(at_type_comment.map(|navigation_type| navigation_type.full_name.as_str()), Some("Cart"));
    assert_eq!(at_member_comment.map(|member| member.signature.as_str()), Some("Add(int count)"));
}

/// Covers DOCWELL-042: a type in a block namespace has its fully qualified name.
#[test]
fn navigation_outline_when_class_is_in_a_block_namespace_should_name_it_fully() {
    // Act
    let found = first_type("namespace Shop.Core { public class Cart { int count; } }");

    // Assert
    assert_eq!((found.full_name.as_str(), found.kind, found.accessibility), ("Shop.Core.Cart", CompletionItemKind::Class, Accessibility::Public));
}

/// Covers DOCWELL-042: a file-scoped namespace applies to the types after it.
#[test]
fn navigation_outline_when_namespace_is_file_scoped_should_apply_to_following_types() {
    // Act
    let found = types("namespace Shop;\npublic class Cart { }\ninternal struct Line { }\n");

    // Assert
    let shown: Vec<(&str, CompletionItemKind, Accessibility)> =
        found.iter().map(|navigation_type| (navigation_type.full_name.as_str(), navigation_type.kind, navigation_type.accessibility)).collect();
    assert_eq!(shown, [("Shop.Cart", CompletionItemKind::Class, Accessibility::Public), ("Shop.Line", CompletionItemKind::Structure, Accessibility::Internal)]);
}

/// Covers DOCWELL-042: nested types include their enclosing types and type parameters.
#[test]
fn navigation_outline_when_types_are_nested_should_include_the_enclosing_types_and_type_parameters() {
    // Act
    let found = types("namespace A.B { public class Outer<T> { private class Inner { } } }");

    // Assert
    let names: Vec<&str> = found.iter().map(|each| each.full_name.as_str()).collect();
    assert_eq!(names, ["A.B.Outer<T>", "A.B.Outer<T>.Inner"]);
    assert_eq!(found.first().map(|outer| outer.kind), Some(CompletionItemKind::Class));
}

/// Covers DOCWELL-042: a type with no namespace shows its own name.
#[test]
fn navigation_outline_when_type_has_no_namespace_should_use_its_own_name() {
    // Act
    let found = first_type("class Cart { }");

    // Assert
    assert_eq!((found.full_name.as_str(), found.accessibility), ("Cart", Accessibility::Internal));
}

/// Covers DOCWELL-042 and DOCWELL-045: classes, structs, interfaces, enums, delegates and records report their kinds.
#[test]
fn navigation_outline_when_kinds_differ_should_report_each_kind() {
    // Arrange
    let text = "public interface IShop { } public enum Color { } public delegate void Handler(); public record Point(); public record struct Size();";

    // Act
    let found = types(text);

    // Assert
    let kinds: Vec<CompletionItemKind> = found.iter().map(|navigation_type| navigation_type.kind).collect();
    assert_eq!(
        kinds,
        [CompletionItemKind::Interface, CompletionItemKind::Enum, CompletionItemKind::Delegate, CompletionItemKind::Class, CompletionItemKind::Structure]
    );
}

/// Covers DOCWELL-042 and DOCWELL-046: fields and methods show their signatures, kinds and accessibility.
#[test]
fn navigation_outline_when_a_document_has_fields_and_methods_should_list_their_signatures_and_accessibility() {
    // Arrange
    let text = "public class Cart { private int _count; public int Total; void Clear() { } public void Add(Item item, int quantity = 1) { } }";

    // Act
    let found = shown(text);

    // Assert
    assert_eq!(
        found,
        [
            ("_count".to_owned(), CompletionItemKind::Field, Accessibility::Private),
            ("Total".to_owned(), CompletionItemKind::Field, Accessibility::Public),
            ("Clear()".to_owned(), CompletionItemKind::Method, Accessibility::Private),
            ("Add(Item item, int quantity = 1)".to_owned(), CompletionItemKind::Method, Accessibility::Public),
        ]
    );
}

/// Covers DOCWELL-046: a field declaration with several variables lists each member.
#[test]
fn navigation_outline_when_a_field_declares_several_variables_should_list_each() {
    // Act
    let found = members("class Cart { private int first, second; }");

    // Assert
    let names: Vec<&str> = found.iter().map(|member| member.name.as_str()).collect();
    assert_eq!(names, ["first", "second"]);
    let declarations: Vec<_> = found.iter().map(|member| member.declaration.clone()).collect();
    assert_eq!(declarations.len(), 2);
    assert_eq!(declarations.first(), declarations.get(1));
    assert_ne!(found.first().map(|member| member.name_range.start), found.get(1).map(|member| member.name_range.start));
}

/// Covers DOCWELL-042 and DOCWELL-046: constructors, destructors, properties, indexers, events and operators show their signatures.
#[test]
fn navigation_outline_when_members_are_other_kinds_should_show_their_signatures() {
    // Arrange
    let text = "
public class Cart
{
    public Cart(int size) { }
    ~Cart() { }
    public int Count { get; set; }
    public int this[int index] => 0;
    public event EventHandler Changed;
    public static Cart operator +(Cart left, Cart right) => left;
    public static implicit operator int(Cart cart) => 0;
}
";

    // Act
    let found = shown(text);

    // Assert
    assert_eq!(
        found,
        [
            ("Cart(int size)".to_owned(), CompletionItemKind::Method, Accessibility::Public),
            ("~Cart()".to_owned(), CompletionItemKind::Method, Accessibility::Protected),
            ("Count".to_owned(), CompletionItemKind::Property, Accessibility::Public),
            ("this[int index]".to_owned(), CompletionItemKind::Property, Accessibility::Public),
            ("Changed".to_owned(), CompletionItemKind::Event, Accessibility::Public),
            ("operator +(Cart left, Cart right)".to_owned(), CompletionItemKind::Method, Accessibility::Public),
            ("implicit operator int(Cart cart)".to_owned(), CompletionItemKind::Method, Accessibility::Public),
        ]
    );
}

/// Covers DOCWELL-042 and DOCWELL-045: members without a modifier take the language default accessibility.
#[test]
fn navigation_outline_when_members_have_default_accessibility_should_use_the_language_rules() {
    // Arrange
    let text = "
interface IShop { void Open(); }
class Cart : IShop
{
    int count;
    public int Shown;
    protected int ForDerived;
    internal int Local;
    protected internal int Shared;
    private protected int Guarded;
}
";

    // Act
    let interface_members: Vec<Accessibility> = types(text).first().map_or_default(|found| found.members.iter().map(|member| member.accessibility).collect());
    let class_members: Vec<Accessibility> = types(text).get(1).map_or_default(|found| found.members.iter().map(|member| member.accessibility).collect());

    // Assert
    assert_eq!(interface_members, [Accessibility::Public]);
    assert_eq!(
        class_members,
        [Accessibility::Private, Accessibility::Public, Accessibility::Protected, Accessibility::Internal, Accessibility::Protected, Accessibility::Private]
    );
}

/// Covers DOCWELL-046: enum members are listed as enum members.
#[test]
fn navigation_outline_when_enum_has_members_should_list_them_as_enum_members() {
    // Act
    let found = shown("public enum Color { Red, Green = 2 }");

    // Assert
    assert_eq!(
        found,
        [
            ("Red".to_owned(), CompletionItemKind::EnumMember, Accessibility::Public),
            ("Green".to_owned(), CompletionItemKind::EnumMember, Accessibility::Public)
        ]
    );
}

/// Covers DOCWELL-042 and DOCWELL-046: a method that extends a type is of a kind of its own and does not say `this`; what only looks like one is a method.
#[test]
fn navigation_outline_when_a_method_extends_a_type_should_tell_its_kind_without_this() {
    // Arrange
    let text = "static class Baskets { static int Fill(this Basket basket, int count = 2) => 1; static void Look(this ref Row row) { } static void Drop() { } \
                static int Count(Basket basket) => 1; }";

    // Act
    let found: Vec<(String, CompletionItemKind)> = members(text).into_iter().map(|member| (member.signature, member.kind)).collect();

    // Assert
    let expected = [
        ("Fill(Basket basket, int count = 2)", CompletionItemKind::ExtensionMethod),
        ("Look(ref Row row)", CompletionItemKind::ExtensionMethod),
        ("Drop()", CompletionItemKind::Method),
        ("Count(Basket basket)", CompletionItemKind::Method),
    ];
    assert_eq!(found, expected.map(|(signature, kind)| (signature.to_owned(), kind)));
}
/// Covers DOCWELL-046: parameters keep their modifiers in the signature.
#[test]
fn navigation_outline_when_parameter_has_modifiers_should_keep_them() {
    // Act
    let found = signatures("class Cart { void Add(params int[] all) { } void Join(ref int first, out int second) { } }");

    // Assert
    assert_eq!(found, ["Add(params int[] all)", "Join(ref int first, out int second)"]);
}

/// Covers DOCWELL-042: types local to a method are not in the type list.
#[test]
fn navigation_outline_when_a_type_is_local_to_a_method_should_not_list_it() {
    // Act
    let found = types("class Cart { void Add() { int Local() => 1; } }");

    // Assert
    assert_eq!(found.len(), 1);
    assert_eq!(found.first().map(|found| found.full_name.as_str()), Some("Cart"));
}

/// Covers DOCWELL-042: code in inactive preprocessor branches is left out.
#[test]
fn navigation_outline_when_code_is_inactive_should_leave_it_out() {
    // Act
    let found = types("#if NEVER\nclass Old { }\n#endif\nclass New { }\n");

    // Assert
    assert_eq!(found.iter().map(|found| found.full_name.as_str()).collect::<Vec<_>>(), ["New"]);
}

/// Covers DOCWELL-042: empty or broken text yields no outline or the types it can.
#[test]
fn navigation_outline_when_text_is_empty_or_broken_should_return_what_it_can() {
    // Arrange
    let cases = [
        ("an empty text", String::new()),
        ("unclosed type", "class A {".to_owned()),
        ("garbage", "} } class { void (".to_owned()),
        ("nested type 100 deep", format!("{}{}", "class A { ".repeat(100), "} ".repeat(100))),
    ];

    for (case, text) in cases {
        // Act
        let snapshot = TextSnapshot::new(&text, TextVersion::default());
        let found = CSharpStructureProvider.navigation_outline(&snapshot);

        // Assert
        assert!(found.is_some(), "{case}");
        assert!(found.is_some_and(|outline| outline.types().len() <= 64), "{case}");
    }
}

/// Covers DOCWELL-042: declaration and name spans lie inside the text and point at the declarations.
#[test]
fn navigation_outline_when_type_has_a_field_and_method_should_keep_spans_inside_the_text() {
    // Arrange
    let text = "public class Cart\n{\n    private int _count;\n    public void Add(Item item) { }\n}\n";
    let length = ByteOffset::new(text.len());

    // Act
    let found = first_type(text);

    // Assert
    assert!(found.declaration.start <= found.name.start && found.name.end <= found.declaration.end && found.declaration.end <= length);
    for member in found.members {
        assert!(member.declaration.start <= member.name_range.start && member.name_range.end <= member.declaration.end, "{member:?}");
        assert!(member.declaration.end <= length);
    }
}
