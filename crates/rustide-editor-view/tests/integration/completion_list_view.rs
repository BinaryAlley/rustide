//! Integration tests for the text editor's completion list (specs/editor/completion-list.md), driven through its
//! commands and read through its state, as automation and agents drive and read it (AGENTS.md rules 45, 61 and 62).

use std::{fs, path::Path, sync::Arc};

use rustide_commands::{CommandOutcome, shortcut_keystrokes};
use rustide_language::{
    Accessibility, CompletionDescription, CompletionInsertion, CompletionItem, CompletionItemKind, CompletionList, CompletionTrigger, DescriptionPart,
    LanguageServiceError,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_syntax::Classification;
use rustide_testkit::Override;
use rustide_text::{ByteOffset, TextEdit};
use rustide_user_interface::{GroupPlace, OptionsEntry, StateRegistry, register_options_entry};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// A C# file of our own with an empty line in a method body, where the tests type.
const GARDEN: &str = "class Garden\n{\n    void Grow()\n    {\n        \n    }\n}\n";

/// The setting of the mode lists open in when Rustide starts (COMPLETION-080).
const DEFAULT_MODE: &str = "completion-list.default-mode";

/// The setting that keeps the mode in use when Rustide was last closed (COMPLETION-080).
const LAST_MODE: &str = "completion-list.last-mode";

/// The setting that says whether lists open with the items of namespaces that are not imported.
const SHOW_UNIMPORTED_ITEMS: &str = "completion-list.show-unimported-items";

/// The setting that says whether lists have the filter bar.
const SHOW_ITEM_FILTERS: &str = "completion-list.show-item-filters";

/// The setting that decides whether deleting a character opens a list.
const SHOW_AFTER_DELETING: &str = "completion-list.show-after-deleting";

/// The page of the options window with the settings of the completion list.
const COMPLETION_PAGE: &str = "text-editor.c-sharp.completion-list";

/// The key context of the commands that work only while the completion list is open.
const LIST_CONTEXT: &str = "Editor && CompletionList";

/// Returns the offset in [`GARDEN`] of the end of the empty line's indentation, where the tests type.
fn body() -> usize {
    GARDEN.find("        \n").map_or(0, |start| start + 8)
}

/// Returns [`GARDEN`] with `typed` on its empty line, after the indentation.
fn garden_with(typed: &str) -> String {
    format!("class Garden\n{{\n    void Grow()\n    {{\n        {typed}\n    }}\n}}\n")
}

/// Returns a public item named `text` of the kind `kind`, with nothing shown beside its name, written as its name.
fn named_item(item_fixture: &mut CompletionItemFixture, text: &str, kind: CompletionItemKind) -> CompletionItem {
    item_fixture.create_with(CompletionItemOverrides {
        display_text: Override::Fixed(text.to_owned()),
        display_suffix: Override::Fixed(String::new()),
        secondary_text: Override::Fixed(String::new()),
        kind: Override::Fixed(kind),
        accessibility: Override::Fixed(Accessibility::Public),
        ..CompletionItemOverrides::default()
    })
}

/// Returns the items of the garden, named after the spec's own examples: three locals, three classes and two methods.
fn garden_items(item_fixture: &mut CompletionItemFixture) -> Vec<CompletionItem> {
    [
        ("plot", CompletionItemKind::LocalOrParameter),
        ("plots", CompletionItemKind::LocalOrParameter),
        ("greeting", CompletionItemKind::LocalOrParameter),
        ("Plot", CompletionItemKind::Class),
        ("ApplicationException", CompletionItemKind::Class),
        ("SafeBuffer", CompletionItemKind::Class),
        ("Plant", CompletionItemKind::Method),
        ("Water", CompletionItemKind::Method),
    ]
    .into_iter()
    .map(|(text, kind)| named_item(item_fixture, text, kind))
    .collect()
}

/// Returns the structure `Plane` of the namespace `System.Numerics`, which the file does not import: committing it
/// takes edits from the language service (COMPLETION-023).
fn unimported_plane(item_fixture: &mut CompletionItemFixture) -> CompletionItem {
    item_fixture.create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Plane".to_owned()),
        display_suffix: Override::Fixed(String::new()),
        secondary_text: Override::Fixed("System.Numerics".to_owned()),
        kind: Override::Fixed(CompletionItemKind::Structure),
        accessibility: Override::Fixed(Accessibility::Public),
        is_from_unimported_namespace: Override::Fixed(true),
        insertion: Override::Fixed(CompletionInsertion::Complex),
        ..CompletionItemOverrides::default()
    })
}

/// Returns a language service that offers `items` everywhere.
fn service_offering(items: Vec<CompletionItem>) -> Arc<FakeLanguageService> {
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(items);
    service
}

/// Registers `service` for C# files, opens `text` as `Garden.cs` and puts the caret at `caret`.
///
/// # Errors
///
/// Returns why the file could not be opened.
fn open_with_caret(fixture: &EditorFixture, service: &Arc<FakeLanguageService>, text: &str, caret: usize) -> Result<(), String> {
    fixture.classify_csharp_semantically_with(service);
    fixture.open("Garden.cs", text)?;
    fixture.run("editor.set-selection", &[("anchor", &caret.to_string())]);
    Ok(())
}

/// Returns the texts of the items the completion list shows, in order; none while no list is open.
fn shown_texts(fixture: &EditorFixture) -> Vec<String> {
    fixture
        .completion_list()
        .get("items")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| items.iter().filter_map(|item| item.get("text").and_then(Value::as_str).map(str::to_owned)).collect())
}

/// Returns the completion list's selection as (index, is soft), or `None` when no list is open or nothing is selected.
fn list_selection(fixture: &EditorFixture) -> Option<(u64, bool)> {
    let selection = fixture.completion_list().get("selection").cloned()?;
    Some((selection.get("index")?.as_u64()?, selection.get("isSoft")?.as_bool()?))
}

/// Returns the text of the selected item, or `None` when no list is open or nothing is selected.
fn selected_text(fixture: &EditorFixture) -> Option<String> {
    let (index, _) = list_selection(fixture)?;
    shown_texts(fixture).get(usize::try_from(index).ok()?).cloned()
}

/// Returns the index of the shown item whose text is `text`, as a command argument; empty when no shown item has it.
fn index_of(fixture: &EditorFixture, text: &str) -> String {
    shown_texts(fixture).iter().position(|shown| shown == text).map_or_else(String::new, |index| index.to_string())
}

/// Returns a text field of the completion list, such as its filter text, or `None` when it has none.
fn list_text(fixture: &EditorFixture, field: &str) -> Option<String> {
    fixture.completion_list().get(field).and_then(Value::as_str).map(str::to_owned)
}

/// Returns the first row the completion list shows, or `None` when no list is open.
fn first_visible_row(fixture: &EditorFixture) -> Option<u64> {
    fixture.completion_list().get("firstVisibleRow").and_then(Value::as_u64)
}

/// Returns the completion list's kind buttons as (kind, is on, is dimmed), in order.
fn kind_buttons(fixture: &EditorFixture) -> Vec<(String, bool, bool)> {
    let list = fixture.completion_list();
    let buttons = list.get("kindButtons").and_then(Value::as_array).cloned().unwrap_or_default();
    buttons
        .iter()
        .map(|button| {
            (
                button.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned(),
                button.get("isOn").and_then(Value::as_bool).unwrap_or_default(),
                button.get("isDimmed").and_then(Value::as_bool).unwrap_or_default(),
            )
        })
        .collect()
}

/// Returns the completion list's expander as (is enabled, is filled), or `None` when no list is open.
fn expander(fixture: &EditorFixture) -> Option<(bool, bool)> {
    let expander = fixture.completion_list().get("expander").cloned()?;
    Some((expander.get("isEnabled")?.as_bool()?, expander.get("isFilled")?.as_bool()?))
}

/// Returns the caret and the trigger of every complete call `service` received, oldest first.
fn complete_requests(service: &FakeLanguageService) -> Vec<(ByteOffset, CompletionTrigger)> {
    service.complete_calls().into_iter().map(|(_, _, caret, trigger)| (caret, trigger)).collect()
}

/// Returns the strings `strings` as owned strings, for comparing with what the state shows.
fn owned(strings: &[&str]) -> Vec<String> {
    strings.iter().map(|text| (*text).to_owned()).collect()
}

#[test]
fn commands_when_the_text_editor_is_registered_should_include_the_completion_commands_with_their_keys() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let cases = [
        ("edit.complete-word", Some("Complete Word"), Some("ctrl-space"), "Editor"),
        ("edit.list-members", Some("List Members"), Some("ctrl-j"), "Editor"),
        ("edit.toggle-completion-mode", Some("Toggle Completion Mode"), Some("ctrl-alt-space"), "Editor"),
        ("completion.select-next", None, Some("down"), LIST_CONTEXT),
        ("completion.select-previous", None, Some("up"), LIST_CONTEXT),
        ("completion.select-next-page", None, Some("pagedown"), LIST_CONTEXT),
        ("completion.select-previous-page", None, Some("pageup"), LIST_CONTEXT),
        ("completion.commit", None, Some("tab"), LIST_CONTEXT),
        ("completion.commit-or-new-line", None, Some("enter"), LIST_CONTEXT),
        ("completion.close", None, Some("escape"), LIST_CONTEXT),
        ("completion.toggle-expander", None, Some("alt-a"), LIST_CONTEXT),
        ("completion.filter-namespaces", None, Some("alt-n"), LIST_CONTEXT),
        ("completion.filter-classes", None, Some("alt-c"), LIST_CONTEXT),
        ("completion.filter-structures", None, Some("alt-s"), LIST_CONTEXT),
        ("completion.filter-interfaces", None, Some("alt-i"), LIST_CONTEXT),
        ("completion.filter-enums", None, Some("alt-e"), LIST_CONTEXT),
        ("completion.filter-delegates", None, Some("alt-d"), LIST_CONTEXT),
        ("completion.filter-constants", None, Some("alt-o"), LIST_CONTEXT),
        ("completion.filter-fields", None, Some("alt-f"), LIST_CONTEXT),
        ("completion.filter-events", None, Some("alt-v"), LIST_CONTEXT),
        ("completion.filter-properties", None, Some("alt-p"), LIST_CONTEXT),
        ("completion.filter-methods", None, Some("alt-m"), LIST_CONTEXT),
        ("completion.filter-extension-methods", None, Some("alt-x"), LIST_CONTEXT),
        ("completion.filter-locals-and-parameters", None, Some("alt-l"), LIST_CONTEXT),
        ("completion.filter-keywords", None, Some("alt-k"), LIST_CONTEXT),
        ("completion.filter-snippets", None, Some("alt-t"), LIST_CONTEXT),
        ("completion.filter-enum-members", None, Some("alt-b"), LIST_CONTEXT),
    ];

    for (id, label, keystroke, context) in cases {
        // Act
        let command = fixture.command(id);

        // Assert
        let command = command.unwrap_or_else(|| panic!("{id} is registered"));
        if let Some(label) = label {
            assert_eq!(command.label, label, "{id}: the label from the public documentation");
        }
        assert_eq!(command.shortcut.and_then(shortcut_keystrokes).as_deref(), keystroke, "{id}");
        assert_eq!(command.shortcut_context, Some(context), "{id}");
    }
}

/// Covers COMPLETION-063 and COMPLETION-064.
#[test]
fn commands_when_the_text_editor_is_registered_should_include_the_pointer_commands_of_the_list_with_their_inputs() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let cases = [("completion.select-item", "index"), ("completion.commit-item", "index"), ("completion.scroll", "rows")];

    for (id, parameter) in cases {
        // Act
        let command = fixture.command(id);

        // Assert
        let command = command.unwrap_or_else(|| panic!("{id} is registered"));
        assert!(command.parameters.iter().any(|found| found.name == parameter && found.is_required), "{id} takes {parameter}");
    }
}

#[test]
fn list_commands_when_no_list_is_open_should_fail_and_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("pl"), body() + 2).expect("the file opens");
    let cases: [(&'static str, &[(&str, &str)]); 27] = [
        ("completion.select-next", &[]),
        ("completion.select-previous", &[]),
        ("completion.select-next-page", &[]),
        ("completion.select-previous-page", &[]),
        ("completion.commit", &[]),
        ("completion.commit-or-new-line", &[]),
        ("completion.close", &[]),
        ("completion.select-item", &[("index", "0")]),
        ("completion.commit-item", &[("index", "0")]),
        ("completion.scroll", &[("rows", "3")]),
        ("completion.toggle-expander", &[]),
        ("completion.filter-namespaces", &[]),
        ("completion.filter-classes", &[]),
        ("completion.filter-structures", &[]),
        ("completion.filter-interfaces", &[]),
        ("completion.filter-enums", &[]),
        ("completion.filter-delegates", &[]),
        ("completion.filter-constants", &[]),
        ("completion.filter-fields", &[]),
        ("completion.filter-events", &[]),
        ("completion.filter-properties", &[]),
        ("completion.filter-methods", &[]),
        ("completion.filter-extension-methods", &[]),
        ("completion.filter-locals-and-parameters", &[]),
        ("completion.filter-keywords", &[]),
        ("completion.filter-snippets", &[]),
        ("completion.filter-enum-members", &[]),
    ];

    for (id, arguments) in cases {
        // Act
        let outcome = fixture.run(id, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{id}: AGENTS.md rule 30: {outcome:?}");
        assert_eq!(fixture.text(), garden_with("pl"), "{id} changed the text");
        assert_eq!(fixture.state().get("completionList"), Some(&Value::Null), "{id} opened a list");
    }
}

/// Covers COMPLETION-001.
#[test]
fn insert_text_when_typing_the_first_letter_of_a_name_should_ask_the_language_and_open_the_list() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");

    // Act
    fixture.type_text("p");

    // Assert
    let calls = service.complete_calls();
    let (document, snapshot, caret, trigger) = calls.first().cloned().expect("the editor asked for a list");
    assert_eq!(calls.len(), 1);
    assert_eq!((document, caret, trigger), (0, ByteOffset::new(body() + 1), CompletionTrigger::Typed('p')));
    assert_eq!((snapshot.version().get(), snapshot.to_text()), (fixture.version(), fixture.text()), "the request is for the text as typed");
    let list = fixture.completion_list();
    assert_eq!(list.get("mode"), Some(&json!("completion")));
    assert_eq!(list.get("filterText"), Some(&json!("p")));
    assert_eq!(list.get("span"), Some(&json!({ "start": body(), "end": body() + 1 })));
    assert_eq!(shown_texts(&fixture).len(), 8, "COMPLETION-032: a one-letter filter keeps every item");
}

/// Covers COMPLETION-002, COMPLETION-030 and COMPLETION-034.
#[test]
fn insert_text_when_typing_a_dot_should_open_the_whole_list_in_order_with_the_first_item_softly_selected() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");

    // Act
    fixture.type_text(".");

    // Assert
    assert_eq!(complete_requests(&service), [(ByteOffset::new(body() + 5), CompletionTrigger::Typed('.'))]);
    assert_eq!(list_text(&fixture, "filterText").as_deref(), Some(""));
    assert_eq!(fixture.completion_list().get("span"), Some(&json!({ "start": body() + 5, "end": body() + 5 })));
    assert_eq!(shown_texts(&fixture), owned(&["ApplicationException", "greeting", "Plant", "plot", "Plot", "plots", "SafeBuffer", "Water"]));
    assert_eq!(list_selection(&fixture), Some((0, true)), "no item was committed before");
}

/// Covers COMPLETION-003 and COMPLETION-033.
#[test]
fn insert_text_when_typing_a_space_where_a_type_is_expected_should_fully_select_that_type() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let mut items = garden_items(&mut item_fixture);
    for item in &mut items {
        item.is_preselected = item.display_text == "Plot";
    }
    let service = service_offering(items);
    let text = garden_with("Plot p2 = new");
    open_with_caret(&fixture, &service, &text, body() + "Plot p2 = new".len()).expect("the file opens");

    // Act
    fixture.type_text(" ");

    // Assert
    assert_eq!(complete_requests(&service).last(), Some(&(ByteOffset::new(body() + "Plot p2 = new ".len()), CompletionTrigger::Typed(' '))));
    assert_eq!(selected_text(&fixture).as_deref(), Some("Plot"));
    assert_eq!(list_selection(&fixture).map(|(_, is_soft)| is_soft), Some(false), "the expected type is fully selected");
}

#[test]
fn insert_text_when_typing_inside_a_name_with_no_list_open_should_not_ask_for_a_list() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 3).expect("the file opens");

    // Act
    fixture.type_text("x");

    // Assert
    assert_eq!(complete_requests(&service), [], "a letter that neither starts a name nor ends one asks nothing");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
}

/// Covers COMPLETION-031 and COMPLETION-040.
#[test]
fn insert_text_when_typing_letters_while_the_list_is_open_should_filter_it_without_asking_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");

    // Act
    fixture.type_text("pl");

    // Assert
    assert_eq!(complete_requests(&service).len(), 1, "letters typed into an open list only filter it");
    assert_eq!(list_text(&fixture, "filterText").as_deref(), Some("pl"));
    assert_eq!(fixture.completion_list().get("span"), Some(&json!({ "start": body(), "end": body() + 2 })));
    assert_eq!(shown_texts(&fixture), owned(&["plot", "plots", "Plant", "Plot"]), "same-case prefixes first, then other prefixes");
    assert_eq!(list_selection(&fixture), Some((0, false)), "COMPLETION-033: the best match is fully selected");
}

/// Covers COMPLETION-008.
#[test]
fn insert_text_when_the_language_offers_nothing_at_the_position_should_open_no_list() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    service.offer_no_completions();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");

    // Act
    fixture.type_text("p");

    // Assert
    assert_eq!(complete_requests(&service).len(), 1, "the language decides whether a list opens");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
}

#[test]
fn insert_text_when_the_text_is_longer_than_one_character_should_close_the_list_and_ask_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("p");

    // Act
    fixture.run("editor.insert-text", &[("text", "lant;")]);
    fixture.wait_for_completion();

    // Assert
    assert_eq!(fixture.text(), garden_with("plant;"), "a pasted text is written as it is");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(complete_requests(&service).len(), 1, "pasting is not typing");
}

/// Covers COMPLETION-012.
#[test]
fn delete_backward_when_no_list_is_open_should_not_open_one() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");

    // Act
    fixture.run("editor.delete-backward", &[]);
    fixture.wait_for_completion();

    // Assert
    assert_eq!(fixture.text(), garden_with("plo"));
    assert_eq!(complete_requests(&service), []);
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
}

/// Covers COMPLETION-012: with the setting on, deleting beside or in a word opens the list for what is left of it, and elsewhere not.
#[test]
fn delete_when_lists_open_after_deleting_should_open_one_at_a_word() {
    // Arrange
    let cases = [
        ("behind the word", "plot¦", "editor.delete-backward", Some("plo")),
        ("before the word", "¦aplot", "edit.delete", Some("plot")),
        ("the last letter", "p¦", "editor.delete-backward", None),
        ("behind a sign", "plot;;¦", "editor.delete-backward", None),
        ("a word at once", "plot¦", "editor.delete-word-backward", None),
    ];

    for (case, marked, command, expected) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let service = service_offering(garden_items(&mut CompletionItemFixture::default()));
        let caret = body() + marked.find('¦').unwrap_or_default();
        open_with_caret(&fixture, &service, &garden_with(&marked.replace('¦', "")), caret).expect("the file opens");
        fixture.choose_setting(SHOW_AFTER_DELETING, json!(true));

        // Act
        fixture.run(command, &[]);

        // Assert
        let filter_text = fixture.completion_list().get("filterText").cloned();
        assert_eq!(filter_text, expected.map(|text| json!(text)), "case: {case}");
        assert_eq!(complete_requests(&service).len(), usize::from(expected.is_some()), "case: {case}");
    }
}

/// Covers COMPLETION-012: a list that is open already is filtered, not asked for again.
#[test]
fn delete_backward_when_lists_open_after_deleting_and_one_is_open_should_filter_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = service_offering(garden_items(&mut CompletionItemFixture::default()));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.choose_setting(SHOW_AFTER_DELETING, json!(true));
    fixture.type_text("plo");

    // Act
    fixture.run("editor.delete-backward", &[]);

    // Assert
    assert_eq!(fixture.completion_list().get("filterText"), Some(&json!("pl")));
    assert_eq!(complete_requests(&service).len(), 1);
}

/// Covers COMPLETION-010.
#[test]
fn complete_word_when_one_item_matches_should_complete_the_word_without_a_list() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("greetin"), body() + 7).expect("the file opens");

    // Act
    let outcome = fixture.run("edit.complete-word", &[]);
    fixture.wait_for_completion();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(complete_requests(&service), [(ByteOffset::new(body() + 7), CompletionTrigger::Invoked)]);
    assert_eq!(fixture.text(), garden_with("greeting"));
    assert_eq!(fixture.selection(), (body() as u64 + 8, body() as u64 + 8), "the caret follows the completed word");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
}

/// Covers COMPLETION-010.
#[test]
fn complete_word_when_several_items_match_should_open_the_list_filtered_by_the_word() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("plo"), body() + 3).expect("the file opens");

    // Act
    fixture.run("edit.complete-word", &[]);
    fixture.wait_for_completion();

    // Assert
    assert_eq!(fixture.text(), garden_with("plo"), "nothing is completed while several items match");
    assert_eq!(list_text(&fixture, "filterText").as_deref(), Some("plo"));
    assert_eq!(shown_texts(&fixture), owned(&["plot", "plots", "Plot"]));
}

/// Covers COMPLETION-010 and COMPLETION-034.
#[test]
fn complete_word_when_the_word_is_empty_should_open_the_whole_list_with_the_first_item_softly_selected() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");

    // Act
    fixture.run("edit.complete-word", &[]);
    fixture.wait_for_completion();

    // Assert
    assert_eq!(shown_texts(&fixture).len(), 8);
    assert_eq!(list_selection(&fixture), Some((0, true)));
    assert_eq!(fixture.text(), GARDEN);
}

/// Covers COMPLETION-011.
#[test]
fn list_members_when_one_item_matches_should_list_every_item_with_the_match_first_and_selected() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("greetin"), body() + 7).expect("the file opens");

    // Act
    let outcome = fixture.run("edit.list-members", &[]);
    fixture.wait_for_completion();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(complete_requests(&service), [(ByteOffset::new(body() + 7), CompletionTrigger::Invoked)]);
    assert_eq!(fixture.text(), garden_with("greetin"), "List Members never completes");
    assert_eq!(shown_texts(&fixture), owned(&["greeting", "ApplicationException", "Plant", "plot", "Plot", "plots", "SafeBuffer", "Water"]));
    assert_eq!(list_selection(&fixture), Some((0, false)));
}

#[test]
fn complete_word_when_no_language_service_serves_the_file_should_fail_and_say_why() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("notes.txt", "pl\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "2")]);

    // Act
    let outcome = fixture.run("edit.complete-word", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "AGENTS.md rule 30: {outcome:?}");
    assert_eq!(complete_requests(&service), []);
}

/// Covers COMPLETION-069.
#[test]
fn close_when_the_list_is_open_should_close_it_and_keep_the_typed_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");

    // Act
    let outcome = fixture.run("completion.close", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(fixture.text(), garden_with("pl"));
}

/// Covers COMPLETION-045.
#[test]
fn caret_left_when_the_caret_stays_inside_the_word_should_keep_the_list_filtered_by_the_whole_word() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");

    // Act
    fixture.run("editor.caret-left", &[]);

    // Assert
    assert_eq!(list_text(&fixture, "filterText").as_deref(), Some("pl"));
    assert_eq!(shown_texts(&fixture), owned(&["plot", "plots", "Plant", "Plot"]));
}

/// Covers COMPLETION-045 and COMPLETION-070.
#[test]
fn caret_left_when_the_caret_leaves_the_word_should_close_the_list() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");
    let was_open = list_text(&fixture, "filterText");

    // Act
    for _ in 0..3 {
        fixture.run("editor.caret-left", &[]);
    }

    // Assert
    assert_eq!(was_open.as_deref(), Some("pl"), "the list was open");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(fixture.text(), garden_with("pl"));
}

/// Covers COMPLETION-062.
#[test]
fn caret_line_start_when_the_list_is_open_should_move_the_caret_and_close_the_list() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");
    let was_open = list_text(&fixture, "filterText");

    // Act
    fixture.run("editor.caret-line-start", &[]);

    // Assert
    assert_eq!(was_open.as_deref(), Some("pl"), "the list was open");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(fixture.selection(), (body() as u64, body() as u64), "Home goes to the first character that is not a space");
}

/// Covers COMPLETION-044.
#[test]
fn delete_backward_when_the_list_is_open_should_filter_by_the_shorter_word_and_stay_open_when_it_is_empty() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");

    // Act
    fixture.run("editor.delete-backward", &[]);
    let shorter = (list_text(&fixture, "filterText"), shown_texts(&fixture).len());
    fixture.run("editor.delete-backward", &[]);

    // Assert
    assert_eq!(shorter, (Some("p".to_owned()), 8), "a one-letter filter keeps every item");
    assert_eq!(list_text(&fixture, "filterText").as_deref(), Some(""), "deleting the word's last letter leaves the list open");
    assert_eq!(shown_texts(&fixture).len(), 8);
    assert_eq!(selected_text(&fixture).as_deref(), Some("plot"), "the item selected before stays selected");
    assert_eq!(list_selection(&fixture).map(|(_, is_soft)| is_soft), Some(true));
    assert_eq!(complete_requests(&service).len(), 1, "deleting asks nothing");
}

/// Covers COMPLETION-060.
#[test]
fn select_next_and_select_previous_when_the_selection_is_soft_should_first_make_it_full_then_move_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");
    fixture.type_text(".");

    // Act
    fixture.run("completion.select-next", &[]);
    let made_full = list_selection(&fixture);
    fixture.run("completion.select-next", &[]);
    let moved_down = list_selection(&fixture);
    fixture.run("completion.select-previous", &[]);

    // Assert
    assert_eq!(made_full, Some((0, false)), "the first Down fully selects the softly selected item without moving");
    assert_eq!(moved_down, Some((1, false)));
    assert_eq!(list_selection(&fixture), Some((0, false)));
}

/// Covers COMPLETION-061.
#[test]
fn select_next_page_and_select_previous_page_when_the_list_scrolls_should_move_by_the_rows_shown_and_keep_the_selection_in_view() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(item_fixture.create_many(40));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");
    fixture.type_text(".");
    fixture.run("completion.select-next", &[]);

    // Act
    fixture.run("completion.select-next-page", &[]);
    let paged_down = (list_selection(&fixture), first_visible_row(&fixture));
    fixture.run("completion.select-previous-page", &[]);

    // Assert
    let (selection, first_row) = paged_down;
    assert_eq!(selection, Some((9, false)), "a page is the 8½ rows shown, counting the partly visible one");
    assert!(first_row.is_some_and(|row| row > 0 && row <= 9), "the list scrolled to keep the selection in view: {first_row:?}");
    assert_eq!((list_selection(&fixture), first_visible_row(&fixture)), (Some((0, false)), Some(0)));
}

/// Covers COMPLETION-063.
#[test]
fn select_item_when_an_item_is_clicked_should_fully_select_it_and_keep_the_list_open() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");

    // Act
    let outcome = fixture.run("completion.select-item", &[("index", "2")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(list_selection(&fixture), Some((2, false)));
    assert_eq!(fixture.text(), garden_with("pl"));
}

/// Covers COMPLETION-063 and COMPLETION-065.
#[test]
fn commit_item_when_an_item_is_double_clicked_should_commit_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");
    let plant = index_of(&fixture, "Plant");

    // Act
    let outcome = fixture.run("completion.commit-item", &[("index", &plant)]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.text(), garden_with("Plant"));
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
}

/// Covers COMPLETION-064.
#[test]
fn scroll_when_the_wheel_turns_should_scroll_the_rows_without_changing_the_selection() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(item_fixture.create_many(40));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");
    fixture.type_text(".");
    fixture.run("completion.select-next", &[]);

    // Act
    fixture.run("completion.scroll", &[("rows", "3")]);
    let scrolled_down = first_visible_row(&fixture);
    fixture.run("completion.scroll", &[("rows", "-3")]);

    // Assert
    assert_eq!(scrolled_down, Some(3), "one notch of the wheel scrolls three rows");
    assert_eq!(first_visible_row(&fixture), Some(0));
    assert_eq!(list_selection(&fixture), Some((0, false)), "scrolling does not move the selection");
}

/// Covers COMPLETION-065 and AGENTS.md rule 24.
#[test]
fn commit_when_the_caret_is_inside_the_word_should_replace_the_whole_word_without_asking_the_language() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");
    fixture.run("editor.caret-left", &[]);
    let plant = index_of(&fixture, "Plant");
    fixture.run("completion.select-item", &[("index", &plant)]);

    // Act
    let outcome = fixture.run("completion.commit", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.text(), garden_with("Plant"), "the whole word is replaced, not only the part before the caret");
    assert_eq!(fixture.selection(), (body() as u64 + 5, body() as u64 + 5));
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(service.commit_calls().len(), 0, "an item written as text is committed at once, by the editor");
}

/// Covers COMPLETION-066.
#[test]
fn commit_when_the_selection_is_soft_should_commit_the_softly_selected_item() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");
    fixture.type_text(".");

    // Act
    fixture.run("completion.commit", &[]);

    // Assert
    assert_eq!(fixture.text(), garden_with("plot.ApplicationException"));
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
}

/// Covers COMPLETION-066.
#[test]
fn insert_text_when_a_committing_character_is_typed_should_commit_the_selection_and_type_the_character_after_it() {
    // Arrange
    let cases = [' ', ';', ',', '+', '='];

    for character in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let mut item_fixture = CompletionItemFixture::default();
        let service = service_offering(garden_items(&mut item_fixture));
        open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
        fixture.type_text("pl");
        service.offer_no_completions();

        // Act
        fixture.type_text(&character.to_string());

        // Assert
        assert_eq!(fixture.text(), garden_with(&format!("plot{character}")), "case: {character:?}");
        assert_eq!(fixture.state().get("completionList"), Some(&Value::Null), "case: {character:?}");
    }
}

/// Covers COMPLETION-066: every other punctuation key that was observed to commit.
#[test]
fn insert_text_when_any_other_punctuation_is_typed_should_commit_the_selection_and_type_it_after_it() {
    // Arrange
    let cases = "([)]:<>?!-*/%&|^~@#\\\"'}{";

    for character in cases.chars() {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let mut item_fixture = CompletionItemFixture::default();
        let service = service_offering(garden_items(&mut item_fixture));
        open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
        fixture.type_text("plo");
        let selected = (selected_text(&fixture), list_selection(&fixture).map(|(_, is_soft)| is_soft));
        service.offer_no_completions();

        // Act
        fixture.type_text(&character.to_string());

        // Assert
        assert_eq!(selected, (Some("plot".to_owned()), Some(false)), "case: {character:?}: the item is fully selected");
        assert_eq!(fixture.text(), garden_with(&format!("plot{character}")), "case: {character:?}");
        assert_eq!(fixture.state().get("completionList"), Some(&Value::Null), "case: {character:?}");
    }
}

/// Covers COMPLETION-066: a softly selected item is not committed by punctuation.
#[test]
fn insert_text_when_punctuation_is_typed_with_a_soft_selection_should_only_type_it() {
    for character in ")]:<?!-*".chars() {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let mut item_fixture = CompletionItemFixture::default();
        let service = service_offering(garden_items(&mut item_fixture));
        open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");
        fixture.type_text(".");
        let is_soft = list_selection(&fixture).map(|(_, is_soft)| is_soft);
        service.offer_no_completions();

        // Act
        fixture.type_text(&character.to_string());

        // Assert
        assert_eq!(is_soft, Some(true), "case: {character:?}");
        assert_eq!(fixture.text(), garden_with(&format!("plot.{character}")), "case: {character:?}");
        assert_eq!(fixture.state().get("completionList"), Some(&Value::Null), "case: {character:?}");
    }
}

/// Covers COMPLETION-002 and COMPLETION-066.
#[test]
fn insert_text_when_a_dot_commits_the_selection_should_open_the_next_list_after_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");

    // Act
    fixture.type_text(".");

    // Assert
    assert_eq!(fixture.text(), garden_with("plot."));
    assert_eq!(complete_requests(&service).last(), Some(&(ByteOffset::new(body() + 5), CompletionTrigger::Typed('.'))));
    assert_eq!(list_text(&fixture, "filterText").as_deref(), Some(""));
    assert_eq!(fixture.completion_list().get("span"), Some(&json!({ "start": body() + 5, "end": body() + 5 })));
}

/// Covers COMPLETION-067.
#[test]
fn commit_or_new_line_when_the_selection_is_full_should_commit_without_a_line_break() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");

    // Act
    let outcome = fixture.run("completion.commit-or-new-line", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.text(), garden_with("plot"));
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
}

/// Covers COMPLETION-067.
#[test]
fn commit_or_new_line_when_the_selection_is_soft_should_only_break_the_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");
    fixture.type_text(".");
    let before = list_selection(&fixture);

    // Act
    fixture.run("completion.commit-or-new-line", &[]);

    // Assert
    assert_eq!(before, Some((0, true)), "the first item was softly selected");
    let text = fixture.text();
    assert!(text.contains("plot.\n"), "the line was broken after the typed text: {text:?}");
    assert!(!text.contains("ApplicationException"), "nothing was committed: {text:?}");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
}

/// Covers COMPLETION-023.
#[test]
fn commit_when_the_item_needs_the_language_service_should_apply_its_edits_as_one_undo_step() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let plane = unimported_plane(&mut item_fixture);
    let mut items = garden_items(&mut item_fixture);
    items.push(plane.clone());
    let service = service_offering(items);
    let edits =
        vec![TextEdit::insert(ByteOffset::new(0), "using System.Numerics;\n"), TextEdit::new(ByteOffset::new(body())..ByteOffset::new(body() + 1), "Plane")];
    service.commit_item(plane.id, edits, None);
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("P");
    let version_of_the_list = fixture.version();
    fixture.type_text("l");
    let index = index_of(&fixture, "Plane");
    fixture.run("completion.select-item", &[("index", &index)]);

    // Act
    fixture.run("completion.commit", &[]);
    fixture.wait_for_completion();
    let committed = fixture.text();
    fixture.run("edit.undo", &[]);

    // Assert
    let calls: Vec<(u64, u32, Option<char>)> =
        service.commit_calls().iter().map(|(_, snapshot, item, character)| (snapshot.version().get(), item.get(), *character)).collect();
    assert_eq!(calls, [(version_of_the_list, plane.id.get(), None)], "COMPLETION-183");
    assert_eq!(committed, format!("using System.Numerics;\n{}", garden_with("Plane")));
    assert_eq!(fixture.text(), garden_with("Pl"), "one undo removes both the name and the using directive");
}

/// Covers COMPLETION-023 and AGENTS.md rule 25.
#[test]
fn commit_when_the_text_changes_before_the_edits_arrive_should_apply_them_where_their_text_moved() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let plane = unimported_plane(&mut item_fixture);
    let mut items = garden_items(&mut item_fixture);
    items.push(plane.clone());
    let service = service_offering(items);
    let edits =
        vec![TextEdit::insert(ByteOffset::new(0), "using System.Numerics;\n"), TextEdit::new(ByteOffset::new(body())..ByteOffset::new(body() + 1), "Plane")];
    service.commit_item(plane.id, edits, None);
    service.hold_commits();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("Pl");
    let index = index_of(&fixture, "Plane");
    fixture.run("completion.select-item", &[("index", &index)]);
    fixture.run("completion.commit", &[]);
    let waiting = fixture.text();
    fixture.run("editor.set-selection", &[("anchor", "6")]);
    fixture.run("editor.insert-text", &[("text", "Big")]);

    // Act
    service.answer_commit(0);
    fixture.settle();

    // Assert
    assert_eq!(waiting, garden_with("Pl"), "AGENTS.md rule 30: nothing is written before the edits arrive");
    let expected = format!("using System.Numerics;\n{}", garden_with("Plane").replacen("class Garden", "class BigGarden", 1));
    assert_eq!(fixture.text(), expected);
}

/// Covers COMPLETION-023.
#[test]
fn commit_when_the_language_service_fails_to_give_the_edits_should_leave_the_text_as_typed() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let plane = unimported_plane(&mut item_fixture);
    let mut items = garden_items(&mut item_fixture);
    items.push(plane);
    let service = service_offering(items);
    service.hold_commits();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("Pl");
    let index = index_of(&fixture, "Plane");
    fixture.run("completion.select-item", &[("index", &index)]);
    fixture.run("completion.commit", &[]);

    // Act
    service.answer_commit_with(0, Err(LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() }));
    fixture.settle();

    // Assert
    assert_eq!(fixture.text(), garden_with("Pl"));
    assert_eq!(service.commit_calls().len(), 1, "the commit is not asked again");
}

/// Covers COMPLETION-066.
#[test]
fn insert_text_when_a_committing_character_commits_an_item_that_needs_the_language_service_should_give_it_the_character() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let plane = unimported_plane(&mut item_fixture);
    let mut items = garden_items(&mut item_fixture);
    items.push(plane.clone());
    let service = service_offering(items);
    service.hold_commits();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("Pl");
    let index = index_of(&fixture, "Plane");
    fixture.run("completion.select-item", &[("index", &index)]);

    // Act
    fixture.type_text(".");

    // Assert
    let calls: Vec<(u32, Option<char>)> = service.commit_calls().iter().map(|(_, _, item, character)| (item.get(), *character)).collect();
    assert_eq!(calls, [(plane.id.get(), Some('.'))]);
}

/// Covers COMPLETION-023 and COMPLETION-066: a character that commits is typed after the item also when the language gives the edits of the item later, so the
/// caret is behind the character, and what is typed next follows it.
#[test]
fn insert_text_when_a_committing_character_waits_for_the_edits_of_the_item_should_leave_the_caret_behind_it() {
    for character in [';', ',', '.', '=', ' '] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let mut item_fixture = CompletionItemFixture::default();
        let plane = unimported_plane(&mut item_fixture);
        let mut items = garden_items(&mut item_fixture);
        items.push(plane.clone());
        let service = service_offering(items);
        let using = "using System.Numerics;\n";
        let edits = vec![TextEdit::insert(ByteOffset::new(0), using), TextEdit::new(ByteOffset::new(body())..ByteOffset::new(body() + 1), "Plane")];
        service.commit_item(plane.id, edits, None);
        service.hold_commits();
        open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
        fixture.type_text("Pl");
        let index = index_of(&fixture, "Plane");
        fixture.run("completion.select-item", &[("index", &index)]);
        service.offer_no_completions();
        fixture.type_text(&character.to_string());

        // Act
        service.answer_commit(0);
        fixture.settle();

        // Assert
        let behind = u64::try_from(using.len() + body() + "Plane".len() + 1).expect("the text is short");
        assert_eq!(fixture.text(), format!("{using}{}", garden_with(&format!("Plane{character}"))), "case: {character:?}");
        assert_eq!(fixture.selection(), (behind, behind), "case: {character:?}");
        fixture.type_text("x");
        assert_eq!(fixture.text(), format!("{using}{}", garden_with(&format!("Plane{character}x"))), "case: {character:?}");
    }
}

/// Covers AGENTS.md rule 25.
#[test]
fn insert_text_when_the_list_arrives_after_more_letters_were_typed_should_filter_it_by_the_word_as_it_is_now() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    service.hold_completions();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("plo");

    // Act
    service.answer_completion(0);
    fixture.settle();

    // Assert
    assert_eq!(complete_requests(&service), [(ByteOffset::new(body() + 1), CompletionTrigger::Typed('p'))], "only the first letter asked");
    assert_eq!(list_text(&fixture, "filterText").as_deref(), Some("plo"));
    assert_eq!(fixture.completion_list().get("span"), Some(&json!({ "start": body(), "end": body() + 3 })), "the span moved forward with the typing");
    assert_eq!(shown_texts(&fixture), owned(&["plot", "plots", "Plot"]));
}

#[test]
fn insert_text_when_a_new_list_is_asked_for_before_the_last_one_arrived_should_cancel_the_last_request() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    service.hold_completions();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("p");

    // Act
    fixture.type_text(" ");

    // Assert
    assert_eq!(complete_requests(&service).len(), 2);
    assert!(service.is_completion_cancelled(0), "the request no longer needed was dropped");
    assert_eq!(service.pending_completion_count(), 1);
}

#[test]
fn caret_document_start_when_a_list_has_not_arrived_should_cancel_the_request_and_open_no_list() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    service.hold_completions();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("p");

    // Act
    fixture.run("editor.caret-document-start", &[]);
    service.answer_completion(0);
    fixture.settle();

    // Assert
    assert!(service.is_completion_cancelled(0), "the caret left the word, so its list is no longer needed");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
}

#[test]
fn close_document_when_a_list_has_not_arrived_should_cancel_the_request() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    service.hold_completions();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("p");

    // Act
    let outcome = fixture.run("window.close-document", &[]);
    // EDITOR-081: the typed character left unsaved changes, so closing asks first; not saving closes the document.
    let answered = fixture.answer_question(&outcome, "dont-save");

    // Assert
    assert_eq!(answered, Some(CommandOutcome::Completed), "{outcome:?}");
    assert!(service.is_completion_cancelled(0));
}

#[test]
fn insert_text_when_the_language_service_fails_to_give_a_list_should_open_none_and_keep_typing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    service.hold_completions();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("p");
    service.answer_completion_with(0, Err(LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() }));
    fixture.settle();

    // Act
    let typed = fixture.run("editor.insert-text", &[("text", "l")]);

    // Assert
    assert_eq!(complete_requests(&service).len(), 1, "the editor asked once");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(typed, CommandOutcome::Completed);
    assert_eq!(fixture.text(), garden_with("pl"));
}

/// Covers COMPLETION-140 and COMPLETION-143.
#[test]
fn insert_text_when_the_selection_stays_still_should_describe_the_selected_item() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let items = garden_items(&mut item_fixture);
    let plot = items.iter().find(|item| item.display_text == "plot").map(|item| item.id).expect("the garden has a local named plot");
    let service = service_offering(items);
    service.describe_item(
        plot,
        CompletionDescription {
            parts: vec![
                DescriptionPart { text: "(local variable) ".to_owned(), classification: None },
                DescriptionPart { text: "Plot".to_owned(), classification: Some(Classification::new("type.class")) },
                DescriptionPart { text: " plot".to_owned(), classification: None },
            ],
        },
    );
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");

    // Act
    fixture.wait_for_description();

    // Assert
    assert_eq!(service.describe_calls().last(), Some(&(0, plot)), "the selected item was described");
    let expected = json!({ "parts": [
        { "text": "(local variable) ", "classification": null },
        { "text": "Plot", "classification": "type.class" },
        { "text": " plot", "classification": null },
    ] });
    assert_eq!(fixture.completion_list().get("description"), Some(&expected));
}

/// Covers COMPLETION-140.
#[test]
fn answer_description_when_the_description_has_not_arrived_should_show_none_until_it_does() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    service.hold_descriptions();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");
    fixture.wait_for_description();
    let waiting = fixture.completion_list().get("description").cloned();

    // Act
    service.answer_description(0);
    fixture.settle();

    // Assert
    assert_eq!(waiting, Some(Value::Null), "no description until the language service answers");
    let description = fixture.completion_list().get("description").cloned().unwrap_or(Value::Null);
    assert_eq!(description, json!({ "parts": [{ "text": "plot", "classification": null }] }));
}

/// Covers COMPLETION-140.
#[test]
fn select_next_when_a_description_is_shown_should_hide_it_at_once_and_describe_the_new_item_later() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let items = garden_items(&mut item_fixture);
    let plots = items.iter().find(|item| item.display_text == "plots").map(|item| item.id).expect("the garden has a local named plots");
    let service = service_offering(items);
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");
    fixture.wait_for_description();

    // Act
    fixture.run("completion.select-next", &[]);
    let at_once = fixture.completion_list().get("description").cloned();
    fixture.wait_for_description();

    // Assert
    assert_eq!(at_once, Some(Value::Null), "the old description disappears when the selection moves");
    assert_eq!(service.describe_calls().last(), Some(&(0, plots)));
    assert_eq!(fixture.completion_list().get("description"), Some(&json!({ "parts": [{ "text": "plots", "classification": null }] })));
}

/// Covers COMPLETION-140.
#[test]
fn select_next_when_a_description_has_not_arrived_should_cancel_its_request() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    service.hold_descriptions();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");
    fixture.wait_for_description();
    let asked = service.describe_calls().len();

    // Act
    fixture.run("completion.select-next", &[]);
    service.answer_description(0);
    fixture.settle();

    // Assert
    assert_eq!(asked, 1);
    assert!(service.is_description_cancelled(0), "the description of an item no longer selected is not needed");
    assert_eq!(fixture.completion_list().get("description"), Some(&Value::Null));
}

#[test]
fn answer_description_with_when_the_language_service_fails_should_show_no_description() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    service.hold_descriptions();
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");
    fixture.wait_for_description();

    // Act
    service.answer_description_with(0, Err(LanguageServiceError::Failed { message: "no symbol".to_owned() }));
    fixture.settle();

    // Assert
    assert_eq!(fixture.completion_list().get("description"), Some(&Value::Null));
    assert_eq!(shown_texts(&fixture).len(), 4, "the list stays as it was");
}

/// Covers COMPLETION-033.
#[test]
fn insert_text_when_an_equally_good_match_was_committed_before_should_select_it_in_another_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("Pl");
    let first_choice = selected_text(&fixture);
    let plot = index_of(&fixture, "Plot");
    fixture.run("completion.commit-item", &[("index", &plot)]);
    fixture.open("Shed.cs", GARDEN).expect("the second file opens");
    fixture.run("editor.set-selection", &[("anchor", &body().to_string())]);

    // Act
    fixture.type_text("Pl");

    // Assert
    assert_eq!(first_choice.as_deref(), Some("Plant"), "with no history the first equally good match is selected");
    assert_eq!(selected_text(&fixture).as_deref(), Some("Plot"), "the committed item is remembered for the application's life");
    assert_eq!(list_selection(&fixture).map(|(_, is_soft)| is_soft), Some(false));
}

/// Covers COMPLETION-010 and COMPLETION-034.
#[test]
fn complete_word_when_the_word_is_empty_should_softly_select_the_most_recently_committed_item_in_view() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("Pl");
    let plot = index_of(&fixture, "Plot");
    fixture.run("completion.commit-item", &[("index", &plot)]);
    fixture.run("editor.insert-text", &[("text", ";\n        ")]);

    // Act
    fixture.run("edit.complete-word", &[]);
    fixture.wait_for_completion();

    // Assert
    assert_eq!(selected_text(&fixture).as_deref(), Some("Plot"));
    let (index, is_soft) = list_selection(&fixture).expect("an item is selected");
    assert!(is_soft, "an empty word selects softly");
    assert!(first_visible_row(&fixture).is_some_and(|row| row <= index), "the selected item is scrolled into view");
}

/// Covers COMPLETION-080 and COMPLETION-081.
#[test]
fn toggle_completion_mode_when_run_should_open_later_lists_in_suggestion_mode_with_the_typed_text_row() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    let before = fixture.state().get("completionMode").cloned();

    // Act
    let outcome = fixture.run("edit.toggle-completion-mode", &[]);
    fixture.type_text("pl");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(before, Some(json!("completion")), "completion mode is the default");
    assert_eq!(fixture.state().get("completionMode"), Some(&json!("suggestion")));
    assert_eq!(list_text(&fixture, "mode").as_deref(), Some("suggestion"));
    assert_eq!(list_text(&fixture, "typedTextRow").as_deref(), Some("pl"));
    assert_eq!(list_selection(&fixture), Some((0, true)), "the best match is softly selected");
}

/// Covers COMPLETION-081.
#[test]
fn insert_text_when_the_list_is_in_completion_mode_should_show_no_typed_text_row() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");

    // Act
    fixture.type_text("pl");

    // Assert
    assert_eq!(fixture.completion_list().get("typedTextRow"), Some(&Value::Null));
}

/// Covers COMPLETION-080.
#[test]
fn toggle_completion_mode_when_run_twice_should_apply_to_every_document_and_return_to_completion_mode() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");

    // Act
    fixture.run("edit.toggle-completion-mode", &[]);
    fixture.open("Shed.cs", GARDEN).expect("the second file opens");
    let in_another_document = fixture.state().get("completionMode").cloned();
    fixture.run("edit.toggle-completion-mode", &[]);

    // Assert
    assert_eq!(in_another_document, Some(json!("suggestion")), "the mode is the application's, not a document's");
    assert_eq!(fixture.state().get("completionMode"), Some(&json!("completion")));
}

/// Returns the mode lists open in, as the state of a document shows it; opens one first when none is open.
fn mode_of(fixture: &EditorFixture) -> Option<String> {
    if fixture.active_path().is_none() {
        fixture.open("Garden.cs", GARDEN).ok()?;
    }
    fixture.state().get("completionMode").and_then(Value::as_str).map(str::to_owned)
}

/// Returns what the settings file in `folder` holds, or `null` when there is none.
fn settings_in(folder: &Path) -> Value {
    fs::read(folder.join("settings.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Covers COMPLETION-080: the settings file says in which mode Rustide starts, and what it does not allow is as if the user had chosen nothing.
#[test]
fn register_text_editor_when_the_settings_file_has_a_default_mode_should_start_in_it() {
    // Arrange
    let cases = [
        ("nothing chosen", json!({}), "completion"),
        ("automatic", json!({ DEFAULT_MODE: "automatic" }), "completion"),
        ("automatic, whatever the last mode", json!({ DEFAULT_MODE: "automatic", LAST_MODE: "suggestion" }), "completion"),
        ("nothing chosen, whatever the last mode", json!({ LAST_MODE: "suggestion" }), "completion"),
        ("tab-only", json!({ DEFAULT_MODE: "tab-only" }), "suggestion"),
        ("tab-only, whatever the last mode", json!({ DEFAULT_MODE: "tab-only", LAST_MODE: "completion" }), "suggestion"),
        ("last used, the first time", json!({ DEFAULT_MODE: "last-used" }), "completion"),
        ("last used", json!({ DEFAULT_MODE: "last-used", LAST_MODE: "suggestion" }), "suggestion"),
        ("last used, the other mode", json!({ DEFAULT_MODE: "last-used", LAST_MODE: "completion" }), "completion"),
        ("last used, an unknown mode", json!({ DEFAULT_MODE: "last-used", LAST_MODE: "sometimes" }), "completion"),
        ("last used, no mode", json!({ DEFAULT_MODE: "last-used", LAST_MODE: 1 }), "completion"),
        ("an unknown choice", json!({ DEFAULT_MODE: "suggestion" }), "completion"),
        ("another case", json!({ DEFAULT_MODE: "Tab-Only" }), "completion"),
        ("another type", json!({ DEFAULT_MODE: ["tab-only"] }), "completion"),
    ];

    for (case, values, expected) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        fs::write(folder.path().join("settings.json"), values.to_string()).expect("the settings file can be written");

        // Act
        let fixture = EditorFixture::with_settings_folder(Some(folder.path())).expect("the shell can be set up");

        // Assert
        assert_eq!(mode_of(&fixture).as_deref(), Some(expected), "case: {case}");
    }
}

/// Covers COMPLETION-080 and COMPLETION-081: lists open in the mode that the default asks for.
#[test]
fn insert_text_when_the_default_mode_is_tab_only_should_open_the_list_in_suggestion_mode() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.choose_setting(DEFAULT_MODE, json!("tab-only"));

    // Act
    fixture.type_text("pl");

    // Assert
    assert_eq!(list_text(&fixture, "mode").as_deref(), Some("suggestion"));
    assert_eq!(list_text(&fixture, "typedTextRow").as_deref(), Some("pl"));
}

/// Covers COMPLETION-080: choosing another default takes effect at once, as if Rustide had just started, and a change of any other setting leaves the mode the
/// user switched to alone.
#[test]
fn toggle_completion_mode_when_the_settings_change_should_count_until_another_default_is_chosen() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let toggle = || {
        fixture.run("edit.toggle-completion-mode", &[]);
        mode_of(&fixture)
    };
    let choose = |name: &'static str, value: Value| {
        fixture.choose_setting(name, value);
        mode_of(&fixture)
    };

    // Act
    let seen = [
        ("at the start", mode_of(&fixture), "completion"),
        ("switched", toggle(), "suggestion"),
        ("another setting changes", choose("editor.horizontal-scroll-bar-location", json!("in-bottom-bar")), "suggestion"),
        ("tab-only is chosen", choose(DEFAULT_MODE, json!("tab-only")), "suggestion"),
        ("switched", toggle(), "completion"),
        ("another setting changes again", choose("editor.horizontal-scroll-bar-location", json!("adjust")), "completion"),
        ("last used is chosen, with no last mode", choose(DEFAULT_MODE, json!("last-used")), "completion"),
        ("switched", toggle(), "suggestion"),
        ("automatic is chosen", choose(DEFAULT_MODE, json!("automatic")), "completion"),
        ("last used is chosen again", choose(DEFAULT_MODE, json!("last-used")), "suggestion"),
        ("switched back", toggle(), "completion"),
        ("tab-only is chosen again", choose(DEFAULT_MODE, json!("tab-only")), "suggestion"),
    ];

    // Assert
    for (index, (case, mode, expected)) in seen.into_iter().enumerate() {
        assert_eq!(mode.as_deref(), Some(expected), "step {index}: {case}");
    }
}

/// Covers COMPLETION-080: with `last-used` the mode in use when Rustide closes is the one it starts in; with the other choices the switch is forgotten.
#[test]
fn toggle_completion_mode_when_rustide_starts_again_should_be_kept_only_with_last_used() {
    // Arrange
    let cases = [("automatic", "completion", "completion"), ("tab-only", "suggestion", "suggestion"), ("last-used", "completion", "suggestion")];

    for (default_mode, first, second) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        fs::write(folder.path().join("settings.json"), json!({ DEFAULT_MODE: default_mode }).to_string()).expect("the settings file can be written");
        let start = || EditorFixture::with_settings_folder(Some(folder.path())).expect("the shell can be set up");

        // Act
        let fixture = start();
        let at_first = mode_of(&fixture);
        fixture.run("edit.toggle-completion-mode", &[]);
        let switched = mode_of(&fixture);
        fixture.quit();
        let saved = settings_in(folder.path());
        let again = mode_of(&start());

        // Assert
        let kept = (default_mode == "last-used").then(|| json!("suggestion"));
        assert_eq!(at_first.as_deref(), Some(first), "{default_mode}: the first start");
        assert_ne!(switched, at_first, "{default_mode}: the key switches");
        assert_eq!(again.as_deref(), Some(second), "{default_mode}: the second start");
        assert_eq!(saved.get(LAST_MODE), kept.as_ref(), "{default_mode}: the settings file: {saved}");
        assert_eq!(saved.get(DEFAULT_MODE), Some(&json!(default_mode)), "{default_mode}: switching does not change the default");
    }
}

/// Covers COMPLETION-082.
#[test]
fn insert_text_when_a_space_is_typed_in_suggestion_mode_should_type_it_after_the_word_without_committing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.run("edit.toggle-completion-mode", &[]);
    fixture.type_text("pl");
    let mode = list_text(&fixture, "mode");
    service.offer_no_completions();

    // Act
    fixture.type_text(" ");

    // Assert
    assert_eq!(mode.as_deref(), Some("suggestion"), "the list was open in suggestion mode");
    assert_eq!(fixture.text(), garden_with("pl "));
}

/// Covers COMPLETION-082.
#[test]
fn commit_when_the_list_is_in_suggestion_mode_should_commit_the_softly_selected_item() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.run("edit.toggle-completion-mode", &[]);
    fixture.type_text("pl");

    // Act
    fixture.run("completion.commit", &[]);

    // Assert
    assert_eq!(fixture.text(), garden_with("plot"));
}

/// Covers COMPLETION-009.
#[test]
fn insert_text_when_the_language_requires_suggestion_mode_should_open_the_list_in_it_whatever_the_users_mode() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let suggested = named_item(&mut item_fixture, "plot1", CompletionItemKind::LocalOrParameter);
    let service = Arc::new(FakeLanguageService::default());
    service.hold_completions();
    open_with_caret(&fixture, &service, &garden_with("Plot "), body() + 5).expect("the file opens");
    fixture.type_text("p");
    let version = service.complete_calls().first().map(|(_, snapshot, _, _)| snapshot.version()).expect("the editor asked for a list");
    let list =
        CompletionList { version, span: ByteOffset::new(body() + 5)..ByteOffset::new(body() + 6), items: vec![suggested], is_suggestion_mode_required: true };

    // Act
    service.answer_completion_with(0, Ok(Some(list)));
    fixture.settle();

    // Assert
    assert_eq!(fixture.state().get("completionMode"), Some(&json!("completion")), "the user's mode is unchanged");
    assert_eq!(list_text(&fixture, "mode").as_deref(), Some("suggestion"));
    assert_eq!(list_selection(&fixture).map(|(_, is_soft)| is_soft), Some(true));
}

/// Covers COMPLETION-020, COMPLETION-022, COMPLETION-025 and COMPLETION-041.
#[test]
fn insert_text_when_the_list_opens_should_show_each_item_as_automation_reads_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let predicate = item_fixture.create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Predicate".to_owned()),
        display_suffix: Override::Fixed("<>".to_owned()),
        secondary_text: Override::Fixed(String::new()),
        kind: Override::Fixed(CompletionItemKind::Delegate),
        accessibility: Override::Fixed(Accessibility::Public),
        ..CompletionItemOverrides::default()
    });
    let prune = item_fixture.create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Prune".to_owned()),
        display_suffix: Override::Fixed(String::new()),
        secondary_text: Override::Fixed(String::new()),
        kind: Override::Fixed(CompletionItemKind::Method),
        accessibility: Override::Fixed(Accessibility::Private),
        ..CompletionItemOverrides::default()
    });
    let service = service_offering(vec![prune.clone(), predicate.clone()]);
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");

    // Act
    fixture.type_text("Pr");

    // Assert
    let expected = json!([
        { "id": predicate.id.get(), "text": "Predicate", "suffix": "<>", "secondaryText": "", "kind": "delegate", "accessibility": "public", "matchedRanges": [[0, 2]] },
        { "id": prune.id.get(), "text": "Prune", "suffix": "", "secondaryText": "", "kind": "method", "accessibility": "private", "matchedRanges": [[0, 2]] },
    ]);
    assert_eq!(fixture.completion_list().get("items"), Some(&expected));
}

/// Covers COMPLETION-020, COMPLETION-121 and COMPLETION-160.
#[test]
fn insert_text_when_the_list_has_every_kind_should_name_each_kind_and_accessibility_in_the_state() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let kinds = [
        (CompletionItemKind::Namespace, "namespace", Accessibility::Public),
        (CompletionItemKind::Class, "class", Accessibility::Internal),
        (CompletionItemKind::Structure, "structure", Accessibility::Public),
        (CompletionItemKind::Interface, "interface", Accessibility::Public),
        (CompletionItemKind::Enum, "enum", Accessibility::Public),
        (CompletionItemKind::Delegate, "delegate", Accessibility::Public),
        (CompletionItemKind::Constant, "constant", Accessibility::Private),
        (CompletionItemKind::Field, "field", Accessibility::Protected),
        (CompletionItemKind::Event, "event", Accessibility::Public),
        (CompletionItemKind::Property, "property", Accessibility::Public),
        (CompletionItemKind::Method, "method", Accessibility::Public),
        (CompletionItemKind::ExtensionMethod, "extensionMethod", Accessibility::Public),
        (CompletionItemKind::LocalOrParameter, "localOrParameter", Accessibility::Public),
        (CompletionItemKind::Keyword, "keyword", Accessibility::Public),
        (CompletionItemKind::Snippet, "snippet", Accessibility::Public),
        (CompletionItemKind::EnumMember, "enumMember", Accessibility::Public),
        (CompletionItemKind::Other, "other", Accessibility::Public),
    ];
    let items: Vec<CompletionItem> = kinds
        .iter()
        .enumerate()
        .map(|(index, (kind, _, accessibility))| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{index:02}")),
                kind: Override::Fixed(*kind),
                accessibility: Override::Fixed(*accessibility),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let service = service_offering(items);
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");

    // Act
    fixture.type_text(".");

    // Assert
    let list = fixture.completion_list();
    let shown = list.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let names: Vec<(String, String)> = shown
        .iter()
        .map(|item| {
            (
                item.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned(),
                item.get("accessibility").and_then(Value::as_str).unwrap_or_default().to_owned(),
            )
        })
        .collect();
    let expected: Vec<(String, String)> = kinds
        .iter()
        .map(|(_, name, accessibility)| {
            let accessibility = match accessibility {
                Accessibility::Public => "public",
                Accessibility::Protected => "protected",
                Accessibility::Internal => "internal",
                Accessibility::Private => "private",
            };
            ((*name).to_owned(), accessibility.to_owned())
        })
        .collect();
    assert_eq!(names, expected, "the items are shown in alphabetical order, which is the order of the table");
}

/// Covers COMPLETION-040 and COMPLETION-041.
#[test]
fn insert_text_when_the_filter_matches_word_starts_should_mark_the_matched_letters() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");

    // Act
    fixture.type_text("SB");

    // Assert
    assert_eq!(shown_texts(&fixture), owned(&["SafeBuffer"]));
    let matched = fixture.completion_list().pointer("/items/0/matchedRanges").cloned();
    assert_eq!(matched, Some(json!([[0, 1], [4, 5]])), "the S of Safe and the B of Buffer");
}

/// Covers COMPLETION-160.
#[test]
fn insert_text_when_the_list_opens_should_show_a_button_for_each_kind_present_in_the_bar_order() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");

    // Act
    fixture.type_text(".");

    // Assert
    let expected = vec![("class".to_owned(), false, false), ("method".to_owned(), false, false), ("localOrParameter".to_owned(), false, false)];
    assert_eq!(kind_buttons(&fixture), expected);
}

/// Covers COMPLETION-161 and COMPLETION-164.
#[test]
fn filter_methods_when_run_twice_should_show_only_methods_then_every_kind_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, &garden_with("plot"), body() + 4).expect("the file opens");
    fixture.type_text(".");

    // Act
    let outcome = fixture.run("completion.filter-methods", &[]);
    let filtered = (shown_texts(&fixture), kind_buttons(&fixture));
    fixture.run("completion.filter-methods", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let (texts, buttons) = filtered;
    assert_eq!(texts, owned(&["Plant", "Water"]));
    let on_methods = vec![("class".to_owned(), false, true), ("method".to_owned(), true, false), ("localOrParameter".to_owned(), false, true)];
    assert_eq!(buttons, on_methods, "while a filter is on, the buttons that are off are dimmed");
    assert_eq!(shown_texts(&fixture).len(), 8, "turning the last filter off shows every kind again");
    assert!(kind_buttons(&fixture).iter().all(|(_, is_on, is_dimmed)| !is_on && !is_dimmed));
}

/// Covers COMPLETION-161.
#[test]
fn filter_classes_and_filter_methods_when_both_are_on_should_show_both_kinds_filtered_by_the_word() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("pl");

    // Act
    fixture.run("completion.filter-classes", &[]);
    fixture.run("completion.filter-methods", &[]);

    // Assert
    assert_eq!(shown_texts(&fixture), owned(&["Plant", "Plot"]), "the filter text still applies");
}

/// Covers COMPLETION-161.
#[test]
fn insert_text_when_a_kind_has_no_matching_item_should_dim_its_button() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = service_offering(garden_items(&mut item_fixture));
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");

    // Act
    fixture.type_text("gr");

    // Assert
    assert_eq!(shown_texts(&fixture), owned(&["greeting"]));
    let expected = vec![("class".to_owned(), false, true), ("method".to_owned(), false, true), ("localOrParameter".to_owned(), false, false)];
    assert_eq!(kind_buttons(&fixture), expected);
}

/// Covers COMPLETION-023 and COMPLETION-162.
#[test]
fn insert_text_when_the_filter_reaches_two_letters_should_add_the_items_of_namespaces_not_imported() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let mut items = garden_items(&mut item_fixture);
    items.push(unimported_plane(&mut item_fixture));
    let service = service_offering(items);
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("P");
    let one_letter = (shown_texts(&fixture), expander(&fixture));

    // Act
    fixture.type_text("l");

    // Assert
    let (texts, one_letter_expander) = one_letter;
    assert!(!texts.contains(&"Plane".to_owned()), "a one-letter filter shows no item of a namespace not imported: {texts:?}");
    assert_eq!(one_letter_expander.map(|(_, is_filled)| is_filled), Some(false));
    assert_eq!(shown_texts(&fixture), owned(&["Plant", "Plot", "Plane", "plot", "plots"]), "COMPLETION-031: imported items first within a group");
    assert_eq!(expander(&fixture), Some((true, true)));
    let plane = fixture.completion_list().pointer("/items/2/secondaryText").cloned();
    assert_eq!(plane, Some(json!("System.Numerics")), "the namespace is shown at the row's right end");
}

/// Covers COMPLETION-023: once added, the items stay for one letter, and nothing is asked of the language service for it.
#[test]
fn delete_backward_when_items_of_namespaces_not_imported_were_added_should_keep_them_without_asking_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let mut items = garden_items(&mut item_fixture);
    items.push(unimported_plane(&mut item_fixture));
    let service = service_offering(items);
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("Pl");

    // Act
    fixture.run("editor.delete-backward", &[]);

    // Assert
    assert!(shown_texts(&fixture).contains(&"Plane".to_owned()), "{:?}", shown_texts(&fixture));
    assert_eq!(expander(&fixture), Some((true, true)));
    assert_eq!(complete_requests(&service).len(), 1, "the list has all it needs");
}

/// Covers COMPLETION-023 and COMPLETION-162.
#[test]
fn toggle_expander_when_one_letter_is_typed_should_add_the_items_of_namespaces_not_imported() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let mut items = garden_items(&mut item_fixture);
    items.push(unimported_plane(&mut item_fixture));
    let service = service_offering(items);
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("P");

    // Act
    let outcome = fixture.run("completion.toggle-expander", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(shown_texts(&fixture).contains(&"Plane".to_owned()), "{:?}", shown_texts(&fixture));
    assert_eq!(expander(&fixture), Some((true, true)));
}

/// Covers COMPLETION-162: the setting decides how a list opens, and the expander still changes the open one.
#[test]
fn insert_text_when_unimported_items_are_chosen_or_not_should_open_the_list_with_or_without_them() {
    for is_shown in [true, false] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let mut item_fixture = CompletionItemFixture::default();
        let mut items = garden_items(&mut item_fixture);
        items.push(unimported_plane(&mut item_fixture));
        let service = service_offering(items);
        open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
        fixture.choose_setting(SHOW_UNIMPORTED_ITEMS, json!(is_shown));

        // Act
        fixture.type_text("Pl");
        let opened = (shown_texts(&fixture).contains(&"Plane".to_owned()), expander(&fixture));
        fixture.run("completion.toggle-expander", &[]);

        // Assert
        assert_eq!(opened, (is_shown, Some((is_shown, is_shown))), "{is_shown}");
        assert_eq!(shown_texts(&fixture).contains(&"Plane".to_owned()), !is_shown, "{is_shown}: the expander changes the open list");
    }
}

/// Covers OPTCSHARP-012: the settings on Text Editor > C# > Completion List, which agents may change.
#[test]
fn options_page_should_show_the_completion_settings_in_their_group() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.context.update(|app| {
        for (id, name, parent, place) in [("text-editor", "Text Editor", None, None), ("text-editor.c-sharp", "C#", Some("text-editor"), Some(10))] {
            let entry = OptionsEntry { id, name, parent, place: place.map(GroupPlace::new), search_words: &[] };
            register_options_entry(app, entry).expect("the option entry is new");
        }
    });

    // Act
    let outcome = fixture.run("tools.options", &[("page", COMPLETION_PAGE)]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let window = fixture.context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or(Value::Null);
    assert_eq!(window.pointer("/contents/0/heading"), Some(&json!("Completion")));
    let settings = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or(Value::Null);
    let labels = [
        (SHOW_AFTER_DELETING, "Show completion list after a character is deleted", false),
        (SHOW_ITEM_FILTERS, "Show completion item filters", true),
        (SHOW_UNIMPORTED_ITEMS, "Show items from unimported namespaces", true),
    ];
    for (index, (name, label, default)) in labels.into_iter().enumerate() {
        let item = window.pointer(&format!("/contents/0/items/{index}")).cloned().unwrap_or(Value::Null);
        let shown = ["setting", "label", "value"].map(|field| item.get(field).cloned().unwrap_or(Value::Null));
        assert_eq!(shown, [json!(name), json!(label), json!(default)], "{item}");
        let listed = settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&json!(name)))).cloned().unwrap_or(Value::Null);
        assert_eq!((listed.get("page"), listed.get("isForUserOnly")), (Some(&json!(COMPLETION_PAGE)), Some(&json!(false))), "{listed}");
    }
}

/// Covers COMPLETION-162 and COMPLETION-164.
#[test]
fn toggle_expander_when_run_twice_should_remove_then_restore_the_items_of_namespaces_not_imported() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let mut items = garden_items(&mut item_fixture);
    items.push(unimported_plane(&mut item_fixture));
    let service = service_offering(items);
    open_with_caret(&fixture, &service, GARDEN, body()).expect("the file opens");
    fixture.type_text("Pl");

    // Act
    let outcome = fixture.run("completion.toggle-expander", &[]);
    let removed = (shown_texts(&fixture), expander(&fixture));
    fixture.run("completion.toggle-expander", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let (texts, removed_expander) = removed;
    assert_eq!(texts, owned(&["Plant", "Plot", "plot", "plots"]));
    assert_eq!(removed_expander.map(|(_, is_filled)| is_filled), Some(false), "the expander is not filled while its items are off");
    assert_eq!(shown_texts(&fixture), owned(&["Plant", "Plot", "Plane", "plot", "plots"]));
    assert_eq!(expander(&fixture), Some((true, true)));
}
