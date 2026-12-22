//! Unit tests for [`NavigationOutline`].

use std::ops::Range;

use rustide_language::{Accessibility, CompletionItemKind};
use rustide_text::{ByteOffset, TextBuffer, TextEdit, TextSnapshot, TextVersion};

use crate::{NavigationMember, NavigationOutline, NavigationType, StructureProvider, fixtures::FakeStructureProvider};

/// Returns the offsets `start..end` as a range of byte offsets.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Returns a type called `full_name` whose declaration and name cover `declaration` and `name`, with `members`.
fn navigation_type(full_name: &str, declaration: Range<ByteOffset>, name: Range<ByteOffset>, members: Vec<NavigationMember>) -> NavigationType {
    NavigationType { full_name: full_name.to_owned(), kind: CompletionItemKind::Class, accessibility: Accessibility::Public, declaration, name, members }
}

/// Returns a member called `name` whose declaration and name cover `declaration` and `name_range`.
fn navigation_member(name: &str, declaration: Range<ByteOffset>, name_range: Range<ByteOffset>) -> NavigationMember {
    NavigationMember {
        signature: name.to_owned(),
        name: name.to_owned(),
        kind: CompletionItemKind::Field,
        accessibility: Accessibility::Private,
        declaration,
        name_range,
    }
}

/// Covers DOCWELL-042: the outline returns its types in declaration order.
#[test]
fn types_when_called_should_return_them_in_their_order() {
    // Arrange
    let snapshot = TextSnapshot::new("class A { } class B { }", TextVersion::new(4));
    let outline = NavigationOutline::new(
        vec![navigation_type("A", range(0, 11), range(6, 7), Vec::new()), navigation_type("B", range(12, 23), range(18, 19), Vec::new())],
        &snapshot,
    );

    // Act
    let names: Vec<&str> = outline.types().iter().map(|navigation_type| navigation_type.full_name.as_str()).collect();

    // Assert
    assert_eq!(names, ["A", "B"]);
}

/// Covers DOCWELL-042: the type box shows the innermost type at the caret.
#[test]
fn type_at_when_caret_is_in_a_nested_type_should_return_the_innermost() {
    // Arrange
    let text = "class Outer { class Inner { int field; } int other; }";
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let inner_start = text.find("class Inner").expect("the text has the nested type");
    let inner_field = text.find("int field").expect("the text has the field");
    let outer_member = text.find("int other").expect("the text has the outer member");
    let inner_end = text.find("int field; }").expect("the text has the inner closing brace") + "int field; }".len();
    let outline = NavigationOutline::new(
        vec![
            navigation_type("Outer", range(0, text.len()), range(6, 11), Vec::new()),
            navigation_type("Outer.Inner", range(inner_start, inner_end), range(inner_start + 6, inner_start + 11), Vec::new()),
        ],
        &snapshot,
    );

    // Act
    let inside_inner = outline.type_at(ByteOffset::new(inner_field)).map(|found| found.full_name.as_str());
    let inside_outer = outline.type_at(ByteOffset::new(outer_member)).map(|found| found.full_name.as_str());
    let at_start = outline.type_at(ByteOffset::new(0));
    let after = outline.type_at(ByteOffset::new(text.len()));

    // Assert
    assert_eq!(inside_inner, Some("Outer.Inner"));
    assert_eq!(inside_outer, Some("Outer"));
    assert_eq!(at_start.map(|found| found.full_name.as_str()), Some("Outer"));
    assert_eq!(after, None);
}

/// Covers DOCWELL-042 and DOCWELL-046: the member box picks the member whose name holds the caret.
#[test]
fn member_at_when_several_members_share_a_declaration_should_pick_the_one_whose_name_holds_the_caret() {
    // Arrange
    let text = "class C { int first, second; }";
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let field_start = text.find("int first").expect("the text has the field declaration");
    let first_start = text.find("first").expect("the text has the first name");
    let second_start = text.find("second").expect("the text has the second name");
    let field_end = text.find(';').expect("the text has the field terminator") + 1;
    let members = vec![
        navigation_member("first", range(field_start, field_end), range(first_start, first_start + 5)),
        navigation_member("second", range(field_start, field_end), range(second_start, second_start + 6)),
    ];
    let type_start = text.find("class").expect("the text has the type declaration");
    let type_end = text.len();
    let outline = NavigationOutline::new(vec![navigation_type("C", range(type_start, type_end), range(6, 7), members)], &snapshot);

    // Act
    let at_first = outline.type_at(ByteOffset::new(0)).and_then(|found| found.member_at(ByteOffset::new(first_start + 1)));
    let at_second = outline.type_at(ByteOffset::new(0)).and_then(|found| found.member_at(ByteOffset::new(second_start + 1)));
    let at_field_start = outline.type_at(ByteOffset::new(0)).and_then(|found| found.member_at(ByteOffset::new(field_start)));
    let outside = outline.type_at(ByteOffset::new(0)).and_then(|found| found.member_at(ByteOffset::new(type_end)));

    // Assert
    assert_eq!(at_first.map(|member| member.name.as_str()), Some("first"));
    assert_eq!(at_second.map(|member| member.name.as_str()), Some("second"));
    assert_eq!(at_field_start.map(|member| member.name.as_str()), Some("first"));
    assert_eq!(outside, None);
}

/// Covers DOCWELL-042: a caret in no type gets the first type that begins after it, or else the type that ends last before it.
#[test]
fn type_near_when_caret_is_in_no_type_should_return_the_next_type_or_else_the_one_that_ends_last() {
    // Arrange
    let text = "using A; class Outer { class Inner { } } enum Later { } // end";
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let outer_start = text.find("class Outer").expect("the text has the outer type");
    let inner_start = text.find("class Inner").expect("the text has the nested type");
    let inner_end = text.find("{ } }").expect("the text has the nested braces") + "{ }".len();
    let outer_end = inner_end + " }".len();
    let later_start = text.find("enum Later").expect("the text has the later type");
    let later_end = text.find(" // end").expect("the text has the comment");
    let outer = navigation_type("Outer", range(outer_start, outer_end), range(outer_start + 6, outer_start + 11), Vec::new());
    let inner = navigation_type("Outer.Inner", range(inner_start, inner_end), range(inner_start + 6, inner_start + 11), Vec::new());
    let later = navigation_type("Later", range(later_start, later_end), range(later_start + 5, later_start + 10), Vec::new());
    let outline = NavigationOutline::new(vec![outer.clone(), inner.clone(), later], &snapshot);
    let nested_last = NavigationOutline::new(vec![outer, inner], &snapshot);
    let name_near = |found: &NavigationOutline, offset: usize| found.type_near(ByteOffset::new(offset)).map(|near| near.full_name.clone());

    // Act
    let before_all = name_near(&outline, 0);
    let inside_nested = name_near(&outline, inner_start + 1);
    let between = name_near(&outline, outer_end);
    let after_all = name_near(&outline, text.len());
    let after_an_outer_type = name_near(&nested_last, text.len());
    let without_types = NavigationOutline::new(Vec::new(), &snapshot).type_near(ByteOffset::new(0)).cloned();

    // Assert
    assert_eq!(before_all.as_deref(), Some("Outer"), "the first type that begins after the caret");
    assert_eq!(inside_nested.as_deref(), Some("Outer.Inner"), "a type that holds the caret comes first");
    assert_eq!(between.as_deref(), Some("Later"), "the next type, not the one before");
    assert_eq!(after_all.as_deref(), Some("Later"), "no type begins after the caret, so the one that ends last");
    assert_eq!(after_an_outer_type.as_deref(), Some("Outer"), "the enclosing type ends after the type inside it");
    assert_eq!(without_types, None);
}

/// Covers DOCWELL-042: a caret in no member gets the first member that begins after it, or else the member that ends last before it.
#[test]
fn member_near_when_caret_is_in_no_member_should_return_the_next_member_or_else_the_one_that_ends_last() {
    // Arrange
    let text = "class C { int first; int second; }";
    let first_start = text.find("int first").expect("the text has the first field");
    let first_end = text.find(';').expect("the text has the first terminator") + 1;
    let second_start = text.find("int second").expect("the text has the second field");
    let second_end = text.find("second;").expect("the text has the second terminator") + "second;".len();
    let members = vec![
        navigation_member("first", range(first_start, first_end), range(first_start + 4, first_end - 1)),
        navigation_member("second", range(second_start, second_end), range(second_start + 4, second_end - 1)),
    ];
    let with_members = navigation_type("C", range(0, text.len()), range(6, 7), members);
    let without_members = navigation_type("C", range(0, text.len()), range(6, 7), Vec::new());
    let name_near = |offset: usize| with_members.member_near(ByteOffset::new(offset)).map(|near| near.name.as_str());

    // Act
    let before_all = name_near(0);
    let inside_first = name_near(first_start + 1);
    let between = name_near(first_end);
    let after_all = name_near(text.len());
    let of_no_members = without_members.member_near(ByteOffset::new(0));

    // Assert
    assert_eq!(before_all, Some("first"), "the first member that begins after the caret");
    assert_eq!(inside_first, Some("first"), "a member that holds the caret comes first");
    assert_eq!(between, Some("second"), "the next member, not the one before");
    assert_eq!(after_all, Some("second"), "no member begins after the caret, so the one that ends last");
    assert_eq!(of_no_members, None);
}

/// Covers DOCWELL-042 and AGENTS.md rule 25: an outline moves with edits before and inside it.
#[test]
fn map_forward_when_text_is_edited_before_and_inside_should_move_the_ranges() {
    // Arrange
    let mut buffer = TextBuffer::new("class A { int field; }");
    let start = buffer.version();
    let snapshot = buffer.snapshot();
    let mut outline = NavigationOutline::new(
        vec![navigation_type("A", range(0, 22), range(6, 7), vec![navigation_member("field", range(10, 20), range(14, 19))])],
        &snapshot,
    );
    let edit = TextEdit::insert(ByteOffset::new(6), "Long");
    buffer.apply(&[edit]).expect("the inserted text is valid");

    // Act
    outline.map_forward(&buffer, start);

    // Assert
    let found = outline.types().first().expect("the type is kept");
    assert_eq!((found.declaration.start.get(), found.declaration.end.get()), (0, 26));
    assert_eq!((found.name.start.get(), found.name.end.get()), (10, 11));
    let member = found.members.first().expect("the field is kept");
    assert_eq!((member.declaration.start.get(), member.declaration.end.get()), (14, 24));
    assert_eq!((member.name_range.start.get(), member.name_range.end.get()), (18, 23));
}

/// Covers DOCWELL-042 and AGENTS.md rule 25: a declaration whose text is deleted leaves the outline.
#[test]
fn map_forward_when_a_declaration_is_deleted_should_drop_it() {
    // Arrange
    let mut buffer = TextBuffer::new("class A { int field; }");
    let start = buffer.version();
    let snapshot = buffer.snapshot();
    let mut outline = NavigationOutline::new(
        vec![navigation_type("A", range(0, 22), range(6, 7), vec![navigation_member("field", range(10, 20), range(14, 19))])],
        &snapshot,
    );
    let edit = TextEdit::delete(range(10, 20));
    buffer.apply(&[edit]).expect("the deleted range is valid");

    // Act
    outline.map_forward(&buffer, start);

    // Assert
    assert_eq!(outline.types().len(), 1);
    assert!(outline.types().first().is_some_and(|found| found.members.is_empty()));
}

/// Covers DOCWELL-042 and AGENTS.md rule 25: an outline computed for an unknown version is dropped.
#[test]
fn map_forward_when_version_is_unknown_should_clear_the_outline() {
    // Arrange
    let buffer = TextBuffer::new("class A { }");
    let snapshot = buffer.snapshot();
    let mut outline = NavigationOutline::new(vec![navigation_type("A", range(0, 11), range(6, 7), Vec::new())], &snapshot);
    let later = TextVersion::new(buffer.version().get().saturating_add(1));

    // Act
    outline.map_forward(&buffer, later);

    // Assert
    assert_eq!(outline.types(), []);
}

/// Covers DOCWELL-042 and AGENTS.md rule 25: an outline already at the current version stays as it is.
#[test]
fn map_forward_when_version_is_current_should_change_nothing() {
    // Arrange
    let buffer = TextBuffer::new("class A { }");
    let snapshot = buffer.snapshot();
    let outline = NavigationOutline::new(vec![navigation_type("A", range(0, 11), range(6, 7), Vec::new())], &snapshot);
    let mut mapped = outline.clone();

    // Act
    mapped.map_forward(&buffer, buffer.version());

    // Assert
    assert_eq!(mapped, outline);
}

/// Covers DOCWELL-042 and DOCWELL-047: a provider without navigation items returns no outline.
#[test]
fn navigation_outline_when_provider_has_none_should_return_none() {
    // Arrange
    let snapshot = TextSnapshot::new("class A { }", TextVersion::default());

    // Act
    let outline = FakeStructureProvider.navigation_outline(&snapshot);

    // Assert
    assert_eq!(outline, None);
}
