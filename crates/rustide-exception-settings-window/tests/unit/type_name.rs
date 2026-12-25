use proptest::proptest;

use super::*;

/// Covers DEBUGRUN-066: a name is taken as the debugger reads it, without the spaces around it and with a dot before a nested type.
#[test]
fn parse_when_the_text_is_a_name_should_return_it_as_the_debugger_reads_it() {
    let longest = "a".repeat(MAXIMUM_NAME_LENGTH);
    let cases = [
        ("Shop.App.CartException", "Shop.App.CartException"),
        ("  Shop.App.CartException\n", "Shop.App.CartException"),
        ("Shop.App.Cart+EmptyException", "Shop.App.Cart.EmptyException"),
        ("Shop.App.Wrapped`1", "Shop.App.Wrapped`1"),
        ("_Exception2", "_Exception2"),
        ("Geschäft.Fehler", "Geschäft.Fehler"),
        (&longest, &longest),
    ];
    for (text, expected) in cases {
        // Act
        let name = TypeName::parse(text);

        // Assert
        assert_eq!(name.map(String::from), Ok(expected.to_owned()), "{text}");
    }
}

/// Covers DEBUGRUN-066: a text that is no name is refused with the reason, also one that would say something else to the debugger.
#[test]
fn parse_when_the_text_is_no_name_should_say_why() {
    let too_long = "a".repeat(MAXIMUM_NAME_LENGTH + 1);
    let cases = [
        ("", TypeNameError::Empty),
        (" \t", TypeNameError::Empty),
        (&too_long, TypeNameError::TooLong),
        ("!System.Exception", TypeNameError::WrongStart { found: '!' }),
        ("2Exception", TypeNameError::WrongStart { found: '2' }),
        ("*", TypeNameError::WrongStart { found: '*' }),
        ("System.Exception System.IO.IOException", TypeNameError::WrongCharacter { found: ' ' }),
        ("Shop.App.Wrapped<int>", TypeNameError::WrongCharacter { found: '<' }),
        ("Shop\nApp", TypeNameError::WrongCharacter { found: '\n' }),
    ];
    for (text, expected) in cases {
        // Act
        let name = TypeName::parse(text);

        // Assert
        assert_eq!(name, Err(expected), "{text}");
    }
}

/// Covers DEBUGRUN-066: the reasons are whole sentences that name what is wrong.
#[test]
fn type_name_error_when_shown_should_say_what_is_wrong() {
    // Act
    let shown = [TypeNameError::Empty, TypeNameError::TooLong, TypeNameError::WrongStart { found: '!' }, TypeNameError::WrongCharacter { found: ',' }]
        .map(|error| error.to_string());

    // Assert
    assert!(shown.iter().all(|text| text.ends_with('.')), "{shown:?}");
    let named = ["missing", "512", "\"!\"", "\",\""];
    assert!(shown.iter().zip(named).all(|(text, part)| text.contains(part)), "{shown:?}");
}

proptest! {
    /// Whatever is typed, a name that is taken has nothing in it that ends it for the debugger, and is taken again as it is.
    #[test]
    fn parse_when_given_any_text_should_return_only_names_that_stay_the_same(text in ".{0,80}") {
        if let Ok(name) = TypeName::parse(&text) {
            assert!(!name.as_str().contains(['!', ',', '+']) && !name.as_str().contains(char::is_whitespace), "{name}");
            assert_eq!(TypeName::parse(name.as_str()), Ok(name));
        }
    }
}
