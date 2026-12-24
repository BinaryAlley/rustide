//! Integration tests for the page Text Editor > General of the options window.

use rustide_commands::CommandOutcome;
use rustide_user_interface::{OptionsEntry, StateRegistry, register_options_entry};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Opens the page and returns its groups as agents read them.
///
/// # Errors
///
/// Returns why the page could not be opened.
fn groups_of_the_page(fixture: &EditorFixture) -> Result<Vec<Value>, String> {
    contents_of_page(fixture, "text-editor.general")
}

/// Opens the page called `page` of the section Text Editor and returns what is on it as agents read it.
///
/// # Errors
///
/// Returns why the page could not be opened.
pub(crate) fn contents_of_page(fixture: &EditorFixture, page: &str) -> Result<Vec<Value>, String> {
    let entry = OptionsEntry { id: "text-editor", name: "Text Editor", parent: None, place: None, search_words: &[] };
    fixture.context.update(|app| register_options_entry(app, entry)).map_err(|error| error.to_string())?;
    let outcome = fixture.run("tools.options", &[("page", page)]);
    if outcome != CommandOutcome::Completed {
        return Err(format!("{outcome:?}"));
    }
    let window = fixture.context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or_default();
    Ok(window.get("contents").and_then(Value::as_array).cloned().unwrap_or_default())
}

/// Returns what stands in the top line of `group`: its name, or the text of its check box.
fn heading_of(group: &Value) -> String {
    let heading = group.get("heading").unwrap_or(&Value::Null);
    heading.as_str().or_else(|| heading.get("label")?.as_str()).unwrap_or_default().to_owned()
}

/// Returns the labels in `items` from top to bottom, those inside a frame behind its heading and a ">". A text without a control is left out.
pub(crate) fn labels_of(items: &[Value]) -> Vec<String> {
    let mut labels = Vec::new();
    for item in items {
        if let Some(inside) = item.get("items").and_then(Value::as_array) {
            let heading = heading_of(item);
            labels.push(heading.clone());
            labels.extend(labels_of(inside).into_iter().map(|label| format!("{heading} > {label}")));
        } else if let Some(label) = item.get("label").and_then(Value::as_str) {
            labels.push(label.to_owned());
        }
    }
    labels
}

/// Returns every control in `items`, those that are headings and those inside frames too.
pub(crate) fn controls_of(items: &[Value]) -> Vec<Value> {
    let mut controls = Vec::new();
    for item in items {
        if let Some(inside) = item.get("items").and_then(Value::as_array) {
            controls.extend(item.get("heading").filter(|heading| heading.is_object()).cloned());
            controls.extend(controls_of(inside));
        } else if item.get("label").is_some() {
            controls.push(item.clone());
        }
    }
    controls
}

/// Covers OPTEDITOR-001: the page has the two groups with every row, in the order of the specification.
#[test]
fn options_page_when_it_is_shown_should_have_every_row_in_its_place() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let settings = [
        "Drag and drop text editing",
        "Select subword on double click",
        "Cut or Copy the current line without selection",
        "Automatic delimiter highlighting",
        "Track changes",
        "Track changes > Tracking mode",
        "Auto-detect UTF-8 encoding without signature",
        "Follow project coding conventions",
        "Enable audio cues",
        "Enable mouse click to perform Go to Definition",
        "Enable mouse click to perform Go to Definition > Use modifier key:",
        "Enable mouse click to perform Go to Definition > Open definition in peek view",
        "Enable image hover preview",
        "Sticky scroll",
        "Sticky scroll > Group the current scopes within a scrollable region of the editor window",
        "Sticky scroll > Maximum sticky lines:",
        "Sticky scroll > When number of scopes exceeds the maximum:",
    ];
    let display = [
        "View whitespace",
        "Automatically indent when word wrap is enabled",
        "View bidirectional text control characters",
        "View zero-width characters",
        "Enable brace pair colorization",
        "Automatically surround selections when typing quotes or brackets",
        "Selection margin",
        "Indicator margin",
        "Highlight current line",
        "Show structure guide lines",
        "Show error squiggles",
        "Show selection matches",
        "Show file health indicator",
        "Line spacing",
        "Show editing context in the editor",
        "Show editing context in the editor > Line/Col",
        "Show editing context in the editor > Selections",
        "Show editing context in the editor > Insert/Overwrite",
        "Show editing context in the editor > Tab/Space",
        "Show editing context in the editor > Line endings",
    ];

    // Act
    let groups = groups_of_the_page(&fixture).expect("the page opens");

    // Assert
    let headings: Vec<String> = groups.iter().map(heading_of).collect();
    assert_eq!(headings, ["Settings", "Display"]);
    let rows: Vec<Vec<String>> = groups.iter().map(|group| labels_of(group.get("items").and_then(Value::as_array).map_or(&[], Vec::as_slice))).collect();
    assert_eq!(rows, [settings.map(str::to_owned).to_vec(), display.map(str::to_owned).to_vec()]);
}

/// Covers OPTEDITOR-001 and OPTIONS-033: a row works when its setting exists, and is shown as not implemented as long as it does not.
#[test]
fn options_page_when_it_is_shown_should_mark_the_rows_without_a_setting_as_not_implemented() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let controls = controls_of(&groups_of_the_page(&fixture).expect("the page opens"));

    // Assert
    let disagreeing: Vec<&Value> = controls
        .iter()
        .filter(|control| control.get("setting").is_some_and(Value::is_string) != (control.get("isImplemented") == Some(&json!(true))))
        .collect();
    assert_eq!(disagreeing, Vec::<&Value>::new());
    let working: Vec<&str> = controls.iter().filter_map(|control| control.get("setting")?.as_str()).collect();
    assert_eq!(
        working,
        [
            "editor.drag-and-drop-text-editing",
            "editor.select-subword-on-double-click",
            "editor.cut-or-copy-line-without-selection",
            "editor.automatic-delimiter-highlighting",
            "editor.track-changes",
            "editor.change-tracking-mode",
            "editor.auto-detect-utf8-encoding",
            "editor.follow-project-coding-conventions",
            "editor.enable-go-to-definition-on-click",
            "editor.go-to-definition-click-modifier",
            "editor.open-definition-in-peek-view",
            "editor.sticky-scroll",
            "editor.maximum-sticky-lines",
            "editor.sticky-lines-to-prefer",
            "editor.view-white-space",
            "editor.view-bidirectional-control-characters",
            "editor.view-zero-width-characters",
            "editor.brace-pair-colorization",
            "editor.surround-selections",
            "editor.selection-margin",
            "editor.indicator-margin",
            "editor.highlight-current-line",
            "editor.show-structure-guide-lines",
            "editor.show-error-squiggles",
            "editor.show-selection-matches",
            "editor.show-file-health-indicator",
            "editor.line-spacing",
            "editor.show-editing-context",
            "editor.show-caret-position",
            "editor.show-selection-count",
            "editor.show-typing-mode",
            "editor.show-indentation",
            "editor.show-line-endings",
        ]
    );
}

/// Covers OPTEDITOR-001, EDITOR-007 and GODEF-007: the lists offer what their settings take, and agents may change both.
#[test]
fn options_settings_when_read_should_say_what_the_lists_of_the_page_take() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let cases = [("editor.change-tracking-mode", json!(["git", "file"])), ("editor.go-to-definition-click-modifier", json!(["alt", "ctrl", "ctrl-alt"]))];

    // Act
    let listed = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();

    // Assert
    for (name, values) in cases {
        let setting = listed.as_array().into_iter().flatten().find(|setting| setting.get("name") == Some(&json!(name))).cloned().unwrap_or_default();
        assert_eq!(setting.get("page"), Some(&json!("text-editor.general")), "{name}");
        assert_eq!(setting.get("allowed").and_then(|allowed| allowed.get("values")), Some(&values), "{name}");
        assert_eq!(setting.get("isForUserOnly"), Some(&json!(false)), "{name}");
    }
}

/// Covers OPTEDITOR-001 and OPTIONS-041: the rows below "Enable mouse click to perform Go to Definition" can be used only while it is on.
#[test]
fn options_page_when_going_to_definitions_by_click_is_off_should_disable_the_rows_below_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.choose_setting("editor.enable-go-to-definition-on-click", json!(false));

    // Act
    let controls = controls_of(&groups_of_the_page(&fixture).expect("the page opens"));

    // Assert
    let is_enabled = |setting: &str| controls.iter().find(|control| control.get("setting") == Some(&json!(setting)))?.get("isEnabled")?.as_bool();
    assert_eq!(is_enabled("editor.enable-go-to-definition-on-click"), Some(true));
    assert_eq!(is_enabled("editor.go-to-definition-click-modifier"), Some(false));
    assert_eq!(is_enabled("editor.open-definition-in-peek-view"), Some(false));
}
