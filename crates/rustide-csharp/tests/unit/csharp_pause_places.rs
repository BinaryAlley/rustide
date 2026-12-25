//! Unit tests for the places at which a C# program can pause (BREAKPOINT-003, BREAKPOINT-016).

use rustide_text::{TextSnapshot, TextVersion};

use super::pause_places;

/// Returns the texts of the places in `text`, in order.
fn places_in(text: &str) -> Vec<String> {
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let places = pause_places(&snapshot).unwrap_or_default();
    places.into_iter().map(|place| snapshot.text_in(place).unwrap_or_default().into_owned()).collect()
}

/// Returns the texts of the places in a method with the body `body`, without the braces of the method.
fn places_in_method(body: &str) -> Vec<String> {
    let mut places = places_in(&format!("class Cart {{ void Add() {{ {body} }} }}"));
    assert_eq!(places.first().map(String::as_str), Some("{"), "body: {body}");
    assert_eq!(places.last().map(String::as_str), Some("}"), "body: {body}");
    places.remove(0);
    places.pop();
    places
}

/// Covers BREAKPOINT-016: a simple statement is a place from its first letter to its semicolon.
#[test]
fn pause_places_when_statements_are_simple_should_return_each_whole() {
    // Arrange
    let statements = [
        "Count(1);",
        "count += 1;",
        "return;",
        "throw new Error();",
        "int count = 1;",
        "var (first, second) = Both();",
        "yield return 1;",
        "yield break;",
        "await Save();",
        "using var file = Open();",
    ];

    for statement in statements {
        // Act
        let places = places_in_method(statement);

        // Assert
        assert_eq!(places, [statement]);
    }
}

/// Covers BREAKPOINT-016: of a statement that holds others only the head is a place, and the others are places of their own.
#[test]
fn pause_places_when_statements_hold_others_should_return_their_heads_and_what_they_hold() {
    // Arrange
    let cases: [(&str, &[&str]); 13] = [
        ("if (a > (1)) { b(); } else c();", &["if (a > (1))", "{", "b();", "}", "c();"]),
        ("if (a) b(); else if (c) d();", &["if (a)", "b();", "if (c)", "d();"]),
        ("while (a) b();", &["while (a)", "b();"]),
        ("do { b(); } while (a);", &["{", "b();", "}", "while (a);"]),
        ("for (int i = 0; i < 3; i++) b();", &["for (int i = 0; i < 3; i++)", "b();"]),
        ("foreach (var line in lines) b();", &["foreach (var line in lines)", "b();"]),
        ("switch (a) { case 1: b(); break; default: return; }", &["switch (a)", "b();", "break;", "return;"]),
        ("lock (a) b();", &["lock (a)", "b();"]),
        ("using (var a = b()) c();", &["using (var a = b())", "c();"]),
        (
            "try { a(); } catch (Error e) when (e.Is) { b(); } finally { c(); }",
            &["{", "a();", "}", "catch (Error e) when (e.Is)", "{", "b();", "}", "{", "c();", "}"],
        ),
        ("again: a();", &["a();"]),
        ("a(b => c(b), d => { e(); });", &["a(b => c(b), d => { e(); });", "c(b)", "{", "e();", "}"]),
        ("int Inner(int a) => a + 1; void Other() { b(); }", &["a + 1", "{", "b();", "}"]),
    ];

    for (body, expected) in cases {
        // Act
        let places = places_in_method(body);

        // Assert
        assert_eq!(places, expected, "body: {body}");
    }
}

/// Covers BREAKPOINT-016: members with code of their own are places.
#[test]
fn pause_places_when_members_have_code_should_return_it() {
    // Arrange
    let cases: [(&str, &[&str]); 8] = [
        ("int count = 1;", &["int count = 1;"]),
        ("[Old] static int count = 1;", &["static int count = 1;"]),
        ("int Count => count;", &["count"]),
        ("int Count { get => count; set { count = value; } }", &["count", "{", "count = value;", "}"]),
        ("int Count { get; } = Start();", &["Start()"]),
        ("public Cart(int a) { }", &["public Cart(int a)", "{", "}"]),
        ("Cart() : base(1) { }", &["base(1)", "{", "}"]),
        ("int Add(int a) => a;", &["a"]),
    ];

    for (member, expected) in cases {
        // Act
        let places = places_in(&format!("class Cart {{ {member} }}"));

        // Assert
        assert_eq!(places, expected, "member: {member}");
    }
}

/// Covers BREAKPOINT-016: nothing runs at a declaration without a value, a comment or a directive.
#[test]
fn pause_places_when_nothing_runs_should_return_none() {
    // Arrange
    let texts = [
        "",
        "using System;\n// a comment\nnamespace Shop;",
        "class Cart { int count; const int Limit = 3; int Count { get; set; } }",
        "interface ICart { void Add(); }",
        "enum Kind { Small = 1 }",
    ];

    for text in texts {
        // Act
        let places = places_in(text);

        // Assert
        assert!(places.is_empty(), "text: {text}, places: {places:?}");
    }
    assert_eq!(places_in_method("int count; const int Limit = 3; ;"), Vec::<String>::new());
}

/// Covers BREAKPOINT-016 for a program without a class, whose statements stand in the file itself.
#[test]
fn pause_places_when_statements_stand_in_the_file_should_return_them() {
    // Arrange
    let text = "using System;\nvar cart = new Cart();\ncart.Add();\n";

    // Act
    let places = places_in(text);

    // Assert
    assert_eq!(places, ["var cart = new Cart();", "cart.Add();"]);
}

/// A file can hold what nobody would write: neither broken code nor code that is nested deeply may stop the search or end Rustide.
#[test]
fn pause_places_when_code_is_broken_or_nested_deeply_should_return_what_is_there() {
    // Arrange
    let deep = format!("class Cart {{ void Add() {{ {}a();{} }} }}", "{".repeat(20_000), "}".repeat(20_000));
    let broken = "class Cart { void Add() { a(); if ( ";

    // Act
    let of_deep = places_in(&deep);
    let of_broken = places_in(broken);

    // Assert
    assert!(of_deep.iter().any(|place| place == "a();"), "{} places", of_deep.len());
    assert!(of_broken.iter().any(|place| place == "a();"), "{of_broken:?}");
}
