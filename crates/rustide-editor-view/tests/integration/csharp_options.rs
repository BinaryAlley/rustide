//! Integration tests for the page Text Editor > C# > Advanced of the options window without a C# language service.

use rustide_commands::CommandOutcome;
use rustide_user_interface::{GroupPlace, OptionsEntry, StateRegistry, register_options_entry};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Covers OPTCSHARP-004 and SYNTAX-091: the settings that the C# language brings are shown as not implemented while there is nothing that would follow them,
/// and the groups are in the order of the specification.
#[test]
fn options_page_when_there_is_no_csharp_language_service_should_show_its_settings_as_not_implemented() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.context.update(|app| {
        for (id, name, parent, place) in [("text-editor", "Text Editor", None, None), ("text-editor.c-sharp", "C#", Some("text-editor"), Some(10))] {
            let entry = OptionsEntry { id, name, parent, place: place.map(GroupPlace::new), search_words: &[] };
            register_options_entry(app, entry).expect("the option entry is new");
        }
    });

    // Act
    let outcome = fixture.run("tools.options", &[("page", "text-editor.c-sharp.advanced")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let window = fixture.context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or_default();
    let groups = window.get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
    let headings: Vec<&str> = groups.iter().filter_map(|group| group.get("heading")?.as_str()).collect();
    assert_eq!(
        headings,
        ["Using Directives", "Highlighting", "Outlining", "Fading", "Editor Help", "Regular Expressions", "JSON strings", "Inheritance Margin"]
    );
    let planned: Vec<&str> = groups
        .iter()
        .filter_map(|group| group.get("items")?.as_array())
        .flatten()
        .filter(|item| item.get("isImplemented") == Some(&json!(false)))
        .filter_map(|item| item.get("label")?.as_str())
        .collect();
    let expected = [
        "Place 'System' directives first when sorting usings",
        "Separate using directive groups",
        "Collapse #regions when collapsing to definitions",
        "Fade out unused members",
        "Colorize regular expressions",
        "Show completion list",
        "Colorize JSON strings",
    ];
    assert_eq!(planned, expected, "COMPLETION-182 and USINGS-022");
}
