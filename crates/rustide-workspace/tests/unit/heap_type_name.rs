//! Unit tests for [`HeapTypeName`].

use proptest::prelude::*;

use crate::HeapTypeName;

/// Covers MEMPROF-053.
#[test]
fn from_told_when_the_name_can_be_read_should_write_it_as_in_c_sharp() {
    // Arrange
    let list = "System.Collections.Generic.List`1";
    let cases = [
        ("Shop.Order", "Order", "Shop", "Shop.Order"),
        ("Order", "Order", "", "Order"),
        ("System.String", "string", "System", "string"),
        ("System.Int32[]", "int[]", "System", "int[]"),
        ("Shop.String", "String", "Shop", "Shop.String"),
        ("Shop.Order[,,]", "Order[,,]", "Shop", "Shop.Order[,,]"),
        ("Shop.Order[*]", "Order[*]", "Shop", "Shop.Order[*]"),
        // One dimension on the outside, two on the inside.
        ("System.Int32[,][]", "int[][,]", "System", "int[][,]"),
        ("System.Byte*", "byte*", "System", "byte*"),
        ("System.Void**[]", "void**[]", "System", "void**[]"),
        ("System.Int32&", "int&", "System", "int&"),
        (&format!("{list}[System.String]"), "List<string>", "System.Collections.Generic", "System.Collections.Generic.List<string>"),
        (&format!("{list}[Shop.Order[]][]"), "List<Order[]>[]", "System.Collections.Generic", "System.Collections.Generic.List<Shop.Order[]>[]"),
        (&format!("A.Map`2[System.Int64,{list}[A.B]]"), "Map<long, List<B>>", "A", "A.Map<long, System.Collections.Generic.List<A.B>>"),
        ("A.Map`2[[System.Int32, Core, Version=1.0],[A.B, Shop]]", "Map<int, B>", "A", "A.Map<int, A.B>"),
        // The runtime leaves out the type around, but not its arguments.
        ("Entry[System.String,System.Int32][]", "Entry<string, int>[]", "", "Entry<string, int>[]"),
        ("A.Outer`1+Middle+Inner`2[A.X,A.Y,A.Z]", "Outer<X>.Middle.Inner<Y, Z>", "A", "A.Outer<A.X>.Middle.Inner<A.Y, A.Z>"),
        ("Shop.Report+<Shop.IStock.Count>d__3", "Report.<Shop.IStock.Count>d__3", "Shop", "Shop.Report.<Shop.IStock.Count>d__3"),
        ("<>c__DisplayClass5_0", "<>c__DisplayClass5_0", "", "<>c__DisplayClass5_0"),
        (r"Shop.Odd\,Name\[\]", "Odd,Name[]", "Shop", "Shop.Odd,Name[]"),
        ("Größe.Maß", "Maß", "Größe", "Größe.Maß"),
    ];

    for (told, name, namespace, full_name) in cases {
        // Act
        let read = HeapTypeName::from_told(told);

        // Assert
        assert_eq!((read.name(), read.namespace(), read.full_name()), (name, namespace, full_name), "{told}");
    }
}

/// Covers MEMPROF-053 and MEMPROF-124: a program can give its types any names.
#[test]
fn from_told_when_the_name_cannot_be_read_should_leave_it_as_it_is() {
    // Arrange
    let cut: String = format!("A.Map`2[{}", "A.Deep`1[".repeat(600)).chars().take(4_095).chain(['…']).collect();
    let deep = format!("{}A.B{}", "A.Deep`1[".repeat(200), "]".repeat(200));
    let cases = [
        "",
        ".",
        "Shop.",
        "A.List`1",
        "A.List`1[",
        "A.List`1[A.B",
        "A.List`1[A.B]]",
        "A.List`1[A.B,]",
        "A.List`1[A.B][A.C]",
        "A.List`1[[A.B, Shop]",
        "A.Map`2[A.B]",
        "A.Outer`1+Inner`1[A.X]",
        "A.Order[,",
        "A.Order[,*]",
        "A.Order]",
        "A.B,A.C",
        "[A.B]",
        "A.Order[]x",
        "A.List`99999999999999999999999[A.B",
        "Shop.Odd\\",
        &cut,
        &deep,
    ];

    for told in cases {
        // Act
        let read = HeapTypeName::from_told(told);

        // Assert
        assert_eq!((read.name(), read.namespace(), read.full_name()), (told, "", told));
    }
}

/// Covers MEMPROF-045 and MEMPROF-053: what the events and a dump tell of the same type becomes the same name.
#[test]
fn as_in_events_when_a_dump_tells_the_types_around_should_be_the_name_from_the_events() {
    for (from_dump, from_events) in [
        ("System.Collections.Generic.Dictionary`2+Entry[System.String,System.Int32]", "Entry[System.String,System.Int32]"),
        ("Shop.Outer+Inner", "Inner"),
        ("Shop.Outer+Inner[]", "Inner[]"),
        ("System.Collections.Generic.List`1[Shop.Outer+Inner]", "System.Collections.Generic.List`1[Inner]"),
        ("Shop.Order", "Shop.Order"),
        ("not [a name", "not [a name"),
    ] {
        // Act
        let names = [from_dump, from_events].map(HeapTypeName::as_in_events);

        // Assert
        assert_eq!(names[0], names[1], "{from_dump}");
    }
    assert_ne!(HeapTypeName::as_in_events("Shop.Order"), HeapTypeName::as_in_events("Store.Order"));
}

proptest! {
    #[test]
    fn from_told_when_the_name_is_anything_should_not_be_much_longer(told in "[A-C.+`0-2\\[\\],*&<>\\\\ é]{0,64}") {
        // Act
        let read = HeapTypeName::from_told(&told);

        // Assert
        // A comma gets a space behind it, and nothing else grows.
        prop_assert!(read.full_name().len() <= told.len().saturating_mul(2) && read.name().len() <= read.full_name().len());
        prop_assert_eq!(read.name().is_empty(), told.is_empty());
    }
}
