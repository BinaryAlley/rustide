//! Unit tests for several texts in one argument.

use crate::{list_argument_item, split_list_argument};

/// Covers BUILD-072 and FINDFILES-081: spaces around texts and empty ones do not count, and one with a semicolon stands in double quotes.
#[test]
fn split_list_argument_when_texts_are_separated_should_return_each() {
    let cases: [(&str, &[&str]); 5] = [
        ("", &[]),
        (" ; ;", &[]),
        ("Shop.Core", &["Shop.Core"]),
        (" C:/My Shop/a.csproj ;Shop.Web; ", &["C:/My Shop/a.csproj", "Shop.Web"]),
        ("\"C:/a;b/c.csproj\" ; Shop.Web", &["C:/a;b/c.csproj", "Shop.Web"]),
    ];

    for (argument, expected) in cases {
        // Act
        let texts = split_list_argument(argument);

        // Assert
        assert_eq!(texts, Ok(expected.iter().map(|text| (*text).to_owned()).collect()), "argument: {argument}");
    }
}

/// Covers BUILD-072 and FINDFILES-081: quotes that make no sense are refused in a sentence.
#[test]
fn split_list_argument_when_a_quote_does_not_fit_should_say_so() {
    for (argument, expected) in [("Shop.Web;\"C:/a", "double quote"), ("\"C:/a\" b", "C:/a")] {
        // Act
        let result = split_list_argument(argument);

        // Assert
        assert!(result.as_ref().is_err_and(|reason| reason.contains(expected)), "argument: {argument}: {result:?}");
    }
}

/// Covers BUILD-072: what is written among others is read back as it was, and what could not be is not written.
#[test]
fn list_argument_item_when_split_again_should_be_the_same_text() {
    for text in ["Shop.Core", "C:/a;b/c.csproj", " at the ends ", "C:/a \"b\"/c.csproj"] {
        // Act
        let item = list_argument_item(text);

        // Assert
        let argument = format!("{};Shop.Web", item.unwrap_or_default());
        assert_eq!(split_list_argument(&argument), Ok([text, "Shop.Web"].map(str::to_owned).to_vec()));
    }
}

#[test]
fn list_argument_item_when_the_text_has_a_separator_and_a_quote_should_be_none() {
    for text in ["a;\"b\"", "\"a\""] {
        // Act
        let item = list_argument_item(text);

        // Assert
        assert_eq!(item, None, "text: {text}");
    }
}
