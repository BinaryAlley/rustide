//! Integration tests for the command that answers the open question and the `shell.question` state, without a window (QUESTION-060 to QUESTION-067).

use std::{path::PathBuf, rc::Rc};

use gpui::{App, TestAppContext};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{ANSWER_QUESTION, CommandDispatcher, Question, QuestionItem, QuestionService, StateRegistry, register_question_commands};
use serde_json::{Value, json};

use crate::asked_questions::{
    AskedQuestions, DELETE, ENABLE_ALL, QUESTION_STATE, SAVE, answer_arguments, give_answer, label_of, many_items, question_of, question_part, question_state,
};

/// A command of the tests that asks a question before it does anything.
const ASKING: CommandId = CommandId::new("test.ask");

/// Registers [`ASKING`], which asks a question of the kind [`DELETE`] through `asked`.
fn register_asking_command(app: &mut App, asked: &AskedQuestions) -> Result<(), CommandError> {
    let asked = asked.clone();
    let ask = Rc::new(move |_: &CommandArguments, handler_app: &mut App| {
        let question = Question { origin: CommandDispatcher::origin(handler_app), ..question_of(&DELETE) };
        asked.ask("command", question, handler_app).map(drop).map_err(|error| error.to_string())
    });
    CommandDispatcher::register(app, Command::new(ASKING, "Ask"), Some(ask))
}

/// Covers QUESTION-060: without a question the state has the same fields, all null or empty.
#[test]
fn read_when_no_question_is_open_should_show_every_field_null_or_empty() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let nothing = json!({
        "id": null, "kind": null, "title": null, "question": null, "note": null, "answers": [], "isUserOnly": null, "causedBy": null,
        "items": [], "itemCount": 0, "firstItem": 0, "comparison": null,
    });

    // Act
    let before = question_state(&context);

    // Assert
    assert!(context.read(|app| StateRegistry::is_long(app, QUESTION_STATE)), "LONGSTATE-001: its list can be long");
    assert_eq!(before, nothing);
    let id = context.update(|app| asked.ask("it", question_of(&SAVE), app)).expect("no question is open");
    give_answer(&context, id, "cancel");
    assert_eq!(question_state(&context), nothing, "nothing of the last question is left");
}

/// Covers QUESTION-060, QUESTION-013, QUESTION-014 and QUESTION-062.
#[test]
fn read_when_a_question_is_open_should_show_all_a_person_sees_and_what_an_agent_needs() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let question = Question {
        kind: DELETE.id,
        origin: CommandOrigin::Agent(None),
        title: "Delete Files".into(),
        text: "These 2 files will be deleted.".into(),
        items: vec![QuestionItem::new("a.txt"), QuestionItem::new("b.txt").with_detail("unsaved edits").with_path(PathBuf::from("folder/b.txt"))],
        note: Some("Unsaved edits are lost for good.".into()),
        // The buttons stand in the order of the kind, whatever the order of the labels.
        labels: vec![("cancel", "Cancel".into()), ("delete-unsaved", "Delete".into())],
    };

    // Act
    let id = context.update(|app| asked.ask("it", question, app)).expect("no question is open");

    // Assert
    let expected = json!({
        "id": id.get(),
        "kind": "test.delete",
        "title": "Delete Files",
        "question": "These 2 files will be deleted.",
        "note": "Unsaved edits are lost for good.",
        "answers": [
            {
                "id": "delete-unsaved", "label": "Delete", "isDefault": false, "isWayOut": false,
                "permissions": ["Delete Files", "Discard Unsaved Work"], "canAgentGive": false,
            },
            { "id": "cancel", "label": "Cancel", "isDefault": true, "isWayOut": true, "permissions": [], "canAgentGive": true },
        ],
        "isUserOnly": false,
        "causedBy": "agent",
        "items": [{ "text": "a.txt", "detail": null, "path": null }, { "text": "b.txt", "detail": "unsaved edits", "path": "folder/b.txt" }],
        "itemCount": 2,
        "firstItem": 0, "comparison": null,
    });
    assert_eq!(question_state(&context), expected);
}

/// Covers QUESTION-060 and QUESTION-066.
#[test]
fn read_when_only_the_user_may_answer_should_say_so_and_offer_an_agent_no_answer() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");

    // Act
    context.update(|app| asked.ask("it", question_of(&ENABLE_ALL), app)).expect("no question is open");

    // Assert
    let state = question_state(&context);
    assert_eq!(state.get("isUserOnly"), Some(&json!(true)));
    let can_agent_give: Vec<Option<&Value>> =
        state.get("answers").and_then(Value::as_array).into_iter().flatten().map(|answer| answer.get("canAgentGive")).collect();
    assert_eq!(can_agent_give, [Some(&json!(false)), Some(&json!(false))], "not even the way out: {state}");
}

/// Covers QUESTION-060 and QUESTION-065.
#[test]
fn read_when_questions_have_different_causes_should_name_each() {
    for (origin, expected) in [(CommandOrigin::User, "user"), (CommandOrigin::Agent(None), "agent"), (CommandOrigin::Rustide, "rustide")] {
        // Arrange
        let context = TestAppContext::single();
        let asked = AskedQuestions::register(&context).expect("nothing is registered yet");

        // Act
        context.update(|app| asked.ask("it", Question { origin, ..question_of(&SAVE) }, app)).expect("no question is open");

        // Assert
        assert_eq!(question_state(&context).get("causedBy"), Some(&json!(expected)));
    }
}

/// Covers QUESTION-060, QUESTION-013 and LONGSTATE-010 to LONGSTATE-013: every item can be read, in parts.
#[test]
fn read_when_the_question_has_10000_items_should_return_the_part_asked_for_and_the_count_of_all() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    context.update(|app| asked.ask("it", Question { items: many_items(10_000), ..question_of(&DELETE) }, app)).expect("no question is open");
    let cases = [(0, 200, 200, "file 0"), (9_999, 5, 1, "file 9999"), (4_000, 5_000, 1_000, "file 4000")];

    for (start, count, expected_count, expected_first) in cases {
        // Act
        let part = question_part(&context, start, count);

        // Assert
        assert_eq!(part.get("items").and_then(Value::as_array).map(Vec::len), Some(expected_count), "start: {start}");
        assert_eq!(part.pointer("/items/0/text"), Some(&json!(expected_first)), "start: {start}");
        assert_eq!((part.get("itemCount"), part.get("firstItem")), (Some(&json!(10_000)), Some(&json!(start))));
        assert_eq!(part.get("answers"), question_state(&context).get("answers"), "the other fields are in every part");
    }
    assert_eq!(question_part(&context, 10_000, 5).get("items"), Some(&json!([])));
    assert_eq!(question_state(&context).get("items").and_then(Value::as_array).map(Vec::len), Some(200), "LONGSTATE-011");
}

/// Every character that changes the direction of writing.
const DIRECTION_CHANGING: &str = "\u{61C}\u{200E}\u{200F}\u{202A}\u{202B}\u{202C}\u{202D}\u{202E}\u{2066}\u{2067}\u{2068}\u{2069}";

/// Covers QUESTION-068 and the edge case of names with line breaks and control characters: one line, with a replacement character for each.
#[test]
fn read_when_an_items_name_has_characters_that_disguise_it_should_replace_each() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let cases = [
        ("a line feed", "a\nb", "a\u{FFFD}b"),
        ("a carriage return and a line feed", "a\r\nb", "a\u{FFFD}\u{FFFD}b"),
        ("a tab, a NUL and an escape", "\t\0\u{1B}", "\u{FFFD}\u{FFFD}\u{FFFD}"),
        ("line breaks of Unicode", "a\u{85}b\u{2028}c\u{2029}", "a\u{FFFD}b\u{FFFD}c\u{FFFD}"),
        ("a name that reads as another one", "invoice\u{202E}txt.exe", "invoice\u{FFFD}txt.exe"),
        ("nothing to replace", "é 𝄞 שלום مرحبا.cs", "é 𝄞 שלום مرحبا.cs"),
    ];
    let all_replaced = "\u{FFFD}".repeat(DIRECTION_CHANGING.chars().count());
    let cases = cases.into_iter().chain([("every change of direction", DIRECTION_CHANGING, all_replaced.as_str())]).collect::<Vec<_>>();
    let items = cases.iter().map(|(_, text, _)| QuestionItem::new(*text).with_detail(*text)).collect();

    // Act
    context.update(|app| asked.ask("it", Question { items, ..question_of(&DELETE) }, app)).expect("no question is open");

    // Assert
    let state = question_state(&context);
    for (index, (case, _, expected)) in cases.iter().enumerate() {
        assert_eq!(state.pointer(&format!("/items/{index}/text")), Some(&json!(expected)), "case: {case}");
        assert_eq!(state.pointer(&format!("/items/{index}/detail")), Some(&json!(expected)), "case: {case}");
    }
}

/// Covers QUESTION-068: the texts are as safe as the names, and only the question and the note have lines.
#[test]
fn read_when_the_texts_have_characters_that_disguise_them_should_keep_only_the_line_breaks_of_question_and_note() {
    // Arrange
    let fields = [("title", false), ("question", true), ("note", true)];
    let cases = [
        ("a line feed", "a\nb", "a\u{FFFD}b", "a\nb"),
        ("a carriage return and a line feed", "a\r\nb", "a\u{FFFD}\u{FFFD}b", "a\r\nb"),
        ("a tab, a NUL, an escape and a delete", "\t\0\u{1B}\u{7F}a", "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}a", "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}a"),
        ("changes of direction", "a\u{202E}b\u{2067}c\u{200F}", "a\u{FFFD}b\u{FFFD}c\u{FFFD}", "a\u{FFFD}b\u{FFFD}c\u{FFFD}"),
        ("nothing to replace", "é 𝄞 שלום", "é 𝄞 שלום", "é 𝄞 שלום"),
    ];

    for (case, text, as_one_line, as_lines) in cases {
        let context = TestAppContext::single();
        let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let question = Question { title: text.into(), text: text.into(), note: Some(text.into()), ..question_of(&DELETE) };

        // Act
        context.update(|app| asked.ask("it", question, app)).expect("no question is open");

        // Assert
        let state = question_state(&context);
        for (field, has_lines) in fields {
            assert_eq!(state.get(field), Some(&json!(if has_lines { as_lines } else { as_one_line })), "case: {case}: {field}");
        }
    }
}

/// Covers QUESTION-061 and QUESTION-067: the command answers without a window.
#[test]
fn answer_question_when_the_answer_is_one_of_the_question_should_give_it_and_close_the_question() {
    for answer in ["save", "dont-save", "cancel"] {
        // Arrange
        let context = TestAppContext::single();
        let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let id = context.update(|app| asked.ask("it", question_of(&SAVE), app)).expect("no question is open");

        // Act
        let outcome = give_answer(&context, id, answer);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{answer}");
        assert_eq!(asked.answers(), [("it", answer)]);
        assert_eq!(question_state(&context).get("id"), Some(&Value::Null), "{answer}");
        assert!(context.windows().is_empty(), "QUESTION-067: there is no dialog without a window");
    }
}

/// Covers QUESTION-061 and QUESTION-051: whatever does not fit the open question is refused, and nothing changes.
#[test]
fn answer_question_when_the_arguments_do_not_fit_the_open_question_should_fail_and_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let earlier = context.update(|app| asked.ask("earlier", question_of(&SAVE), app)).expect("no question is open");
    give_answer(&context, earlier, "cancel");
    let labels = vec![("save", label_of("save")), ("cancel", label_of("cancel"))];
    let open = context.update(|app| asked.ask("open", Question { labels, ..question_of(&SAVE) }, app)).expect("the earlier question is closed");
    let before = question_state(&context);
    let (id, earlier_id, later_id) = (open.to_string(), earlier.to_string(), (open.get() + 1).to_string());
    let cases = [
        ("the number of an earlier question", answer_arguments(&earlier_id, "save")),
        ("a number that no question has had", answer_arguments(&later_id, "save")),
        ("no number", CommandArguments::default().with("answer", "save")),
        ("no answer", CommandArguments::default().with("question", id.as_str())),
        ("neither", CommandArguments::default()),
        ("an empty number", answer_arguments("", "save")),
        ("a word", answer_arguments("the open one", "save")),
        ("a negative number", answer_arguments("-1", "save")),
        ("a sign", answer_arguments(&format!("+{id}"), "save")),
        ("a space", answer_arguments(&format!(" {id}"), "save")),
        ("a fraction", answer_arguments(&format!("{id}.0"), "save")),
        ("a number that is too large", answer_arguments("18446744073709551616", "save")),
        ("the kind instead of the number", answer_arguments(SAVE.id, "save")),
        ("an answer that the kind does not have", answer_arguments(&id, "delete")),
        ("an answer that was left out of this question", answer_arguments(&id, "dont-save")),
        ("the label instead of the id", answer_arguments(&id, "SAVE")),
        ("an answer with a space", answer_arguments(&id, "save ")),
        ("an empty answer", answer_arguments(&id, "")),
        ("an argument the command does not take", answer_arguments(&id, "save").with("force", "true")),
    ];

    for (case, arguments) in cases {
        // Act
        let outcome = context.update(|app| CommandDispatcher::run(ANSWER_QUESTION, &arguments, app));
        context.run_until_parked();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {outcome:?}");
        assert_eq!(question_state(&context), before, "case: {case}");
        assert_eq!(asked.answers(), [("earlier", "cancel")], "case: {case}");
    }
}

/// Covers QUESTION-061 and QUESTION-065.
#[test]
fn answer_question_when_no_question_is_open_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let id = context.update(|app| asked.ask("it", question_of(&SAVE), app)).expect("no question is open");
    give_answer(&context, id, "save");

    for number in [id.to_string(), "0".to_owned(), "1".to_owned()] {
        // Act
        let outcome = context.update(|app| CommandDispatcher::run(ANSWER_QUESTION, &answer_arguments(&number, "cancel"), app));

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{number}: {outcome:?}");
    }
    assert_eq!(asked.answers(), [("it", "save")], "whoever answers first decides");
}

/// Covers QUESTION-064 and QUESTION-036: the result of a command that asked names the question, and that of the next one says which is open.
#[test]
fn run_when_the_command_asks_should_say_that_a_question_is_open_with_its_number() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    context.update(|app| register_asking_command(app, &asked)).expect("the id is new");
    let run = || context.update(|app| CommandDispatcher::run(ASKING, &CommandArguments::default(), app));

    // Act
    let outcome = run();
    let while_open = run();

    // Assert
    let CommandOutcome::Asked { question } = outcome else { panic!("the command asked: {outcome:?}") };
    let state = question_state(&context);
    assert_eq!((state.get("id"), state.get("causedBy")), (Some(&json!(question)), Some(&json!("user"))));
    let names_it = matches!(&while_open, CommandOutcome::Failed { message } if message.contains(&question.to_string()) && message.contains("Delete Files"));
    assert!(names_it, "{while_open:?}");
    assert_eq!(question_state(&context), state);
}

/// Covers QUESTION-022 and QUESTION-064: an answer that leads to the next question did nothing yet either.
#[test]
fn answer_question_when_the_feature_asks_again_should_say_that_a_question_is_open() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let first = context
        .update(|app| {
            QuestionService::ask(app, question_of(&DELETE), move |_, answer_app| {
                asked.ask("again", question_of(&DELETE), answer_app).expect("the first question is closed");
            })
        })
        .expect("no question is open");

    // Act
    let outcome = give_answer(&context, first, "delete");

    // Assert
    let state = question_state(&context);
    assert!(state.get("id").is_some_and(|id| !id.is_null() && *id != json!(first.get())), "{state}");
    assert_eq!(Some(outcome), state.get("id").and_then(Value::as_u64).map(|question| CommandOutcome::Asked { question }));
}

/// Covers QUESTION-061 and ADR 0006, point 2: the command never counts as harmless by itself.
#[test]
fn register_question_commands_when_called_should_register_the_command_once_with_access_that_depends_on_the_question() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let results = [context.update(register_question_commands), context.update(register_question_commands)];

    // Assert
    assert_eq!(results.first(), Some(&Ok(())));
    assert!(matches!(results.get(1), Some(Err(CommandError::DuplicateId { .. }))), "{results:?}");
    let command = context.read(|app| CommandDispatcher::command(app, ANSWER_QUESTION)).expect("the command is registered");
    assert_eq!(command.id.as_str(), "window.answer-question");
    assert!(matches!(command.agent_access, AgentAccess::DependsOnState { .. }), "{:?}", command.agent_access);
    let parameters: Vec<(&str, bool)> = command.parameters.iter().map(|parameter| (parameter.name, parameter.is_required)).collect();
    assert_eq!(parameters, [("question", true), ("answer", true)]);
}
