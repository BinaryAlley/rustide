//! Unit tests for [`CaretPlace`]: the type and the method around the caret of a text, as the tests are asked for them (TESTEXP-031).

use std::{ops::Range, path::PathBuf, sync::Arc};

use rustide_editor::{BraceStructureProvider, NavigationMember, NavigationOutline, NavigationType, StructureProvider, fixtures::FakeNavigationProvider};
use rustide_language::{Accessibility, CompletionItemKind};
use rustide_text::{ByteOffset, LineIndex, TextSnapshot, TextVersion};

use super::{CaretPlace, TestPlace};

/// The file of the text.
const FILE: &str = "/shop/Box.cs";

/// A text with a class that has a type parameter and a method with one, and a class inside it with two. Its lines are those that [`outline`] names.
const TEXT: &str = "\
namespace Shop;
class Box<T>
{
    void Holds<K>()
    {
    }

    class Lid<K, V>
    {
        void Closes()
        {
        }
    }
}
";

/// Returns the part of `snapshot` from the start of the line `first` to the end of the line `last`, both counted from 0.
fn lines(snapshot: &TextSnapshot, first: usize, last: usize) -> Range<ByteOffset> {
    let start = snapshot.line_start(LineIndex::new(first)).unwrap_or_else(|| snapshot.length());
    start..snapshot.line_end(LineIndex::new(last)).unwrap_or_else(|| snapshot.length())
}

/// Returns the method named `name` that is declared in the lines `first` to `last` of `snapshot`.
fn method(snapshot: &TextSnapshot, name: &str, first: usize, last: usize) -> NavigationMember {
    NavigationMember {
        signature: format!("{name}()"),
        name: name.to_owned(),
        kind: CompletionItemKind::Method,
        accessibility: Accessibility::Private,
        declaration: lines(snapshot, first, last),
        name_range: lines(snapshot, first, first),
    }
}

/// Returns the class with the full name `full_name` that is declared in the lines `first` to `last` of `snapshot` with `members`.
fn class(snapshot: &TextSnapshot, full_name: &str, first: usize, last: usize, members: Vec<NavigationMember>) -> NavigationType {
    NavigationType {
        full_name: full_name.to_owned(),
        kind: CompletionItemKind::Class,
        accessibility: Accessibility::Internal,
        declaration: lines(snapshot, first, last),
        name: lines(snapshot, first, first),
        members,
    }
}

/// Returns the types and members of [`TEXT`], named as the navigation bar names them: with their type parameters.
fn outline(snapshot: &TextSnapshot) -> NavigationOutline {
    let types = vec![
        class(snapshot, "Shop.Box<T>", 1, 13, vec![method(snapshot, "Holds<K>", 3, 5)]),
        class(snapshot, "Shop.Box<T>.Lid<K, V>", 7, 12, vec![method(snapshot, "Closes", 9, 11)]),
    ];
    NavigationOutline::new(types, snapshot)
}

/// Returns the caret in the line `line` of [`TEXT`], counted from 0, four bytes in or at the end of a shorter line, with `structure` to know the text's
/// declarations.
fn caret_in(line: usize, structure: Option<Arc<dyn StructureProvider>>) -> CaretPlace {
    let text = TextSnapshot::new(TEXT, TextVersion::new(3));
    let (start, end) = (text.line_start(LineIndex::new(line)), text.line_end(LineIndex::new(line)));
    let caret = start.zip(end).map_or_else(|| text.length(), |(start, end)| ByteOffset::new(start.get().saturating_add(4).min(end.get())));
    CaretPlace { file: PathBuf::from(FILE), text, caret, structure }
}

/// Returns what knows the declarations of [`TEXT`].
fn structure() -> Arc<dyn StructureProvider> {
    Arc::new(FakeNavigationProvider::new(outline))
}

/// Returns the place in [`FILE`] with the type `type_name` and the method `method_name`.
fn place(type_name: Option<&str>, method_name: Option<&str>) -> TestPlace {
    TestPlace { file: PathBuf::from(FILE), type_name: type_name.map(str::to_owned), method_name: method_name.map(str::to_owned) }
}

/// Covers TESTEXP-031: the place of a caret is the innermost type around it and the method around it, each by its name without type parameters, since the
/// tests are not named with them.
#[test]
fn test_place_when_the_caret_is_in_a_type_should_name_the_innermost_type_and_the_method_around_it() {
    // Arrange
    let (in_a_method, between_members, in_a_method_inside, in_the_class_inside) = (4, 6, 10, 8);

    // Act
    let places = [in_a_method, between_members, in_a_method_inside, in_the_class_inside].map(|line| caret_in(line, Some(structure())).test_place());

    // Assert
    let expected =
        [place(Some("Shop.Box"), Some("Holds")), place(Some("Shop.Box"), None), place(Some("Shop.Box.Lid"), Some("Closes")), place(Some("Shop.Box.Lid"), None)];
    assert_eq!(places, expected);
}

/// Covers TESTEXP-031: outside of every type, and for a text whose types nobody knows, the place is the file alone.
#[test]
fn test_place_when_no_type_is_around_the_caret_should_name_the_file_alone() {
    // Arrange
    let knows_types = Some(structure());
    let knows_no_types: Option<Arc<dyn StructureProvider>> = Some(Arc::new(BraceStructureProvider));
    let after_the_text = CaretPlace { caret: ByteOffset::new(TEXT.len().saturating_mul(2)), ..caret_in(4, knows_types.clone()) };

    // Act
    let places = [caret_in(0, knows_types).test_place(), caret_in(4, None).test_place(), caret_in(4, knows_no_types).test_place(), after_the_text.test_place()];

    // Assert
    assert_eq!(places, [place(None, None), place(None, None), place(None, None), place(None, None)]);
}
