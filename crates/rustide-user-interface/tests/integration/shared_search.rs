//! Integration tests for [`SharedSearch`]: what one feature searched for is there for the next (FINDFILES-007, QUICKFIND-005).

use std::{cell::Cell, fs, rc::Rc, time::Duration};

use gpui::{App, TestAppContext};
use rustide_commands::{CommandArguments, CommandOrigin, Guarded};
use rustide_text_search::{SearchOption, TextQuery};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, Setting, SettingsRegistry, SharedSearch, StatusMessage};

/// Covers QUICKFIND-005 and AGENTS.md rule 60: every feature that searches registers the settings, whichever of them are there.
#[test]
fn register_when_several_features_call_it_should_register_the_settings_once() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let results = context.update(|app| [SharedSearch::register(app), SharedSearch::register(app)]);

    // Assert
    let names: Vec<&str> = context.read(SettingsRegistry::settings).into_iter().map(|(name, _)| name).collect();
    assert_eq!(results, [Ok(()), Ok(())]);
    let expected = [
        "find-in-files.earlier-texts",
        "find-in-files.match-case",
        "find-in-files.match-whole-word",
        "find-in-files.use-regular-expressions",
        "find.fill-from-editor",
        "find.show-informational-messages",
        "find.show-warning-messages",
    ];
    assert_eq!(names, expected);
}

/// A setting of something else with the name of a shared one is a mistake that is told.
#[test]
fn register_when_a_name_is_taken_should_return_it() {
    // Arrange
    let context = TestAppContext::single();
    let taken = Setting { name: "find-in-files.match-case", default: 1_u32, description: "Something else." };

    // Act
    let results = context.update(|app| (SettingsRegistry::register(app, &taken), SharedSearch::register(app)));

    // Assert
    assert_eq!(results, (Ok(()), Err("find-in-files.match-case")));
}

/// Covers FINDFILES-007: the text and each option are kept on their own, and an option changes no other.
#[test]
fn last_query_when_texts_and_options_were_kept_should_return_the_last_ones() {
    // Arrange
    let context = TestAppContext::single();
    let query = |text: &str, on: Option<SearchOption>| TextQuery {
        text: text.to_owned(),
        should_match_case: on == Some(SearchOption::MatchCase),
        should_match_whole_word: on == Some(SearchOption::MatchWholeWord),
        should_use_expressions: on == Some(SearchOption::UseRegularExpressions),
    };
    let at_first = context.update(|app| SharedSearch::register(app).map(|()| SharedSearch::last_query(app).into_open()));

    // Act
    let after_texts = context.update(|app| {
        for text in ["Cart", "Item"] {
            SharedSearch::keep_text(app, text);
        }
        SharedSearch::last_query(app).into_open()
    });
    let after_options = SearchOption::ALL.map(|option| {
        context.update(|app| {
            SharedSearch::keep_options(app, &query("not kept", None));
            SharedSearch::keep_option(app, option, true);
            SharedSearch::last_query(app).into_open()
        })
    });

    // Assert
    assert_eq!(at_first, Ok(Some(query("", None))));
    assert_eq!(after_texts, Some(query("Item", None)));
    assert_eq!(after_options, SearchOption::ALL.map(|option| Some(query("Item", Some(option)))));
    assert_eq!(context.read(SharedSearch::earlier_texts).texts(), ["Item", "Cart"]);
}

/// Covers QUICKFIND-042 and FINDFILES-064: what a command names replaces that part of the query, and the rest stays.
#[test]
fn query_with_when_arguments_name_some_parts_should_change_only_those() {
    // Arrange
    let context = TestAppContext::single();
    let query = TextQuery { text: "cart".to_owned(), should_match_case: true, should_match_whole_word: false, should_use_expressions: true };
    let cases = [
        (CommandArguments::default(), query.clone()),
        (CommandArguments::default().with("text", ""), TextQuery { text: String::new(), ..query.clone() }),
        (
            CommandArguments::default().with("matchCase", "false").with("matchWholeWord", "true"),
            TextQuery { should_match_case: false, should_match_whole_word: true, ..query.clone() },
        ),
        (CommandArguments::default().with("useRegularExpressions", "false"), TextQuery { should_use_expressions: false, ..query.clone() }),
    ];

    for (arguments, expected) in cases {
        // Act
        let changed = context.read(|app| SharedSearch::query_with(app, Guarded::open(query.clone()), &arguments));

        // Assert
        assert_eq!(changed, Ok(Guarded::open(expected)), "{arguments:?}");
    }
}

/// Covers AGENTS.md rule 40 for the error: an option is either on or off, and the message names the one that is neither.
#[test]
fn query_with_when_an_option_is_neither_on_nor_off_should_name_it() {
    for option in SearchOption::ALL {
        for value in ["", "yes", "True", "1"] {
            // Arrange
            let context = TestAppContext::single();
            let query = TextQuery { text: "cart".to_owned(), should_match_case: false, should_match_whole_word: false, should_use_expressions: false };

            // Act
            let arguments = CommandArguments::default().with(option.name(), value);
            let refused = context.read(|app| SharedSearch::query_with(app, Guarded::open(query), &arguments));

            // Assert
            assert!(refused.as_ref().is_err_and(|message| message.contains(option.name())), "{value}: {refused:?}");
        }
    }
}

/// Covers QUICKFIND-042: what the commands say they take is what is read.
#[test]
fn parameters_when_given_should_all_be_read() {
    // Arrange
    let context = TestAppContext::single();
    let query = Guarded::open(TextQuery { text: "cart".to_owned(), should_match_case: false, should_match_whole_word: false, should_use_expressions: false });
    let names = SharedSearch::PARAMETERS.map(|parameter| parameter.name);

    // Act
    let changed = names.map(|name| context.read(|app| SharedSearch::query_with(app, query.clone(), &CommandArguments::default().with(name, "true"))));

    // Assert
    assert!(changed.iter().all(|outcome| outcome.as_ref().is_ok_and(|read| *read != query)), "{names:?}: {changed:?}");
    assert_eq!(names[1..], SearchOption::ALL.map(SearchOption::name));
}

/// Covers QUICKFIND-040 and FINDFILES-077: each kind of message reaches the status bar unless its own setting is off, and nothing else depends on it.
#[test]
fn inform_and_warn_when_a_setting_is_off_should_leave_out_only_that_kind_of_message() {
    for (shows_information, shows_warnings) in [(true, true), (true, false), (false, true), (false, false)] {
        // Arrange
        let context = TestAppContext::single();
        let said = |say: fn(&mut App, &'static str)| {
            context.update(|app| {
                StatusMessage::set(app, "before");
                say(app, "after");
                StatusMessage::text(app) == "after"
            })
        };
        context.update(|app| {
            SharedSearch::register(app).expect("nothing is registered yet");
            SettingsRegistry::set(app, &SharedSearch::SHOW_INFORMATIONAL_MESSAGES, shows_information);
            SettingsRegistry::set(app, &SharedSearch::SHOW_WARNING_MESSAGES, shows_warnings);
        });

        // Act
        let said_both = (said(SharedSearch::inform), said(SharedSearch::warn));

        // Assert
        assert_eq!(said_both, (shows_information, shows_warnings));
    }
}

#[test]
fn fills_from_editor_when_the_user_chose_should_return_the_choice() {
    // Arrange
    let context = TestAppContext::single();
    context.update(SharedSearch::register).expect("nothing is registered yet");
    let before = context.read(SharedSearch::fills_from_editor);

    // Act
    context.update(|app| SettingsRegistry::set(app, &SharedSearch::FILL_FROM_EDITOR, false));

    // Assert
    assert_eq!((before, context.read(SharedSearch::fills_from_editor)), (true, false));
}

/// Covers QUICKFIND-013: what was said about one search is taken back for the next, but not what somebody else has said since.
#[test]
fn take_message_back_when_a_search_said_something_should_only_take_that_back() {
    // Arrange
    let context = TestAppContext::single();
    context.update(SharedSearch::register).expect("the settings are registered");
    let ways: [fn(&mut App, &'static str); 2] = [SharedSearch::inform, SharedSearch::warn];

    for say in ways {
        // Act
        let left = [None, Some("Saved")].map(|since| {
            context.update(|app| {
                say(app, "About the search.");
                if let Some(message) = since {
                    StatusMessage::set(app, message);
                }
                SharedSearch::take_message_back(app);
                StatusMessage::text(app)
            })
        });

        // Assert
        assert_eq!(left, [StatusMessage::READY, "Saved"]);
    }
}

/// A text that was selected in a sensitive output.
const SECRET: &str = "token7413";

/// Returns [`SECRET`], guarded.
fn secret() -> Guarded<String> {
    Guarded::new(SECRET.to_owned(), Some(&READ_PROGRAM_OUTPUT))
}

/// Covers DEBUGRUN-082: a guarded text is the last search, but never among those that are remembered, and whoever shows the last search is told of it.
#[test]
fn keep_text_when_the_text_is_guarded_should_not_remember_it() {
    // Arrange
    let context = TestAppContext::single();
    context.update(SharedSearch::register).expect("nothing is registered yet");
    let changes = Rc::new(Cell::new(0_u32));
    let counted = Rc::clone(&changes);
    context.update(|app| app.observe_global::<SettingsRegistry>(move |_| counted.set(counted.get().saturating_add(1))).detach());
    context.update(|app| SharedSearch::keep_text(app, "Cart"));
    let before = changes.get();

    // Act
    context.update(|app| SharedSearch::keep_text(app, secret()));
    let last = context.read(SharedSearch::last_query);
    let texts = context.read(SharedSearch::earlier_texts);
    let told = changes.get();
    context.update(|app| SharedSearch::keep_text(app, "Cart"));

    // Assert
    assert_eq!((last.unguarded().text.as_str(), last.needs()), (SECRET, secret().needs()));
    assert_eq!(texts.texts(), ["Cart"]);
    assert!(told > before, "nobody was told of the new last search");
    assert_eq!(context.read(SharedSearch::last_query).into_open().map(|query| query.text), Some("Cart".to_owned()));
}

/// Covers DEBUGRUN-082: an agent that names no text would search for the withheld one, so it is refused with the words that name the permission, whatever else
/// it says. With a text of its own, or with the permission, it searches.
#[test]
fn query_with_when_the_last_text_is_kept_from_the_agent_should_refuse_it() {
    // Arrange
    let context = TestAppContext::single();
    context.update(SharedSearch::register).expect("nothing is registered yet");
    context.update(|app| SharedSearch::keep_text(app, secret()));
    let query_of_agent = |names_on: &[&'static str], arguments: CommandArguments| {
        let names_on = names_on.iter().copied().collect();
        context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| {
                SharedSearch::query_with(agent_app, SharedSearch::last_query(agent_app), &arguments)
            })
        })
    };

    // Act
    let refused = query_of_agent(&[], CommandArguments::default().with("matchCase", "maybe"));
    let with_own_text = query_of_agent(&[], CommandArguments::default().with("text", "Cart"));
    let allowed = query_of_agent(&[READ_PROGRAM_OUTPUT.name], CommandArguments::default());

    // Assert
    assert!(refused.as_ref().is_err_and(|message| message.contains(READ_PROGRAM_OUTPUT.name)), "{refused:?}");
    assert_eq!(with_own_text.map(|query| query.into_open().map(|open| open.text)), Ok(Some("Cart".to_owned())));
    assert_eq!(allowed.map(|query| query.unguarded().text.clone()), Ok(SECRET.to_owned()));
}

/// Covers DEBUGRUN-082: a text that a person only changes is still that of the output, and something else is not. An agent learns nothing from what it types.
#[test]
fn with_typed_text_when_the_text_was_guarded_should_stay_so_until_it_is_another() {
    // Arrange
    let context = TestAppContext::single();
    let cases =
        [("token7413", true), ("token741", true), ("oken7413", true), ("token7413!", true), ("my token7413", true), ("t", false), ("Cart", false), ("", false)];

    for (typed, expected) in cases {
        // Act
        let of_person = context.read(|app| SharedSearch::with_typed_text(app, &secret(), typed.to_owned()));
        let of_agent = context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| {
                SharedSearch::with_typed_text(agent_app, &secret(), typed.to_owned())
            })
        });

        // Assert
        assert_eq!((of_person.unguarded().as_str(), !of_person.needs().is_empty()), (typed, expected), "{typed}");
        assert_eq!(of_agent, Guarded::open(typed.to_owned()), "{typed}");
    }
}

/// Covers DEBUGRUN-082: what a search says about a guarded text is as guarded as the text, and is taken back like every other message.
#[test]
fn warn_when_the_message_is_guarded_should_tell_an_agent_nothing_of_it() {
    // Arrange
    let context = TestAppContext::single();
    context.update(SharedSearch::register).expect("nothing is registered yet");
    context.update(|app| StatusMessage::set(app, "Saved"));

    // Act
    context.update(|app| SharedSearch::warn(app, secret().map(|text| format!("{text} was not found."))));
    let of_agent = context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| StatusMessage::text_for_reader(agent_app))
    });
    let of_person = context.read(StatusMessage::text_for_reader);
    context.update(SharedSearch::take_message_back);

    // Assert
    assert_eq!((of_agent.as_ref(), of_person.as_ref()), ("Saved", "token7413 was not found."));
    assert_eq!(context.read(StatusMessage::text), StatusMessage::READY);
}

/// Covers DEBUGRUN-082: the settings file holds the texts that were searched for, and nothing of one that was guarded, also after Rustide has ended.
#[test]
fn keep_text_when_the_text_is_guarded_should_leave_it_out_of_the_settings_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let context = TestAppContext::single();
    context.update(|app| {
        SettingsRegistry::start(app, Some(folder.path().to_path_buf()));
        SharedSearch::register(app).expect("nothing is registered yet");
    });
    context.run_until_parked();

    // Act
    for text in [Guarded::open("Cart".to_owned()), secret(), Guarded::open("Shop".to_owned()), secret()] {
        context.update(|app| SharedSearch::keep_text(app, text));
        context.run_until_parked();
        context.executor().advance_clock(Duration::from_secs(10));
        context.run_until_parked();
    }

    // Assert
    let written = fs::read_to_string(folder.path().join("settings.json")).expect("the settings were written");
    assert!(written.contains("Cart") && written.contains("Shop"), "{written}");
    assert!(!written.contains(SECRET), "{written}");
}

/// Covers DEBUGRUN-082: what goes into a box out of a sensitive output is withheld again when a person comes back to it from something else, and a text of an
/// agent never is, so that the agent learns nothing from what it types.
#[test]
fn take_typed_text_when_a_withheld_text_comes_back_should_guard_it_for_a_person_only() {
    // Arrange
    let context = TestAppContext::single();
    let other = Guarded::open("shop".to_owned());
    let before_noting = context.update(|app| SharedSearch::take_typed_text(app, &other, SECRET.to_owned()));
    context.update(|app| {
        SharedSearch::note_withheld(app, &other);
        SharedSearch::note_withheld(app, &secret());
    });

    // Act
    let changed = context.update(|app| SharedSearch::take_typed_text(app, &secret(), "txyz".to_owned()));
    let come_back = [SECRET, "TXYZ"].map(|text| context.update(|app| SharedSearch::take_typed_text(app, &other, text.to_owned())));
    let without_noting = context.read(|app| SharedSearch::with_typed_text(app, &other, SECRET.to_owned()));
    let of_agent = context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| {
            SharedSearch::take_typed_text(agent_app, &other, SECRET.to_owned())
        })
    });
    let unchanged = context.update(|app| SharedSearch::take_typed_text(app, &Guarded::open(SECRET.to_owned()), SECRET.to_owned()));

    // Assert
    assert_eq!([&before_noting, &of_agent, &unchanged], [&Guarded::open(SECRET.to_owned()); 3]);
    assert_eq!(changed.needs(), secret().needs());
    assert_eq!(come_back.map(|text| text.needs().clone()), [secret().needs().clone(), secret().needs().clone()]);
    assert_eq!(without_noting, secret());
}

/// Covers DEBUGRUN-082 (Why a command failed): a person learns what is wrong with a guarded text as with any other, and an agent only which permission it
/// needs.
#[test]
fn pattern_of_when_a_guarded_text_is_no_expression_should_tell_only_the_person_why() {
    // Arrange
    let context = TestAppContext::single();
    let query =
        |text: Guarded<String>| text.map(|text| TextQuery { text, should_match_case: false, should_match_whole_word: false, should_use_expressions: true });
    let (open, guarded) = (query(Guarded::open("cart(".to_owned())), query(secret().with_value("cart(".to_owned())));

    // Act
    let of_open = context.update(|app| SharedSearch::pattern_of(app, &open).err());
    let of_person = context.update(|app| SharedSearch::pattern_of(app, &guarded).err());
    let of_agent = context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| SharedSearch::pattern_of(agent_app, &guarded).err())
    });

    // Assert
    assert!(of_open.is_some(), "the text is an expression");
    assert_eq!(of_person, of_open);
    assert!(of_agent.as_ref().is_some_and(|words| words.contains(READ_PROGRAM_OUTPUT.name)) && of_agent != of_open, "{of_agent:?}");
}
