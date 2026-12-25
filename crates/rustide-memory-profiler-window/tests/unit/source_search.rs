use super::*;

/// Returns the type that the tables write as `name` in `namespace`.
fn wanted(namespace: &str, name: &str) -> WantedType {
    let full_name = if namespace.is_empty() { name.to_owned() } else { format!("{namespace}.{name}") };
    WantedType::of(&TypeText { name: name.to_owned(), namespace: namespace.to_owned(), full_name })
}

/// Covers MEMPROF-052: a type is found by its name with its namespace and by how many type arguments it has, and an array by the type of its elements.
#[test]
fn matches_when_the_declaration_has_the_name_should_be_sure() {
    // Arrange
    let pairs = [
        (wanted("Shop", "Order"), "Shop.Order"),
        (wanted("Shop", "Order[]"), "Shop.Order"),
        (wanted("Shop", "Order[,][]"), "Shop.Order"),
        (wanted("Shop", "Box<string>[]"), "Shop.Box<T>"),
        (wanted("Shop", "Pair<int[,], (int, string)>"), "Shop.Pair<TKey, TValue>"),
        (wanted("", "Program"), "Program"),
    ];

    for (searched, declared) in pairs {
        // Act
        let found = searched.matches(declared);

        // Assert
        assert_eq!(found, Some(true), "{searched:?} {declared}");
    }
}

/// Covers MEMPROF-053: the runtime tells a nested type without the types around it, whose type arguments it adds to its own.
#[test]
fn matches_when_the_declaration_is_nested_should_be_unsure() {
    // Arrange
    let pairs = [(wanted("", "Inner"), "Shop.Outer.Inner"), (wanted("", "Entry<string, int>"), "Shop.Map<TKey, TValue>.Entry")];

    for (searched, declared) in pairs {
        // Act
        let found = searched.matches(declared);

        // Assert
        assert_eq!(found, Some(false), "{searched:?} {declared}");
    }
}

/// A type of another namespace, with another number of type arguments or with a longer name is another one.
#[test]
fn matches_when_the_declaration_is_of_another_type_should_return_none() {
    // Arrange
    let pairs = [
        (wanted("Shop", "Order"), "Bank.Order"),
        (wanted("Shop", "Order"), "Shop.Outer.Order"),
        (wanted("Shop", "Box"), "Shop.Box<T>"),
        (wanted("Shop", "Box<string>"), "Shop.Box<TKey, TValue>"),
        (wanted("", "Order"), "Shop.PreOrder"),
        (wanted("", "Unknown type 0x12"), "Unknown"),
    ];

    for (searched, declared) in pairs {
        // Act
        let found = searched.matches(declared);

        // Assert
        assert_eq!(found, None, "{searched:?} {declared}");
    }
}
