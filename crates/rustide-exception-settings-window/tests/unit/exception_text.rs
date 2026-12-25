use super::*;

/// Returns an exception of the type `full_type_name` with the text `message` and the exceptions `inner` inside it.
fn details(full_type_name: &str, message: Option<&str>, inner: Vec<ExceptionDetails>) -> ExceptionDetails {
    ExceptionDetails {
        type_name: String::new(),
        full_type_name: full_type_name.to_owned(),
        message: message.map(ToOwned::to_owned),
        stack_trace: "   at Shop.App.Program.Main()".to_owned(),
        source: "Shop.App".to_owned(),
        formatted_description: String::new(),
        evaluate_name: "$exception".to_owned(),
        inner,
    }
}

/// Returns the pause at an exception with `details`, for the reason `break_mode`.
fn thrown(break_mode: ExceptionBreakMode, details: ExceptionDetails) -> ThrownException {
    ThrownException { id: String::new(), description: String::new(), break_mode, details }
}

/// Covers DEBUGRUN-061: the heading says whether the exception is unhandled, unhandled in the user's code, or only thrown, and DEBUGRUN-062: a pause at a
/// checked type is told apart.
#[test]
fn of_exception_when_the_debugger_says_why_it_paused_should_have_the_heading_for_it() {
    let cases = [
        (ExceptionBreakMode::Unhandled, "Exception Unhandled", false),
        (ExceptionBreakMode::UserUnhandled, "Exception Unhandled in User Code", false),
        (ExceptionBreakMode::Always, "Exception Thrown", true),
        (ExceptionBreakMode::Never, "Exception Thrown", false),
    ];
    for (break_mode, heading, is_checked) in cases {
        // Act
        let text = ExceptionText::of_exception(&thrown(break_mode, details("Shop.App.CartException", None, Vec::new())));

        // Assert
        assert_eq!((text.heading, text.is_type_checked), (heading, is_checked), "{break_mode:?}");
    }
}

/// Covers DEBUGRUN-125: the type and the message, then each inner exception in a line of its own, from the outermost to the innermost; an exception without a
/// message is told by its type. Copy Details has the module and the stack trace of each.
#[test]
fn of_exception_when_there_are_inner_ones_should_tell_them_from_the_outermost_to_the_innermost() {
    // Arrange
    let innermost = details("System.FormatException", None, Vec::new());
    let middle = details("Shop.App.PriceException", Some("no price"), vec![innermost]);
    let outermost = details("Shop.App.CartException", Some("the cart is broken"), vec![middle]);

    // Act
    let text = ExceptionText::of_exception(&thrown(ExceptionBreakMode::Unhandled, outermost));

    // Assert
    let expected =
        "Shop.App.CartException: 'the cart is broken'\nInner exception: Shop.App.PriceException: 'no price'\nInner exception: System.FormatException";
    assert_eq!(text.parts, [expected]);
    assert_eq!(text.parts.first().and_then(|part| part.get(..text.bold_length)), Some("Shop.App.CartException:"));
    assert_eq!((text.type_name.as_deref(), text.module.as_deref()), (Some("Shop.App.CartException"), Some("Shop.App")));
    assert_eq!(text.listed_as, TypeName::parse("Shop.App.CartException").ok());
    assert_eq!((text.details.matches("Module: Shop.App").count(), text.details.matches("   at Shop.App.Program.Main()").count()), (3, 3), "{}", text.details);
    assert!(text.details.starts_with("Shop.App.CartException: 'the cart is broken'\n"), "{}", text.details);
}

/// Covers DEBUGRUN-125 and DEBUGRUN-083: line breaks stay, other control characters become spaces and marks that turn the direction of writing go, in the text
/// and in what is copied. A type with such characters cannot be mistaken for one of the list.
#[test]
fn of_exception_when_the_program_chose_hostile_texts_should_clean_them() {
    // Arrange
    let hostile = details("Shop\u{202e}.App\nCart", Some("one\r\ntwo\rthree\u{2028}four\u{7}five\u{2066}six\u{61c}"), Vec::new());

    // Act
    let text = ExceptionText::of_exception(&thrown(ExceptionBreakMode::Always, hostile));

    // Assert
    let expected = "Shop.App Cart: 'one\ntwo\nthree\nfour fivesix'";
    assert_eq!(text.parts, [expected]);
    assert!(text.details.starts_with(expected), "{}", text.details);
    assert_eq!((text.type_name.as_deref(), text.listed_as), (Some("Shop.App Cart"), None));
}

/// Covers DEBUGRUN-125: a long text comes in parts of at most 4,096 characters which together are all of it, also when a character takes several bytes.
#[test]
fn of_exception_when_the_text_is_long_should_split_it_into_parts_without_losing_anything() {
    for (length, part_count) in [(PART_LENGTH - 6, 1), (PART_LENGTH - 5, 2), (PART_LENGTH * 3, 4)] {
        // Arrange
        let message = "\u{e4}".repeat(length);

        // Act
        let text = ExceptionText::of_exception(&thrown(ExceptionBreakMode::Always, details("AB", Some(&message), Vec::new())));

        // Assert
        assert_eq!(text.parts.len(), part_count, "{length}");
        assert!(text.parts.iter().all(|part| part.chars().count() <= PART_LENGTH), "{length}");
        assert_eq!(text.parts.concat(), format!("AB: '{message}'"), "{length}");
    }
}

/// Covers DEBUGRUN-125: without a type the message stands alone, and there is no type to check.
#[test]
fn of_exception_when_the_type_is_empty_should_tell_only_the_message() {
    // Act
    let text = ExceptionText::of_exception(&thrown(ExceptionBreakMode::Always, details("", Some("lost"), Vec::new())));

    // Assert
    assert_eq!((text.parts.concat(), text.bold_length, text.type_name), ("'lost'".to_owned(), 0, None));
}

/// Covers DEBUGRUN-125: when the debugger did not tell the exception, the text is its reason and below it what it said of the pause, in one line.
#[test]
fn of_reason_when_the_debugger_did_not_tell_should_say_why_and_what_it_said_of_the_pause() {
    for (pause_text, expected) in [(Some("Shop.App.CartException\nthe cart"), "It is too long.\nShop.App.CartException the cart"), (None, "It is too long.")] {
        // Act
        let text = ExceptionText::of_reason("It is too long.", pause_text);

        // Assert
        assert_eq!((text.heading, text.parts.concat().as_str(), text.details.as_str()), ("Exception Thrown", expected, expected));
        assert_eq!((text.type_name, text.module, text.listed_as, text.is_type_checked), (None, None, None, false));
        assert_eq!(text.reason.as_deref(), Some("It is too long."));
    }
}
