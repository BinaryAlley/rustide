//! Unit tests for [`WantedSource`].

use crate::wanted_source::WantedSource;

/// Covers MEMPROF-093: a method is searched by its type and its name in the source, also when the compiler has made something else of it.
#[test]
fn of_told_method_when_the_compiler_has_made_the_name_should_find_that_of_the_source() {
    // Arrange
    let expected = [
        ("Shop.Cart.Fill", "Shop.Cart", "Fill"),
        ("Shop.Cart..ctor", "Shop.Cart", "Cart"),
        ("Shop.Cart..cctor", "Shop.Cart", "Cart"),
        ("Shop.Cart.get_Total", "Shop.Cart", "Total"),
        ("Shop.Cart+<Fill>d__3.MoveNext", "Shop.Cart", "Fill"),
        ("Shop.Cart+<>c.<Fill>b__0_0", "Shop.Cart", "Fill"),
        ("Shop.Cart+<>c__DisplayClass1_0+<<Fill>b__0>d.MoveNext", "Shop.Cart", "<Fill"),
        ("Shop.Program.<Main>g__Count|0_0", "Shop.Program", "Main"),
        ("Program.Main", "Program", "Main"),
    ];

    for (told, kind, member) in expected {
        // Act
        let wanted = WantedSource::of_told_method(told);

        // Assert
        let found = wanted.map(|source| (source.kind.full_name, source.member, source.shown));
        assert_eq!(found, Some((kind.to_owned(), Some(member.to_owned()), told.to_owned())), "{told}");
    }
}

/// A name without a type, as an unknown method has it, leads nowhere.
#[test]
fn of_told_method_when_there_is_no_type_should_return_none() {
    // Arrange
    let told = "unknown method";

    // Act
    let wanted = WantedSource::of_told_method(told);

    // Assert
    assert_eq!(wanted, None);
}

/// Covers MEMPROF-053 and MEMPROF-093: a type is searched as the tables write it.
#[test]
fn of_told_type_when_it_is_an_array_should_keep_its_name() {
    // Arrange
    let told = "Shop.Order[]";

    // Act
    let wanted = WantedSource::of_told_type(told);

    // Assert
    assert_eq!((wanted.shown.as_str(), wanted.kind.namespace.as_str(), wanted.member), (told, "Shop", None));
}
