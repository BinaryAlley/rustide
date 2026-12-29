//! Integration tests for the box about the parameters of a call: when it is asked for, what it shows and when it goes (specs/editor/parameter-info.md),
//! driven through commands and read through the state, as automation does.

use std::{fs, sync::Arc};

use rustide_commands::{CommandAvailability, CommandOutcome};
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_language::{CallInformation, CallOverload, CallParameter, DescriptionPart, LanguageServiceError, fixtures::FakeLanguageService};
use rustide_text::ByteOffset;
use rustide_user_interface::{GroupPlace, OptionsEntry, StateRegistry, StatusMessage, register_options_entry};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peeking_fixture_on, run_peek},
};

/// The setting that opens the box while arguments are typed.
pub(crate) const SHOW_WHILE_TYPING: &str = "parameter-info.show-while-typing";

/// The command that opens the box.
pub(crate) const OPEN: &str = "edit.parameter-info";

/// The command that closes the box.
const CLOSE: &str = "parameter-info.close";

/// The command that shows the next overload.
const NEXT: &str = "parameter-info.next-overload";

/// The command that shows the previous overload.
const PREVIOUS: &str = "parameter-info.previous-overload";

/// A file of our own with a line that has only its indentation, behind which the tests type. On an empty line typing would add the indentation first.
pub(crate) const SHOP: &str = "class Shop\n{\n    \n    void Close() { }\n}\n";

/// Where that line ends.
pub(crate) const BODY: usize = 17;

/// Returns a part with `text` and no color.
fn part(text: &str) -> Vec<DescriptionPart> {
    vec![DescriptionPart { text: text.to_owned(), classification: None }]
}

/// Returns an overload of `name` with the parameters `parameters`, of which one with `*` behind it takes all arguments from its place on.
fn overload(name: &str, parameters: &[&str]) -> CallOverload {
    let parameter = |text: &&str| {
        let plain_name = text.trim_end_matches('*');
        CallParameter {
            name: plain_name.to_owned(),
            parts: part(&format!("int {plain_name}")),
            takes_rest: text.ends_with('*'),
            documentation: part(&format!("The {plain_name}.")),
        }
    };
    CallOverload {
        before_parameters: part(&format!("void {name}(")),
        parameters: parameters.iter().map(parameter).collect(),
        after_parameters: part(")"),
        documentation: part(&format!("Takes {}.", parameters.len())),
    }
}

/// Returns the call of `name` that begins `start` bytes behind [`BODY`] and has its bracket directly behind the name.
pub(crate) fn call(name: &str, start: usize, overloads: &[&[&str]]) -> CallInformation {
    let start = BODY + start;
    let overloads = overloads.iter().map(|parameters| overload(name, parameters)).collect();
    CallInformation { start: ByteOffset::new(start), open: ByteOffset::new(start + name.len()), is_attribute: false, called: None, overloads }
}

/// The overloads of `Add` in the tests.
pub(crate) const ADD: &[&[&str]] = &[&["name"], &["name", "count"], &["name", "count", "washed"]];

/// Returns a language that knows `Add` at the beginning of the line and the call of `Twice` that is its second argument in `Add(1, Twice(`.
fn service_with_nested_calls() -> FakeLanguageService {
    let service = FakeLanguageService::default();
    service.describe_call(call("Add", 0, ADD), ')');
    service.describe_call(call("Twice", 7, &[&["number"], &["number", "times"]]), ')');
    service
}

/// Opens [`SHOP`] with the caret at [`BODY`] and the language of `service`.
///
/// # Errors
///
/// Returns why the file could not be opened.
fn open(service: FakeLanguageService) -> Result<(EditorFixture, Arc<FakeLanguageService>), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(service);
    fixture.classify_csharp_semantically_with(&service);
    fixture.register_structure_provider(|path| path.extension().is_some_and(|extension| extension == "cs"), Arc::new(FakeStructureProvider));
    fixture.open("Shop.cs", SHOP)?;
    fixture.run("editor.set-selection", &[("anchor", &BODY.to_string())]);
    Ok((fixture, service))
}

/// Returns the box, as automation reads it, or text when the state says nothing about it.
fn shown(fixture: &EditorFixture) -> Value {
    fixture.state().get("parameterInfo").cloned().unwrap_or_else(|| json!("missing"))
}

/// Returns the signature that the box shows, and the index of the bold parameter, or `None` while no box is open.
fn shown_signature(fixture: &EditorFixture) -> Option<(String, Option<u64>)> {
    let state = shown(fixture);
    let index = state.get("shownOverload")?.as_u64()?;
    let signature = state.pointer(&format!("/overloads/{index}/signature"))?.as_str()?.to_owned();
    Some((signature, state.get("currentParameter").and_then(Value::as_u64)))
}

/// Returns what [`shown_signature`] finds for the overload of `name` with `parameters` and the parameter at `current` in bold.
fn signature(name: &str, parameters: &[&str], current: Option<u64>) -> (String, Option<u64>) {
    let parameters = parameters.iter().map(|parameter| format!("int {parameter}")).collect::<Vec<_>>().join(", ");
    (format!("void {name}({parameters})"), current)
}

/// Covers PARAMINFO-001, PARAMINFO-006 and PARAMINFO-013.
#[test]
fn insert_text_when_a_bracket_is_typed_behind_a_method_should_open_the_box() {
    // Arrange
    let (fixture, service) = open(service_with_nested_calls()).expect("the file opens");

    // Act
    fixture.type_text("Add");
    let before = (shown(&fixture), service.call_requests().len());
    fixture.type_text("(");

    // Assert
    assert_eq!(before, (Value::Null, 0));
    let state = shown(&fixture);
    let parameter = |name: &str| json!({ "name": name, "text": format!("int {name}"), "documentation": format!("The {name}.") });
    assert_eq!(
        state.pointer("/overloads/1"),
        Some(&json!({ "signature": "void Add(int name, int count)", "parameters": [parameter("name"), parameter("count")], "documentation": "Takes 2." }))
    );
    assert_eq!((state.get("start"), state.get("open")), (Some(&json!(BODY)), Some(&json!(BODY + 3))));
    assert_eq!((state.get("shownOverload"), state.get("currentParameter")), (Some(&json!(0)), Some(&json!(0))));
    let asked: Vec<_> = service.call_requests().into_iter().map(|(_, snapshot, caret, typed)| (snapshot.to_text(), caret.get(), typed)).collect();
    assert_eq!(asked, [(SHOP.replacen("{\n    \n", "{\n    Add(\n", 1), BODY + 4, Some('('))]);
}

/// Covers PARAMINFO-007, PARAMINFO-009 and PARAMINFO-012: the bold parameter and the overload follow the keys without an answer.
#[test]
fn insert_text_when_arguments_are_typed_should_follow_them_at_once() {
    // Arrange
    let (fixture, service) = open(service_with_nested_calls()).expect("the file opens");
    fixture.type_text("Add(");
    service.hold_calls();
    let cases = [
        ("1", Some(signature("Add", ADD[0], Some(0)))),
        (",", Some(signature("Add", ADD[1], Some(1)))),
        ("2", Some(signature("Add", ADD[1], Some(1)))),
        (",", Some(signature("Add", ADD[2], Some(2)))),
        ("3,", Some(signature("Add", ADD[2], None))),
    ];

    for (typed, expected) in cases {
        // Act
        fixture.type_text(typed);

        // Assert
        assert_eq!(shown_signature(&fixture), expected, "after `{typed}`");
    }
}

/// Covers PARAMINFO-007: moving the caret back goes back to the earlier parameter, and all arguments of the last one belong to it.
#[test]
fn caret_when_it_moves_between_the_arguments_should_change_the_parameter() {
    // Arrange
    let service = FakeLanguageService::default();
    service.describe_call(call("Join", 0, &[&["between", "names*"]]), ')');
    let (fixture, _service) = open(service).expect("the file opens");
    fixture.type_text("Join(1,2,3");
    let in_the_rest = shown_signature(&fixture);

    // Act
    for _ in 0..4 {
        fixture.run("editor.caret-left", &[]);
    }

    // Assert
    assert_eq!(in_the_rest, Some(signature("Join", &["between", "names"], Some(1))));
    assert_eq!(shown_signature(&fixture), Some(signature("Join", &["between", "names"], Some(0))));
}

/// Covers PARAMINFO-010 and PARAMINFO-009: the inner call takes the place of the outer one until its bracket is closed, and the outer one comes back with the
/// overload that the user has chosen.
#[test]
fn insert_text_when_calls_are_nested_should_show_the_innermost_one() {
    // Arrange
    let (fixture, _service) = open(service_with_nested_calls()).expect("the file opens");
    fixture.type_text("Add(");
    fixture.run(PREVIOUS, &[]);
    let chosen = shown_signature(&fixture);

    // Act
    fixture.type_text("1, Twice(");
    let inner = shown_signature(&fixture);
    fixture.type_text("5)");
    let outer = shown_signature(&fixture);
    fixture.type_text(")");
    let after = shown(&fixture);

    // Assert
    assert_eq!(chosen, Some(signature("Add", ADD[2], Some(0))));
    assert_eq!(inner, Some(signature("Twice", &["number"], Some(0))));
    assert_eq!(outer, Some(signature("Add", ADD[2], Some(1))));
    assert_eq!(after, Value::Null, "the bracket of the outermost call closes the box");
}

/// Covers PARAMINFO-008 and PARAMINFO-009.
#[test]
fn overload_commands_when_run_should_go_around_and_keep_the_choice_while_it_fits() {
    // Arrange
    let (fixture, _service) = open(service_with_nested_calls()).expect("the file opens");
    fixture.type_text("Add(");

    // Act
    let seen: Vec<_> = [NEXT, NEXT, NEXT, PREVIOUS, PREVIOUS]
        .into_iter()
        .map(|command| {
            assert_eq!(fixture.run(command, &[]), CommandOutcome::Completed, "{command}");
            shown(&fixture).get("shownOverload").and_then(Value::as_u64)
        })
        .collect();
    fixture.type_text("1");
    let kept = shown(&fixture).get("shownOverload").and_then(Value::as_u64);
    fixture.type_text(",2,");
    let moved_on = shown(&fixture).get("shownOverload").and_then(Value::as_u64);

    // Assert
    assert_eq!(seen, [Some(1), Some(2), Some(0), Some(2), Some(1)]);
    assert_eq!((kept, moved_on), (Some(1), Some(2)));
}

/// Covers PARAMINFO-009: a finished call shows the overload that it calls.
#[test]
fn parameter_info_when_the_call_is_finished_should_show_the_called_overload() {
    // Arrange
    let service = FakeLanguageService::default();
    service.describe_call(CallInformation { called: Some(2), ..call("Print", 0, &[&[], &["character"], &["number"]]) }, ')');
    let (fixture, _service) = open(service).expect("the file opens");
    fixture.choose_setting(SHOW_WHILE_TYPING, json!(false));
    fixture.type_text("Print(5");

    // Act
    let outcome = fixture.run(OPEN, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown_signature(&fixture), Some(signature("Print", &["number"], Some(0))));
}

/// Covers PARAMINFO-003: what closes the box, and that nothing but a key for it opens it again.
#[test]
fn box_when_the_caret_leaves_the_call_or_the_user_closes_it_should_go() {
    // Arrange
    let cases: [(&str, &[&str]); 5] = [
        ("the command", &[CLOSE]),
        ("up", &["editor.caret-up"]),
        ("down", &["editor.caret-down"]),
        ("to the left of the bracket", &["editor.caret-left", "editor.caret-left"]),
        ("to the end of the text", &["editor.caret-document-end"]),
    ];

    for (case, commands) in cases {
        let (fixture, service) = open(service_with_nested_calls()).expect("the file opens");
        fixture.type_text("Add(1");
        assert_ne!(shown(&fixture), Value::Null, "case: {case}");

        // Act
        for command in commands {
            assert_eq!(fixture.run(command, &[]), CommandOutcome::Completed, "case: {case}");
        }
        let closed = shown(&fixture);
        fixture.run("editor.set-selection", &[("anchor", &(BODY + 5).to_string())]);
        let moved_back = (shown(&fixture), service.call_requests().len());
        fixture.type_text(",");

        // Assert
        assert_eq!(closed, Value::Null, "case: {case}");
        assert_eq!(moved_back, (Value::Null, 1), "case: {case}");
        assert_eq!(shown_signature(&fixture), Some(signature("Add", ADD[1], Some(1))), "case: {case}: a comma opens it again");
    }
}

/// Covers PARAMINFO-004 and PARAMINFO-010: without the setting nothing is asked for by typing, and the command opens the box, which then follows the calls.
#[test]
fn setting_when_it_is_off_should_leave_the_box_to_the_command() {
    // Arrange
    let (fixture, service) = open(service_with_nested_calls()).expect("the file opens");
    fixture.choose_setting(SHOW_WHILE_TYPING, json!(false));

    // Act
    fixture.type_text("Add(1, Twice(");
    let typed = (shown(&fixture), service.call_requests().len());
    fixture.run(OPEN, &[]);
    let opened = shown_signature(&fixture);
    fixture.type_text(")");

    // Assert
    assert_eq!(typed, (Value::Null, 0));
    assert_eq!(opened, Some(signature("Twice", &["number"], Some(0))));
    assert_eq!(shown_signature(&fixture), Some(signature("Add", ADD[1], Some(1))));
}

/// Covers PARAMINFO-012: an answer for brackets that the caret has left is dropped, and a request that nobody needs is cancelled.
#[test]
fn answer_when_it_comes_too_late_should_open_no_box() {
    // Arrange
    let service = service_with_nested_calls();
    service.hold_calls();
    let (fixture, service) = open(service).expect("the file opens");
    fixture.type_text("Add(");

    // Act
    fixture.run("editor.caret-document-end", &[]);
    let cancelled = service.is_call_cancelled(0);
    service.answer_call_with(0, Ok(Some(call("Add", 0, ADD))));
    fixture.settle();

    // Assert
    assert!(cancelled);
    assert_eq!(shown(&fixture), Value::Null);
}

/// Covers PARAMINFO-012: an answer is brought to the text as it is when it comes.
#[test]
fn answer_when_more_was_typed_meanwhile_should_show_the_argument_of_now() {
    // Arrange
    let service = service_with_nested_calls();
    service.hold_calls();
    let (fixture, service) = open(service).expect("the file opens");
    fixture.type_text("Add(12, 3");
    let requests = service.call_requests().len();

    // Act
    service.answer_call_with(requests - 1, Ok(Some(call("Add", 0, ADD))));
    fixture.settle();

    // Assert
    assert_eq!(requests, 2, "the bracket and the comma");
    assert!(service.is_call_cancelled(0), "the comma takes the place of the bracket's request");
    assert_eq!(shown_signature(&fixture), Some(signature("Add", ADD[1], Some(1))));
}

/// Covers PARAMINFO-003: the box goes with its bracket, and the command brings it back once that is there again.
#[test]
fn undo_when_it_takes_the_bracket_away_should_close_the_box() {
    // Arrange
    let (fixture, _service) = open(service_with_nested_calls()).expect("the file opens");
    fixture.type_text("Add(");

    // Act
    fixture.run("edit.undo", &[]);
    let undone = shown(&fixture);
    fixture.run("edit.redo", &[]);
    fixture.run(OPEN, &[]);

    // Assert
    assert_eq!(undone, Value::Null, "the bracket is gone");
    assert_eq!(shown_signature(&fixture), Some(signature("Add", ADD[0], Some(0))));
}

/// Covers PARAMINFO-002: without a call the command opens nothing, and says so.
#[test]
fn parameter_info_when_there_is_no_call_should_say_so() {
    // Arrange
    let cases = [
        ("no call", Ok(None), "There is no call around the caret whose parameters are known."),
        ("a call without overloads", Ok(Some(call("Add", 0, &[]))), "There is no call around the caret whose parameters are known."),
        ("a failure", Err(LanguageServiceError::Failed { message: "no compilation".to_owned() }), "no compilation"),
    ];

    for (case, answer, message) in cases {
        let service = service_with_nested_calls();
        service.hold_calls();
        let (fixture, service) = open(service).expect("the file opens");

        // Act
        let outcome = fixture.run(OPEN, &[]);
        service.answer_call_with(0, answer);
        fixture.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(shown(&fixture), Value::Null, "case: {case}");
        let told = fixture.context.read(|app| StatusMessage::text(app).to_string());
        assert!(told.contains(message), "case: {case}: {told}");
    }
}

/// Covers PARAMINFO-002 and AGENTS.md rule 30.
#[test]
fn commands_when_there_is_nothing_to_do_should_fail() {
    // Arrange
    let service = FakeLanguageService::default();
    service.describe_call(call("Once", 0, &[&["number"]]), ')');
    let (fixture, _service) = open(service).expect("the file opens");

    // Act
    let without_a_box: Vec<_> = [CLOSE, NEXT, PREVIOUS].into_iter().map(|command| fixture.run(command, &[])).collect();
    fixture.type_text("Once(");
    let with_one_overload: Vec<_> = [NEXT, PREVIOUS].into_iter().map(|command| fixture.run(command, &[])).collect();
    fixture.open("Notes.txt", "Add(").expect("the file opens");
    let without_a_language = fixture.run(OPEN, &[]);

    // Assert
    for outcome in without_a_box.iter().chain(&with_one_overload).chain([&without_a_language]) {
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    }
    for command in [OPEN, CLOSE, NEXT, PREVIOUS] {
        assert_eq!(fixture.command(command).map(|found| found.availability), Some(CommandAvailability::Available), "{command}");
    }
}

/// Covers PARAMINFO-015: the sign for "less than" does not bring back a box that the user has closed.
#[test]
fn insert_text_when_less_than_is_typed_should_not_open_a_closed_box() {
    // Arrange
    let (fixture, _service) = open(service_with_nested_calls()).expect("the file opens");
    fixture.type_text("Add(");
    fixture.run(CLOSE, &[]);

    // Act
    fixture.type_text("1 < 2");
    let after_a_comparison = shown(&fixture);
    fixture.type_text(",");

    // Assert
    assert_eq!(after_a_comparison, Value::Null);
    assert_eq!(shown_signature(&fixture), Some(signature("Add", ADD[1], Some(1))));
}

/// Covers PARAMINFO-001: the brackets of an indexer and of a generic type.
#[test]
fn insert_text_when_another_bracket_opens_a_call_should_open_the_box() {
    for (typed, closing) in [("Map<", '>'), ("Map[", ']')] {
        // Arrange
        let service = FakeLanguageService::default();
        service.describe_call(call("Map", 0, &[&["key", "value"]]), closing);
        let (fixture, _service) = open(service).expect("the file opens");

        // Act
        fixture.type_text(typed);
        let opened = shown_signature(&fixture);
        fixture.type_text(&closing.to_string());

        // Assert
        assert_eq!(opened, Some(signature("Map", &["key", "value"], Some(0))), "after `{typed}`");
        assert_eq!(shown(&fixture), Value::Null, "after `{typed}{closing}`");
    }
}

/// Covers the watched case of many overloads.
#[test]
fn overload_commands_when_there_are_a_hundred_should_reach_each() {
    // Arrange
    let overloads: Vec<&[&str]> = vec![&["number"]; 100];
    let service = FakeLanguageService::default();
    service.describe_call(call("Many", 0, &overloads), ')');
    let (fixture, _service) = open(service).expect("the file opens");
    fixture.type_text("Many(");

    // Act
    fixture.run(PREVIOUS, &[]);

    // Assert
    assert_eq!(shown(&fixture).get("shownOverload"), Some(&json!(99)));
}

/// Covers PARAMINFO-004 and OPTCSHARP-001: the setting on Text Editor > C# > General, which agents may change.
#[test]
fn options_page_should_show_the_setting_beside_those_that_are_not_implemented() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.context.update(|app| {
        for (id, name, parent, place) in [("text-editor", "Text Editor", None, None), ("text-editor.c-sharp", "C#", Some("text-editor"), Some(10))] {
            let entry = OptionsEntry { id, name, parent, place: place.map(GroupPlace::new), search_words: &[] };
            register_options_entry(app, entry).expect("the option entry is new");
        }
    });

    // Act
    let outcome = fixture.run("tools.options", &[("page", "text-editor.c-sharp.general")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let window = fixture.context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or_default();
    let items = window.pointer("/contents/0/items").and_then(Value::as_array).cloned().unwrap_or_default();
    let labels: Vec<_> = items.iter().map(|item| (item.get("label").and_then(Value::as_str), item.get("isImplemented") != Some(&json!(false)))).collect();
    assert_eq!(labels, [(Some("Auto list members"), false), (Some("Hide advanced members"), false), (Some("Parameter information"), true)]);
    assert_eq!(items.get(2).and_then(|item| item.get("value")), Some(&json!(true)), "on by default");
    let settings = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    let listed =
        settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&json!(SHOW_WHILE_TYPING)))).cloned().unwrap_or_default();
    assert_eq!(listed.get("isForUserOnly"), Some(&json!(false)), "{listed}");
}

/// Covers PARAMINFO-002: in a peek view that has the keyboard the command is about the call there, and the document around it has no box.
#[test]
fn parameter_info_when_the_peek_view_has_the_keyboard_should_be_about_its_text() {
    // Arrange
    let (fixture, service, target) = peeking_fixture_on("class Use { Target target; }\n").expect("the fixture can be set up");
    let text = "// first\n// second\nclass Target {\n    void Go() { Add(1, 2); }\n}\n";
    fs::write(&target, text).expect("the file can be written");
    fixture.register_structure_provider(|path| path.extension().is_some_and(|extension| extension == "cs"), Arc::new(FakeStructureProvider));
    let start = text.find("Add(").expect("the call is there");
    let start_behind_body = start.checked_sub(BODY).expect("the call is far behind the beginning");
    service.describe_call(call("Add", start_behind_body, ADD), ')');
    run_peek(&fixture);
    let caret = (start + "Add(1,".len()).to_string();
    fixture.run("editor.set-selection", &[("anchor", &caret), ("head", &caret)]);

    // Act
    let outcome = fixture.run(OPEN, &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let asked: Vec<_> = service.call_requests().into_iter().map(|(_, snapshot, place, _)| (snapshot.to_text(), place.get().to_string())).collect();
    assert_eq!(asked, [(text.to_owned(), caret)]);
    assert_eq!(shown(&fixture), Value::Null, "the document around it has no box");
    assert_eq!(fixture.run(NEXT, &[]), CommandOutcome::Completed, "the peek view has one");
}
