//! Unit tests for the rows of the list that opens from an inheritance margin icon (INHERIT-004, INHERIT-012, INHERIT-015, INHERIT-022, INHERIT-041).

use std::path::PathBuf;

use rustide_language::{
    CompletionItemKind, InheritanceMarginItem, InheritancePlace, InheritanceRelationship,
    InheritanceRelationship::{
        BaseType, DerivedType, ImplementedInterface, ImplementedMember, ImplementingMember, ImplementingType, InheritedImport, InheritedInterface,
        OverriddenMember, OverridingMember,
    },
    InheritanceTarget, Utf16Column,
};
use rustide_text::LineIndex;

use crate::inheritance_menu::{
    InheritanceMenuRowKind, groups_of_item, line_icon, line_name, line_tooltip, menu_rows, relationship_icon, relationship_name, relationship_title,
};

/// Every relationship with the icon, heading and automation name it has (INHERIT-004, INHERIT-041).
const RELATIONSHIPS: [(InheritanceRelationship, &str, &str, &str); 10] = [
    (ImplementedInterface, "inheritance-interface-up", "Implemented interfaces", "implementedInterface"),
    (InheritedInterface, "inheritance-interface-up", "Inherited interfaces", "inheritedInterface"),
    (BaseType, "inheritance-class-up", "Base types", "baseType"),
    (DerivedType, "inheritance-class-down", "Derived types", "derivedType"),
    (ImplementingType, "inheritance-interface-down", "Implementing types", "implementingType"),
    (ImplementedMember, "inheritance-interface-up", "Implemented members", "implementedMember"),
    (OverriddenMember, "inheritance-class-up", "Overridden members", "overriddenMember"),
    (OverridingMember, "inheritance-class-down", "Overriding members", "overridingMember"),
    (ImplementingMember, "inheritance-interface-down", "Implementing members", "implementingMember"),
    (InheritedImport, "inheritance-global-imports", "Global using directives", "inheritedImport"),
];

/// Returns a place in `path` at the 0-based `line` and `column`.
fn place(path: &str, line: usize, column: u32) -> InheritancePlace {
    InheritancePlace { path: PathBuf::from(path), line: LineIndex::new(line), column: Utf16Column::new(column) }
}

/// Returns a target of `relationship`, named `name`, of `kind`, at `place` when it has one.
fn target(relationship: InheritanceRelationship, name: &str, kind: CompletionItemKind, at: Option<InheritancePlace>) -> InheritanceTarget {
    InheritanceTarget { relationship, name: name.to_owned(), kind, place: at }
}

/// Returns an item on `line`, named `name`, of `kind`, under `title` when it is a global imports group, with `targets`.
fn item(line: usize, name: &str, kind: CompletionItemKind, title: Option<&str>, targets: Vec<InheritanceTarget>) -> InheritanceMarginItem {
    InheritanceMarginItem { line: LineIndex::new(line), name: name.to_owned(), kind, title: title.map(str::to_owned), targets }
}

#[test]
fn relationships_when_named_should_give_their_icon_heading_and_name() {
    for (relationship, icon, heading, name) in RELATIONSHIPS {
        assert_eq!(relationship_icon(relationship), icon, "{name} icon");
        assert_eq!(relationship_title(relationship), heading, "{name} heading");
        assert_eq!(relationship_name(relationship), name, "{heading} name");
    }
}

#[test]
fn line_icon_when_relationships_combine_should_follow_the_rules_in_order() {
    let target_of = |relationship| target(relationship, "Other", CompletionItemKind::Class, None);
    let icon_of = |relationships: &[InheritanceRelationship]| {
        let item = item(0, "Own", CompletionItemKind::Class, None, relationships.iter().map(|relationship| target_of(*relationship)).collect());
        line_icon(&[&item])
    };
    let cases: Vec<(Vec<InheritanceRelationship>, &str)> = vec![
        (vec![ImplementedInterface, OverridingMember], "inheritance-interface-and-class-both"),
        (vec![ImplementedInterface, BaseType], "inheritance-interface-and-class-up"),
        (vec![InheritedInterface, ImplementingType], "inheritance-interface-both"),
        (vec![OverriddenMember, OverridingMember], "inheritance-class-both"),
        (vec![ImplementedMember, OverridingMember, BaseType], "inheritance-interface-and-class-both"),
        (vec![ImplementedMember], "inheritance-interface-up"),
        (vec![ImplementingMember], "inheritance-interface-down"),
        (vec![BaseType], "inheritance-class-up"),
        (vec![DerivedType], "inheritance-class-down"),
        (vec![InheritedImport], "inheritance-global-imports"),
        (vec![InheritedImport, DerivedType], "inheritance-class-down"),
    ];
    for (relationships, expected) in cases {
        assert_eq!(icon_of(&relationships), expected, "{relationships:?}");
    }
}

#[test]
fn line_icon_when_items_share_a_line_should_take_all_of_them_into_account() {
    let first = item(0, "Own", CompletionItemKind::Class, None, vec![target(ImplementedInterface, "IThing", CompletionItemKind::Interface, None)]);
    let second = item(0, "Other", CompletionItemKind::Class, None, vec![target(DerivedType, "Below", CompletionItemKind::Class, None)]);
    assert_eq!(line_icon(&[&first, &second]), "inheritance-interface-and-class-both");
}

#[test]
fn line_tooltip_and_name_should_say_which_declarations_the_icon_stands_for() {
    let artist = item(0, "Artist", CompletionItemKind::Class, None, vec![target(BaseType, "Base", CompletionItemKind::Class, None)]);
    assert_eq!(line_tooltip(&[&artist]), "Inheritance of Artist");
    assert_eq!(line_name(&[&artist]), "Artist");

    let derived = item(0, "Studio", CompletionItemKind::Class, None, vec![target(BaseType, "Base", CompletionItemKind::Class, None)]);
    assert_eq!(line_tooltip(&[&artist, &derived]), "Inheritance of several members");
    assert_eq!(line_name(&[&artist, &derived]), "Artist, Studio");

    let imports = item(
        0,
        "Global using directives",
        CompletionItemKind::Namespace,
        Some("Global using directives"),
        vec![target(InheritedImport, "System", CompletionItemKind::Namespace, None)],
    );
    assert_eq!(line_tooltip(&[&imports]), "Global imports");
    assert_eq!(line_name(&[&imports]), "Global imports");
    let other = item(
        0,
        "Global usings in Shared.cs",
        CompletionItemKind::Namespace,
        Some("Global usings in Shared.cs"),
        vec![target(InheritedImport, "System.Text", CompletionItemKind::Namespace, None)],
    );
    assert_eq!(line_tooltip(&[&imports, &other]), "Global imports");
    assert_eq!(line_name(&[&imports, &other]), "Global imports");
    let with_declaration = item(
        0,
        "System.IO",
        CompletionItemKind::Namespace,
        Some("Global using directives"),
        vec![target(InheritedImport, "System.IO", CompletionItemKind::Namespace, None)],
    );
    assert_eq!(line_tooltip(&[&artist, &with_declaration]), "Inheritance of Artist");
    assert_eq!(line_name(&[&artist, &with_declaration]), "Artist");
}

#[test]
fn groups_of_item_when_targets_are_unordered_should_be_in_the_order_of_the_table() {
    let owned = item(
        5,
        "Artist",
        CompletionItemKind::Class,
        None,
        vec![
            target(BaseType, "BaseArtist", CompletionItemKind::Class, None),
            target(ImplementedInterface, "IArtist", CompletionItemKind::Interface, Some(place("C:/Code/IArtist.cs", 2, 6))),
            target(ImplementedInterface, "INamed", CompletionItemKind::Interface, None),
            target(DerivedType, "Painter", CompletionItemKind::Class, None),
        ],
    );
    let groups = groups_of_item(&owned);
    let summary: Vec<(&str, Vec<&str>)> = groups
        .iter()
        .map(|(relationship, _title, targets)| (relationship_name(*relationship), targets.iter().map(|target| target.name.as_str()).collect()))
        .collect();
    assert_eq!(summary, [("implementedInterface", vec!["IArtist", "INamed"]), ("baseType", vec!["BaseArtist"]), ("derivedType", vec!["Painter"])]);
    assert_eq!(groups[0].1, "Implemented interfaces");
    assert_eq!(groups[1].1, "Base types");
}

#[test]
fn groups_of_item_when_global_imports_should_use_the_items_own_title() {
    let imports = item(
        0,
        "Global usings in Shared.cs",
        CompletionItemKind::Namespace,
        Some("Global usings in Shared.cs"),
        vec![target(InheritedImport, "System.Text", CompletionItemKind::Namespace, Some(place("C:/Code/Shared.cs", 0, 0)))],
    );
    let groups = groups_of_item(&imports);
    assert_eq!(groups.len(), 1);
    assert_eq!((groups[0].0, groups[0].1.as_str()), (InheritedImport, "Global usings in Shared.cs"));
}

#[test]
fn menu_rows_of_a_single_declaration_should_have_headings_and_targets_without_a_member_row() {
    let owned = item(
        5,
        "Artist",
        CompletionItemKind::Class,
        None,
        vec![
            target(ImplementedInterface, "IArtist", CompletionItemKind::Interface, Some(place("C:/Code/IArtist.cs", 2, 6))),
            target(BaseType, "BaseArtist", CompletionItemKind::Class, None),
        ],
    );
    let rows = menu_rows(&[&owned]);
    let summary: Vec<(InheritanceMenuRowKind, &str, Option<&str>, bool)> =
        rows.iter().map(|row| (row.kind, row.text.as_str(), row.icon, row.is_enabled())).collect();
    assert_eq!(
        summary,
        [
            (InheritanceMenuRowKind::Heading, "Implemented interfaces", Some("inheritance-interface-up"), false),
            (InheritanceMenuRowKind::Target, "IArtist", Some("completion-interface"), true),
            (InheritanceMenuRowKind::Heading, "Base types", Some("inheritance-class-up"), false),
            (InheritanceMenuRowKind::Target, "BaseArtist", Some("completion-class"), false),
        ]
    );
    let target = rows[1].target.clone();
    assert_eq!(target.map(|target| (target.path, target.line, target.column)), Some(("C:/Code/IArtist.cs".to_owned(), 3, 7)));
}

#[test]
fn menu_rows_of_several_declarations_should_name_each_with_its_symbol_icon() {
    let first = item(0, "Artist", CompletionItemKind::Interface, None, vec![target(InheritedInterface, "IThing", CompletionItemKind::Interface, None)]);
    let second = item(0, "Hub", CompletionItemKind::Class, None, vec![target(BaseType, "Base", CompletionItemKind::Class, None)]);
    let rows = menu_rows(&[&first, &second]);
    let summary: Vec<(InheritanceMenuRowKind, &str, Option<&str>)> = rows.iter().map(|row| (row.kind, row.text.as_str(), row.icon)).collect();
    assert_eq!(
        summary,
        [
            (InheritanceMenuRowKind::Member, "Artist", Some("completion-interface")),
            (InheritanceMenuRowKind::Heading, "Inherited interfaces", Some("inheritance-interface-up")),
            (InheritanceMenuRowKind::Target, "IThing", Some("completion-interface")),
            (InheritanceMenuRowKind::Member, "Hub", Some("completion-class")),
            (InheritanceMenuRowKind::Heading, "Base types", Some("inheritance-class-up")),
            (InheritanceMenuRowKind::Target, "Base", Some("completion-class")),
        ]
    );
}

#[test]
fn menu_rows_of_global_imports_should_give_each_title_its_heading_and_no_member_row() {
    let project = item(
        0,
        "Global using directives",
        CompletionItemKind::Namespace,
        Some("Global using directives"),
        vec![target(InheritedImport, "System.IO", CompletionItemKind::Namespace, None)],
    );
    let file = item(
        0,
        "Global usings in Shared.cs",
        CompletionItemKind::Namespace,
        Some("Global usings in Shared.cs"),
        vec![target(InheritedImport, "System.Text", CompletionItemKind::Namespace, Some(place("C:/Code/Shared.cs", 0, 0)))],
    );
    let rows = menu_rows(&[&project, &file]);
    let summary: Vec<(InheritanceMenuRowKind, &str, Option<&str>, bool)> =
        rows.iter().map(|row| (row.kind, row.text.as_str(), row.icon, row.is_enabled())).collect();
    assert_eq!(
        summary,
        [
            (InheritanceMenuRowKind::Heading, "Global using directives", Some("inheritance-global-imports"), false),
            (InheritanceMenuRowKind::Target, "System.IO", Some("completion-namespace"), false),
            (InheritanceMenuRowKind::Heading, "Global usings in Shared.cs", Some("inheritance-global-imports"), false),
            (InheritanceMenuRowKind::Target, "System.Text", Some("completion-namespace"), true),
        ]
    );
}

#[test]
fn menu_rows_of_a_target_of_an_unknown_kind_should_have_no_icon() {
    let owned = item(0, "Own", CompletionItemKind::Class, None, vec![target(ImplementedInterface, "Unknown", CompletionItemKind::Other, None)]);
    let rows = menu_rows(&[&owned]);
    assert_eq!(rows[1].icon, None);
    assert!(!rows[1].is_enabled());
}
