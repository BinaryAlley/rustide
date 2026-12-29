//! Unit tests for the names in a C# text that have a value while a program is paused (VARIABLES-101, VARIABLES-102).

use rustide_editor::NamedValueRoot;
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use super::{expression_at, named_value};

/// What a name has to be found as: the text of the expression, its names, and what the first of them stands for.
type Expected = Option<(&'static str, &'static [&'static str], NamedValueRoot)>;

/// Returns the text without its marks, and where the pointer (`$`) and the statement at which the program is paused (`^`) are in it.
fn without_marks(marked: &str) -> (String, ByteOffset, ByteOffset) {
    let position_of = |mark: char| {
        let before = marked.split(mark).next().unwrap_or_default();
        ByteOffset::new(before.chars().filter(|character| !"$^".contains(*character)).map(char::len_utf8).sum())
    };
    (marked.replace(['$', '^'], ""), position_of('$'), position_of('^'))
}

/// Asserts that the pointer finds `expected` in the class member or members `code`, in which `$` marks it and `^` the statement of the pause.
fn assert_found(case: &str, code: &str, expected: Expected) {
    // Arrange
    let (text, position, statement) = without_marks(&format!("class Cart {{ {code} }}"));
    let snapshot = TextSnapshot::new(&text, TextVersion::default());

    // Act
    let found = named_value(&snapshot, position, statement);

    // Assert
    let told = found.map(|value| (snapshot.text_in(value.range).unwrap_or_default().into_owned(), value.names, value.root));
    let wanted = expected.map(|(expression, names, root)| (expression.to_owned(), names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>(), root));
    assert_eq!(told, wanted, "case: {case}");
}

/// Returns `name` as the variable that it is expected to be found as.
#[expect(clippy::unnecessary_wraps, reason = "it stands among the expectations of cases that find nothing")]
fn variable(name: &'static str, names: &'static [&'static str]) -> Expected {
    Some((name, names, NamedValueRoot::Variable))
}

/// Covers VARIABLES-101: a variable and a parameter have a value wherever they stand, also where they are declared, and so has `this`.
#[test]
fn named_value_when_the_name_is_a_variable_should_return_it() {
    let cases = [
        ("a parameter in use", "void Add(int count) { ^Use($count); }"),
        ("a parameter where it is declared", "void Add(int $count) { ^Use(); }"),
        ("the last parameter of any number", "void Add(params int[] $count) { ^Use(); }"),
        ("a variable where it is declared", "void Add() { ^var $count = 1; }"),
        ("a variable that is given a value", "void Add() { int count; ^$count = 2; }"),
        ("the variable of a loop", "void Add() { foreach (var $count in all) { ^Use(); } }"),
        ("a caught exception", "void Add() { try { } catch (Error count) { ^Use($count); } }"),
        ("a variable of a pattern", "void Add(object one) { ^if (one is int count) { Use($count); } }"),
        ("a variable that a call gives", "void Add() { ^Get(out var count); Use($count); }"),
        ("a variable taken from a tuple", "void Add() { ^var (first, count) = Both(); Use($count); }"),
        ("a name with a mark that makes it one", "void Add(int count) { ^Use(@$count); }"),
        ("a variable that is called", "void Add(Action count) { ^$count(); }"),
        ("a variable behind a comment", "void Add(int count) { ^Use(/* the */ $count); }"),
    ];
    for (case, code) in cases {
        let expected = if code.contains('@') { variable("@count", &["count"]) } else { variable("count", &["count"]) };
        assert_found(case, code, expected);
    }
    assert_found("this", "void Add() { ^Use($this); }", variable("this", &["this"]));
    assert_found("what a setter gets", "int Count { set { ^count = $value; } }", variable("value", &["value"]));
    assert_found("the parameter of an indexer", "int this[int index] { get { ^return $index; } }", variable("index", &["index"]));
}

/// Covers VARIABLES-101: the name of a member goes with what stands before it, and the names before it have values of their own.
#[test]
fn named_value_when_the_name_is_behind_a_dot_should_return_all_before_it_too() {
    let cases = [
        ("a member", "void Add(Basket one) { ^Use(one.$Label); }", variable("one.Label", &["one", "Label"])),
        ("what it is a member of", "void Add(Basket one) { ^Use($one.Label); }", variable("one", &["one"])),
        ("in the middle", "void Add(Basket one) { ^Use(one.$Label.Length); }", variable("one.Label", &["one", "Label"])),
        ("a member of this", "void Add() { ^Use(this.$total); }", variable("this.total", &["this", "total"])),
        ("behind a question mark", "void Add(Basket one) { ^Use(one?.$Label); }", variable("one?.Label", &["one", "Label"])),
        ("behind two of them", "void Add(Basket one) { ^Use(one?.Label?.$Length); }", variable("one?.Label?.Length", &["one", "Label", "Length"])),
        ("behind one before", "void Add(Basket one) { ^Use(one?.Label.$Length); }", variable("one?.Label.Length", &["one", "Label", "Length"])),
        ("behind brackets and a mark", "void Add(Basket one) { ^Use((one)!.$Label); }", variable("(one)!.Label", &["one", "Label"])),
        ("behind a call", "void Add(Basket one) { ^Use(one.Get().$Label); }", None),
        ("behind an index", "void Add(Basket one) { ^Use(one[0].$Label); }", None),
        ("behind the parent class", "void Add() { ^Use(base.$Label); }", None),
    ];
    for (case, code, expected) in cases {
        assert_found(case, code, expected);
    }
}

/// Covers VARIABLES-101: what no variable around it is called is a member of the object.
#[test]
fn named_value_when_no_variable_has_the_name_should_return_a_member() {
    let member = |text: &'static str, names: &'static [&'static str]| Some((text, names, NamedValueRoot::Member));
    assert_found("a field", "int total; void Add() { ^Use($total); }", member("total", &["total"]));
    assert_found("a member of a field", "void Add() { ^Use(basket.$Label); }", member("basket.Label", &["basket", "Label"]));
    assert_found("another method has one", "void Set(int total) { } void Add() { ^Use($total); }", member("total", &["total"]));
    assert_found("an expression as body", "int Total => ^$total;", member("total", &["total"]));
}

/// Covers VARIABLES-101: names that name no value have none.
#[test]
fn named_value_when_the_name_stands_for_no_value_should_return_none() {
    let cases = [
        ("a type", "void Add($Basket one) { ^Use(one); }"),
        ("the type of a variable", "void Add() { ^$Basket one = null; }"),
        ("a created type", "void Add() { ^Use(new $Basket()); }"),
        ("a type that is tested", "void Add(object one) { ^Use(one as $Basket); }"),
        ("a type in a list", "void Add() { ^Use(new List<$Basket>()); }"),
        ("a method where it is declared", "void $Add() { ^Use(); }"),
        ("a local function where it is declared", "void Add() { ^Use(); void $Use() { } }"),
        ("an argument", "void Add(int count) { ^Use($count: 1); }"),
        ("an attribute", "[$Fact] void Add() { ^Use(); }"),
        ("what an attribute is given", "[Fact(Name = $count)] void Add(int count) { ^Use(); }"),
        ("a member in an initializer", "void Add(int count) { ^Use(new Basket { $count = 1 }); }"),
        ("a member of an object without a type", "void Add(int count) { ^Use(new { $count = 1 }); }"),
        ("a member in a copy", "void Add(Basket one, int count) { ^Use(one with { $count = 1 }); }"),
        ("a member in a pattern", "void Add(Basket one, int count) { ^Use(one is { $count: 1 }); }"),
        ("a label", "void Add(int count) { ^goto $count; count: Use(); }"),
        ("a name of a query", "void Add() { ^Use(from count in all where $count > 1 select count); }"),
        ("a comment", "void Add(int count) { ^Use(/* $count */ 1); }"),
        ("a text", "void Add(int count) { ^Use(\"$count\"); }"),
        ("a number", "void Add() { ^Use($1); }"),
        ("a call of another constructor", "Cart() : $this(1) { ^Use(); }"),
    ];
    for (case, code) in cases {
        assert_found(case, code, None);
    }
}

/// Covers VARIABLES-101: what an initializer, a query or a text with values takes from outside has a value.
#[test]
fn named_value_when_the_name_is_used_inside_of_another_expression_should_return_it() {
    let cases = [
        ("a value in an initializer", "void Add(int count) { ^Use(new Basket { Size = $count }); }"),
        ("a variable in a query", "void Add(int count) { ^Use(from one in all where one > $count select one); }"),
    ];
    for (case, code) in cases {
        assert_found(case, code, variable("count", &["count"]));
    }
}

/// Covers VARIABLES-101: a name between the braces of a text with values has a value.
#[test]
fn named_value_when_the_name_is_in_a_text_with_values_should_return_it() {
    // Arrange
    let text = "class Cart { void Add(int count) { Use($\"{count}\"); } }";
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let place = |piece: &str| ByteOffset::new(text.find(piece).expect("the text has the piece"));

    // Act
    let found = named_value(&snapshot, place("count}"), place("Use("));

    // Assert
    assert_eq!(found.map(|value| value.names), Some(vec!["count".to_owned()]));
}

/// Covers VARIABLES-102: a name has a value in the function of the pause, and in one inside of it unless that declares the name itself.
#[test]
fn named_value_when_the_name_is_in_another_function_should_return_it_only_when_it_is_the_same_variable() {
    let found = || variable("count", &["count"]);
    let cases = [
        ("another method", "void Set(int count) { Use($count); } void Add(int count) { ^Use(count); }", None),
        ("a function inside", "void Add(int count) { ^Use(() => Use($count)); }", found()),
        ("the parameter of a function inside", "void Add(int one) { ^Use(count => Use($count)); }", None),
        ("a function inside that has its own", "void Add(int count) { ^Use(); void Set() { int count = 1; Use($count); } }", None),
        ("paused inside, named inside", "void Add() { Use(count => { ^Use($count); }); }", found()),
        ("paused inside, taken from outside", "void Add(int count) { Use(() => { ^Use($count); }); }", found()),
        ("paused inside, named outside", "void Add(int count) { Use($count); Use(() => { ^Use(); }); }", None),
        ("paused in the body of a short function", "void Add() { Use(count => ^Use($count)); }", found()),
        ("the other accessor", "int Count { get { ^return 1; } set { int count = 1; Use($count); } }", None),
        ("a member outside of all functions", "int $count = 1; void Add() { ^Use(); }", None),
    ];
    for (case, code, expected) in cases {
        assert_found(case, code, expected);
    }
}

/// Covers VARIABLES-102: the statements of a file without a class are one function.
#[test]
fn named_value_when_the_statements_stand_in_no_class_should_return_their_variables() {
    // Arrange
    let text = "var count = 1;\nUse(count);\nclass Cart { void Add(int count) { Use(count + 1); } }\n";
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let place = |piece: &str| ByteOffset::new(text.find(piece).expect("the text has the piece"));

    // Act
    let outside = named_value(&snapshot, place("count);"), place("Use("));
    let inside = named_value(&snapshot, place("count + 1"), place("Use("));

    // Assert
    assert_eq!(outside.map(|value| (value.names, value.root)), Some((vec!["count".to_owned()], NamedValueRoot::Variable)));
    assert_eq!(inside, None);
}

/// Covers VARIABLES-101: broken code and places that are not in the text have no value, and code that is nested very deeply is read as any other.
#[test]
fn named_value_when_the_text_is_strange_should_return_nothing_wrong() {
    // Arrange
    let deep = format!("class Cart {{ void Add(int count) {{ Use({}count{}); }} }}", "(".repeat(20_000), ")".repeat(20_000));
    let snapshots = ["", "class Cart { void Add(int count) { Use(count", &deep].map(|text| TextSnapshot::new(text, TextVersion::default()));
    let end = ByteOffset::new(usize::MAX);

    for snapshot in snapshots {
        // Act
        let behind = named_value(&snapshot, end, end);
        let text = snapshot.text_in(ByteOffset::new(0)..snapshot.length()).unwrap_or_default().into_owned();
        let last = text.rfind("count").map(ByteOffset::new);
        let found = last.zip(text.find("Use(").map(ByteOffset::new)).and_then(|(position, statement)| named_value(&snapshot, position, statement));

        // Assert
        assert_eq!(behind, None);
        assert!(found.is_none_or(|value| value.names == ["count"]), "{} bytes", text.len());
    }
}

/// Covers VARIABLES-081 and VARIABLES-134: what is watched on a name is the expression that ends with it, with all that stands before it.
#[test]
fn expression_at_when_a_name_is_there_should_return_the_expression_that_ends_with_it() {
    let cases = [
        ("a variable", "Use($one);", Some("one")),
        ("a member", "Use(one.$Label);", Some("one.Label")),
        ("in the middle", "Use(one.$Label.Length);", Some("one.Label")),
        ("behind a call", "Use(one.Get(1).$Label);", Some("one.Get(1).Label")),
        ("behind an indexer", "Use(all[0].$Label);", Some("all[0].Label")),
        ("a method", "one.$Get(1);", Some("one.Get")),
        ("of this", "Use(this.$total);", Some("this.total")),
        ("behind a question mark", "Use(one?.$Label);", Some("one?.Label")),
        ("further behind it", "Use(one?.Label.$Length);", Some("one?.Label.Length")),
        ("behind two", "Use(one?.Label?.$Length);", Some("one?.Label?.Length")),
        ("behind one with an index", "Use(all?[0].$Label);", Some("all?[0].Label")),
        ("beside one", "Use(one?.Label, two.$Label);", Some("two.Label")),
        ("a name with a mark", "Use(@$one);", Some("@one")),
        ("a type", "$Basket two = null;", None),
        ("a keyword", "$return;", None),
        ("in a text", "Use(\"one $two\");", None),
        ("in a comment", "/* one.$Label */ Use();", None),
        ("where nothing is", "Use();$ ", None),
    ];
    for (case, code, expected) in cases {
        // Arrange
        let (text, position, _) = without_marks(&format!("class Cart {{ void Add() {{ {code} }} }}^"));
        let snapshot = TextSnapshot::new(&text, TextVersion::default());

        // Act
        let found = expression_at(&snapshot, position);

        // Assert
        let told = found.map(|range| snapshot.text_in(range).unwrap_or_default().into_owned());
        assert_eq!(told.as_deref(), expected, "case: {case}");
    }
}
