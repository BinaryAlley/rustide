//! Unit tests for [`csharp_new_file`].

use rustide_language::NewFilePlace;

use crate::{csharp_keywords::keyword_classification, csharp_new_file::csharp_new_file, namespace_declarations::NamespaceDeclarations};

/// Returns the place of a new file `file_name` in the folder `Models` of the project `Sample.Library`, which is written in the C# version `language_version`.
fn place(file_name: &str, language_version: Option<&str>) -> NewFilePlace {
    NewFilePlace {
        file_name: file_name.to_owned(),
        folders: vec!["Models".to_owned()],
        root_namespace: Some("Sample.Library".to_owned()),
        language_version: language_version.map(str::to_owned),
    }
}

/// Returns the segments of the namespace that `text` declares.
fn namespace_segments(text: &str) -> Vec<String> {
    let line = text.lines().next().unwrap_or_default();
    line.strip_prefix("namespace ").and_then(|rest| rest.strip_suffix(';')).map_or_default(|namespace| namespace.split('.').map(str::to_owned).collect())
}

/// Covers FILEOP-026 and FILEOP-029: a class, or an interface where the name is that of one.
#[test]
fn csharp_new_file_when_the_project_is_current_should_use_a_file_scoped_namespace_for_every_kind_of_type() {
    // Arrange
    let cases = [("Customer.cs", "internal class Customer"), ("ICustomer.cs", "internal interface ICustomer")];

    for (file_name, declaration) in cases {
        // Act
        let text = csharp_new_file(&place(file_name, Some("14.0")), NamespaceDeclarations::FileScoped);

        // Assert
        assert_eq!(text, format!("namespace Sample.Library.Models;\n\n{declaration}\n{{\n}}\n"), "case: {file_name}");
    }
}

/// Covers FILEOP-029: only a project below C# 10 cannot compile a file-scoped namespace.
#[test]
fn csharp_new_file_when_the_project_is_below_csharp_10_should_use_braces() {
    // Arrange
    let cases = [("Customer.cs", "internal class Customer"), ("ICustomer.cs", "internal interface ICustomer")];

    for (file_name, declaration) in cases {
        // Act
        let text = csharp_new_file(&place(file_name, Some("7.3")), NamespaceDeclarations::FileScoped);

        // Assert
        assert_eq!(text, format!("namespace Sample.Library.Models\n{{\n    {declaration}\n    {{\n    }}\n}}\n"), "case: {file_name}");
    }
}

/// Covers OPTCSHARP-005: who chooses block-scoped namespaces gets them for every kind of type, also where the short form would compile.
#[test]
fn csharp_new_file_when_the_user_chose_block_scoped_namespaces_should_use_braces_in_every_project() {
    // Arrange
    let cases = [("Customer.cs", "internal class Customer"), ("ICustomer.cs", "internal interface ICustomer")];

    for ((file_name, declaration), version) in cases.into_iter().flat_map(|case| [Some("14.0"), Some("7.3"), None].map(|version| (case, version))) {
        // Act
        let text = csharp_new_file(&place(file_name, version), NamespaceDeclarations::BlockScoped);

        // Assert
        assert_eq!(text, format!("namespace Sample.Library.Models\n{{\n    {declaration}\n    {{\n    }}\n}}\n"), "case: {file_name} {version:?}");
    }
}

/// Covers FILEOP-029: the versions a project can name, as the compiler's documentation lists them. One that is unknown counts as a current one.
#[test]
fn csharp_new_file_when_given_each_way_to_name_a_version_should_use_braces_only_below_csharp_10() {
    // Arrange
    let below = ["ISO-1", "ISO-2", "3", "4", "5", "6", "7", "7.0", "7.1", "7.2", "7.3", "8", "8.0", "9", "9.0", "iso-2"];
    let current = ["10", "10.0", "11.0", "12", "13.0", "14.0", "15.0", "100", "latest", "Latest", "latestMajor", "preview", "default", "", "something new"];
    let cases = below.map(|version| (Some(version), true)).into_iter().chain(current.map(|version| (Some(version), false))).chain([(None, false)]);

    for (version, has_braces) in cases {
        // Act
        let text = csharp_new_file(&place("Customer.cs", version), NamespaceDeclarations::FileScoped);

        // Assert
        assert_eq!(text.starts_with("namespace Sample.Library.Models\n{\n"), has_braces, "case: {version:?}: {text}");
        assert_eq!(text.starts_with("namespace Sample.Library.Models;\n\n"), !has_braces, "case: {version:?}: {text}");
    }
}

/// Covers FILEOP-019 and FILEOP-026: the type is named after the file up to its first dot, made into a valid name.
#[test]
fn csharp_new_file_when_given_file_names_should_name_the_type_after_the_file() {
    // Arrange
    let cases = [
        ("Customer.Orders.cs", "class Customer"),
        ("Order-Line (new).cs", "class Order_Line__new_"),
        ("_order2.cs", "class _order2"),
        ("2Order.cs", "class _2Order"),
        ("2024.cs", "class _2024"),
        ("Größe.cs", "class Größe"),
        ("漢字.cs", "class 漢字"),
        ("Icon.cs", "class Icon"),
        ("I.cs", "class I"),
        ("i.CS", "class i"),
        ("IOrder.cs", "interface IOrder"),
        ("A{;}B.cs", "class A___B"),
        ("---.cs", "class ___"),
        ("class.cs", "class @class"),
        ("Class.cs", "class Class"),
    ];

    for (file_name, declared) in cases {
        // Act
        let text = csharp_new_file(&place(file_name, None), NamespaceDeclarations::FileScoped);

        // Assert
        assert_eq!(text, format!("namespace Sample.Library.Models;\n\ninternal {declared}\n{{\n}}\n"), "case: {file_name}");
    }
}

/// Covers FILEOP-026: there is nothing before the first dot of the name, so nothing is left to name a type after.
#[test]
fn csharp_new_file_when_there_is_nothing_to_name_a_type_after_should_hold_the_namespace_only() {
    // Arrange
    let cases = [("14.0", "namespace Sample.Library.Models;\n"), ("7.3", "namespace Sample.Library.Models\n{\n}\n")];

    for (version, expected) in cases {
        // Act
        let text = csharp_new_file(&place(".Customer.cs", Some(version)), NamespaceDeclarations::FileScoped);

        // Assert
        assert_eq!(text, expected, "case: {version}");
    }
}

/// Covers FILEOP-026: the namespace is the root namespace and the folders.
#[test]
fn csharp_new_file_when_the_place_varies_should_follow_the_root_namespace_and_the_folders() {
    // Arrange
    let cases: [(Option<&str>, &[&str], &[&str]); 4] = [
        (Some("Sample"), &[], &["Sample"]),
        (Some("Sample.Library"), &["Models", "Old"], &["Sample", "Library", "Models", "Old"]),
        (None, &["Models"], &["Models"]),
        (None, &[], &[]),
    ];

    for (root_namespace, folders, expected) in cases {
        let folders: Vec<String> = folders.iter().map(|&folder| folder.to_owned()).collect();
        let place = NewFilePlace { folders, root_namespace: root_namespace.map(str::to_owned), ..place("Customer.cs", None) };

        // Act
        let text = csharp_new_file(&place, NamespaceDeclarations::FileScoped);

        // Assert
        assert_eq!(namespace_segments(&text), expected, "case: {root_namespace:?} {text}");
        assert!(text.ends_with("internal class Customer\n{\n}\n"), "case: {root_namespace:?} {text}");
    }
}

/// Covers FILEOP-019: each part of the namespace that comes from a folder is made into a valid name in the same way.
#[test]
fn csharp_new_file_when_folders_are_no_valid_names_should_make_each_one_valid() {
    // Arrange
    let cases = [
        ("Models", "Models"),
        ("My Models", "My_Models"),
        ("2024", "_2024"),
        ("new", "@new"),
        ("New", "New"),
        ("a;{b}", "a__b_"),
        ("---", "___"),
        ("Größe", "Größe"),
    ];

    for (folder, part) in cases {
        let place = NewFilePlace { folders: vec!["First".to_owned(), folder.to_owned()], ..place("Customer.cs", None) };

        // Act
        let text = csharp_new_file(&place, NamespaceDeclarations::FileScoped);

        // Assert
        assert_eq!(namespace_segments(&text), ["Sample", "Library", "First", part], "case: {folder}: {text}");
    }
}

/// Covers FILEOP-026: a root namespace that the build system made from a file name gives valid parts too.
#[test]
fn csharp_new_file_when_the_root_namespace_is_no_valid_name_should_make_each_part_valid() {
    // Arrange
    let root_namespaces = ["My_Project-1", "Sample.2024.new", "Sample..Library", "a;{b}"];

    for root_namespace in root_namespaces {
        let place = NewFilePlace { root_namespace: Some(root_namespace.to_owned()), ..place("Customer.cs", None) };

        // Act
        let text = csharp_new_file(&place, NamespaceDeclarations::FileScoped);

        // Assert
        let segments = namespace_segments(&text);
        assert!(!segments.is_empty(), "case: {root_namespace}: {text}");
        for segment in segments {
            let name = segment.strip_prefix('@').unwrap_or(&segment);
            assert!(name.starts_with(|first: char| first.is_alphabetic() || first == '_'), "case: {root_namespace}: {text}");
            assert!(name.chars().all(|character| character.is_alphanumeric() || character == '_'), "case: {root_namespace}: {text}");
            assert!(segment.starts_with('@') || keyword_classification(name).is_none(), "case: {root_namespace}: {text}");
        }
    }
}
