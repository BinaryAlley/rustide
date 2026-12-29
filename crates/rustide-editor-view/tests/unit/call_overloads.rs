//! Unit tests for [`overload_for`] and [`current_parameter`].

use rustide_editor::{ArgumentName, ArgumentPlace, ArgumentSign};
use rustide_language::{CallInformation, CallOverload, CallParameter};
use rustide_text::ByteOffset;

use super::{current_parameter, overload_for};

/// Returns an overload with parameters of the names `names`, separated by blanks. One with `*` behind it takes all arguments from its place on.
fn overload(names: &str) -> CallOverload {
    let parameter = |name: &str| CallParameter {
        name: name.trim_end_matches('*').to_owned(),
        parts: Vec::new(),
        takes_rest: name.ends_with('*'),
        documentation: Vec::new(),
    };
    CallOverload {
        before_parameters: Vec::new(),
        parameters: names.split_whitespace().map(parameter).collect(),
        after_parameters: Vec::new(),
        documentation: Vec::new(),
    }
}

/// Returns a call of `overloads`.
fn call(overloads: &[&str], is_attribute: bool) -> CallInformation {
    let overloads = overloads.iter().map(|names| overload(names)).collect();
    CallInformation { start: ByteOffset::new(0), open: ByteOffset::new(3), is_attribute, called: None, overloads }
}

/// Returns the place with the caret in argument `index` of `arguments`, which are separated by blanks: `name:`, `Name=`, or anything else without a name.
fn place(arguments: &str, index: usize) -> ArgumentPlace {
    let name_of = |argument: &str| {
        let named = |sign| Some(ArgumentName { text: argument.trim_end_matches([':', '=']).to_owned(), sign });
        if argument.ends_with(':') {
            named(ArgumentSign::Colon)
        } else if argument.ends_with('=') {
            named(ArgumentSign::Equals)
        } else {
            None
        }
    };
    ArgumentPlace { index, names: arguments.split_whitespace().map(name_of).collect() }
}

/// Covers PARAMINFO-009 and PARAMINFO-015.
#[test]
fn overload_for_when_arguments_are_given_should_return_the_shown_one_or_the_first_that_fits() {
    // Arrange
    let adds = ["name", "name count", "name count washed"];
    let cases = [
        ("no argument", call(&adds, false), "", 0, 0),
        ("one argument", call(&adds, false), "1", 0, 0),
        ("two arguments", call(&adds, false), "1 2", 0, 1),
        ("the chosen one fits", call(&adds, false), "1", 2, 2),
        ("the chosen one does not fit", call(&adds, false), "1 2 3", 1, 2),
        ("too many arguments", call(&adds, false), "1 2 3 4", 1, 1),
        ("the last takes the rest", call(&["a", "a b*"], false), "1 2 3 4", 0, 1),
        ("a named argument", call(&adds, false), "count:", 0, 1),
        ("a name that no overload has", call(&adds, false), "color:", 0, 0),
        ("a property of an attribute", call(&["text", "text level"], true), "1 Author=", 0, 0),
        ("an assignment", call(&["text", "text level"], false), "1 author=", 0, 1),
    ];

    for (case, call, arguments, shown, expected) in cases {
        // Act
        let overload = overload_for(&call, &place(arguments, 0), shown);

        // Assert
        assert_eq!(overload, expected, "case: {case}");
    }
}

/// Covers PARAMINFO-007 and PARAMINFO-015.
#[test]
fn current_parameter_when_the_caret_is_in_an_argument_should_return_its_parameter() {
    // Arrange
    let cases = [
        ("nothing yet", "name count", false, "", 0, Some(0)),
        ("the second", "name count", false, "1 2", 1, Some(1)),
        ("one too many", "name count", false, "1 2 3", 2, None),
        ("no parameters", "", false, "", 0, None),
        ("the rest", "between names*", false, "1 2 3 4", 3, Some(1)),
        ("a named one", "name count", false, "count:", 0, Some(1)),
        ("a name that is not there", "name count", false, "color:", 0, None),
        ("a property of an attribute", "text level", true, "1 Author=", 1, None),
        ("an assignment", "text level", false, "1 author=", 1, Some(1)),
    ];

    for (case, names, is_attribute, arguments, index, expected) in cases {
        // Act
        let current = current_parameter(&overload(names), is_attribute, &place(arguments, index));

        // Assert
        assert_eq!(current, expected, "case: {case}");
    }
}
