//! Integration tests for [`NewText`]: what one feature replaced with is there for the next (FINDFILES-007, QUICKFIND-024).

use gpui::TestAppContext;
use rustide_commands::CommandArguments;
use rustide_text_search::{ReplacementText, TextQuery};
use rustide_user_interface::{NewText, Setting, SettingsRegistry};

/// The most characters that a new text has.
const MOST_CHARACTERS: usize = 10_000;

/// Returns a new text.
fn new_text(text: &str, should_preserve_case: bool) -> NewText {
    NewText { text: text.to_owned(), should_preserve_case }
}

/// Covers AGENTS.md rule 60: every feature that replaces registers the settings, whichever of them are there.
#[test]
fn register_when_several_features_call_it_should_register_the_settings_once() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let results = context.update(|app| [NewText::register(app), NewText::register(app)]);

    // Assert
    let names: Vec<&str> = context.read(SettingsRegistry::settings).into_iter().map(|(name, _)| name).collect();
    assert_eq!(results, [Ok(()), Ok(())]);
    assert_eq!(names, ["find-in-files.earlier-new-texts", "find-in-files.new-text", "find-in-files.preserve-case"]);
}

/// A setting of something else with the name of a shared one is a mistake that is told.
#[test]
fn register_when_a_name_is_taken_should_return_it() {
    // Arrange
    let context = TestAppContext::single();
    let taken = Setting { name: "find-in-files.preserve-case", default: 1_u32, description: "Something else." };

    // Act
    let results = context.update(|app| (SettingsRegistry::register(app, &taken), NewText::register(app)));

    // Assert
    assert_eq!(results, (Ok(()), Err("find-in-files.preserve-case")));
}

/// Covers FINDFILES-007: the text and Preserve case are kept on their own, and an empty text is kept without joining the earlier ones.
#[test]
fn chosen_last_when_texts_and_preserve_case_were_kept_should_return_the_last_ones() {
    // Arrange
    let context = TestAppContext::single();
    let at_first = context.update(|app| NewText::register(app).map(|()| NewText::chosen_last(app)));

    // Act
    let chosen = context.update(|app| {
        new_text("Sum", true).keep(app);
        let after_both = NewText::chosen_last(app);
        NewText::keep_text(app, "");
        let after_text = NewText::chosen_last(app);
        NewText::keep_preserve_case(app, false);
        [after_both, after_text, NewText::chosen_last(app)]
    });

    // Assert
    assert_eq!(at_first, Ok(new_text("", false)));
    assert_eq!(chosen, [new_text("Sum", true), new_text("", true), new_text("", false)]);
    assert_eq!(context.read(NewText::earlier_texts).texts(), ["Sum"]);
}

/// Covers QUICKFIND-025: an agent has to give the new text, which can be empty, and can leave out Preserve case.
#[test]
fn from_arguments_when_called_should_need_the_text_only() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| NewText::register(app).map(|()| NewText::keep_preserve_case(app, true))).expect("the settings are free");
    let given = |pairs: &[(&'static str, &str)]| pairs.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
    let cases = [
        (given(&[("newText", "Sum")]), Ok(new_text("Sum", true))),
        (given(&[("newText", ""), ("preserveCase", "false")]), Ok(new_text("", false))),
        (given(&[("preserveCase", "true")]), Err("newText is missing. An empty one deletes what is found.".to_owned())),
        (given(&[("newText", "Sum"), ("preserveCase", "maybe")]), Err("preserveCase is either true or false.".to_owned())),
    ];

    for (arguments, expected) in cases {
        // Act
        let read = context.read(|app| NewText::from_arguments(&arguments, app));

        // Assert
        assert_eq!(read, expected, "{arguments:?}");
    }
}

/// Covers FINDFILES-057: a new text has a limit, counted in characters.
#[test]
fn check_when_the_text_is_at_the_limit_should_accept_it_and_no_longer_one() {
    // Act
    let results = [MOST_CHARACTERS, MOST_CHARACTERS + 1].map(|count| new_text(&"\u{e9}".repeat(count), false).check());

    // Assert
    assert_eq!(results, [Ok(()), Err("The new text has more than 10000 characters.".to_owned())]);
}

/// Covers FINDFILES-058: whether the new text can name groups follows from the query.
#[test]
fn for_query_when_expressions_are_on_or_off_should_take_that_over() {
    for should_use_expressions in [false, true] {
        // Arrange
        let query = TextQuery { text: "Total".to_owned(), should_match_case: false, should_match_whole_word: false, should_use_expressions };

        // Act
        let replacement = new_text("$0", true).for_query(&query);

        // Assert
        assert_eq!(replacement, ReplacementText { text: "$0".to_owned(), should_use_expressions, should_preserve_case: true });
    }
}
