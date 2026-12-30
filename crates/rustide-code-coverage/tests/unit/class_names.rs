//! Unit tests for the names of classes and methods.

use crate::class_names::{NamespaceDisplay, cut_namespace, full_name, method_name, part_count, shown_names};

/// Two classes in different namespaces with the same short name, and one that is inside another class.
const CLASSES: [(&str, &str); 3] =
    [("Shop.Core.Import.Reader", "Shop.Core.Import"), ("Shop.Core.Export.Reader", "Shop.Core.Export"), ("Shop.Core.Cart/Line", "Shop.Core")];

/// Covers COVERAGE-059: the namespace stands before the name or not, and classes that would be called the same are told apart by as little as needed.
#[test]
fn shown_names_when_not_grouped_by_namespace_should_follow_the_choice() {
    // Arrange
    let choices = [NamespaceDisplay::Always, NamespaceDisplay::Never, NamespaceDisplay::NotWhileGrouped, NamespaceDisplay::WithoutGroup];

    // Act
    let [always, never, not_grouped, without_group] = choices.map(|display| shown_names(&CLASSES, display, None));

    // Assert
    assert_eq!(always, ["Shop.Core.Import.Reader", "Shop.Core.Export.Reader", "Shop.Core.Cart.Line"]);
    assert_eq!(never, ["Import.Reader", "Export.Reader", "Cart.Line"]);
    assert_eq!((&not_grouped, &without_group), (&always, &always));
}

/// Covers COVERAGE-059: inside a group by namespace, the part that the group shows can be left out.
#[test]
fn shown_names_when_grouped_by_namespace_should_leave_out_what_the_choice_says() {
    // Arrange
    let choices = [NamespaceDisplay::Always, NamespaceDisplay::NotWhileGrouped, NamespaceDisplay::WithoutGroup];

    // Act
    let [always, not_grouped, without_group] = choices.map(|display| shown_names(&CLASSES, display, Some("Shop")));

    // Assert
    assert_eq!(always, ["Shop.Core.Import.Reader", "Shop.Core.Export.Reader", "Shop.Core.Cart.Line"]);
    assert_eq!(not_grouped, ["Import.Reader", "Export.Reader", "Cart.Line"]);
    assert_eq!(without_group, ["Core.Import.Reader", "Core.Export.Reader", "Core.Cart.Line"]);
}

/// Covers COVERAGE-059: a class outside of every namespace has nothing to show, also when another one is called the same.
#[test]
fn shown_names_when_a_class_has_no_namespace_should_show_its_name() {
    // Act
    let names = shown_names(&[("Cart", ""), ("Shop.Cart", "Shop")], NamespaceDisplay::Never, None);

    // Assert
    assert_eq!(names, ["Cart", "Shop.Cart"]);
}

/// Covers COVERAGE-054: a namespace is cut to so many parts, and one with fewer stays whole.
#[test]
fn cut_namespace_when_called_should_keep_the_first_parts() {
    // Act
    let cut = [("Shop.Core.Import", 1), ("Shop.Core.Import", 2), ("Shop", 3), ("", 1)].map(|(namespace, level)| cut_namespace(namespace, level));
    let counts = ["Shop.Core.Import", "Shop", ""].map(part_count);

    // Assert
    assert_eq!(cut, ["Shop", "Shop.Core", "Shop", ""]);
    assert_eq!(counts, [3, 1, 0]);
}

/// Covers COVERAGE-070: what the compiler has made is listed under the method that somebody wrote.
#[test]
fn method_name_when_the_compiler_has_made_the_method_should_name_the_one_in_the_source() {
    // Arrange
    let written = [
        "System.Void Shop.Core.Cart::Add(System.Int32)",
        "System.Void Shop.Core.Cart/<Load>d__1::MoveNext()",
        "System.Int32 Shop.Core.Cart/<>c::<Load>b__2_0()",
        "System.Int32 Shop.Core.Cart/<>c__DisplayClass3_0::<Load>b__0(System.Int32)",
        "System.Void Shop.Core.Cart/<>c/<<Load>b__2_0>d::MoveNext()",
        "System.Int32 Shop.Core.Cart::<Load>g__Count|4_0()",
        "nonsense",
    ];

    // Act
    let names = written.map(method_name);

    // Assert
    let lambda = "Load (lambda expression)";
    assert_eq!(names, ["Add(System.Int32)", "Load", lambda, lambda, lambda, "Count (local function in Load)", "nonsense"]);
}

/// Covers COVERAGE-059.
#[test]
fn full_name_when_a_class_is_inside_another_should_have_a_dot_between_them() {
    // Act
    let name = full_name("Shop.Core.Cart/Line");

    // Assert
    assert_eq!(name, "Shop.Core.Cart.Line");
}
