//! Integration tests for the page Text Editor > Advanced of the options window.

use rustide_commands::CommandOutcome;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    editor_options::{contents_of_page, controls_of, labels_of},
};

/// The page.
const PAGE: &str = "text-editor.advanced";

/// Returns the settings of `controls` that work, from top to bottom.
fn working_settings(controls: &[Value]) -> Vec<&str> {
    controls.iter().filter_map(|control| control.get("setting")?.as_str()).collect()
}

/// Covers OPTEDITOR-002: the page has every row, in the order of the specification, and none of those that are left out.
#[test]
fn options_page_when_it_is_shown_should_have_every_row_in_its_place() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let contents = contents_of_page(&fixture, PAGE).expect("the page opens");

    // Assert
    assert_eq!(
        labels_of(&contents),
        [
            "Difference display mode:",
            "Show the difference overview margin",
            "Click to peek in margin:",
            "Word based suggestions in files without language support",
            "Default completion mode:",
            "Allow reference hints to displace the caret line",
            "Show file level reference hints",
            "Use box selection",
            "Use adaptive formatting",
            "Use indexing with Find in Files",
            "Copy rich text on copy/cut",
            "Copy rich text on copy/cut > Max length:",
            "Touchpad and mouse wheel scrolling sensitivity",
            "Touchpad and mouse wheel scrolling sensitivity > Vertical scrolling sensitivity (lines per scroll):",
            "Touchpad and mouse wheel scrolling sensitivity > Horizontal scrolling sensitivity (characters per scroll):",
            "Editor horizontal scrollbar location:",
            "Text rendering method",
        ]
    );
}

/// Covers OPTEDITOR-002 and OPTIONS-033: a row works when its setting exists, and is shown as not implemented as long as it does not.
#[test]
fn options_page_when_it_is_shown_should_mark_the_rows_without_a_setting_as_not_implemented() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let controls = controls_of(&contents_of_page(&fixture, PAGE).expect("the page opens"));

    // Assert
    let disagreeing: Vec<&Value> = controls
        .iter()
        .filter(|control| control.get("setting").is_some_and(Value::is_string) != (control.get("isImplemented") == Some(&json!(true))))
        .collect();
    assert_eq!(disagreeing, Vec::<&Value>::new());
    // Only Windows lets a program put the colors beside the text that gpui has copied.
    let rich_text = ["editor.copy-rich-text", "editor.rich-text-maximum-length"];
    let (of_rich_text, others): (Vec<&str>, Vec<&str>) = working_settings(&controls).into_iter().partition(|name| rich_text.contains(name));
    assert_eq!(of_rich_text, if cfg!(windows) { rich_text.to_vec() } else { Vec::new() });
    assert_eq!(
        others,
        [
            "comparison.display-mode",
            "comparison.show-overview-margin",
            "comparison.open-from-margin",
            "completion-list.default-mode",
            "editor.box-selection",
            "editor.adaptive-formatting",
            "editor.vertical-scrolling-sensitivity",
            "editor.horizontal-scrolling-sensitivity",
            "editor.horizontal-scroll-bar-location",
        ]
    );
}

/// Covers OPTEDITOR-002, OPTIONS-081, COMPARE-091, COMPARE-092, COMPARE-094, COMPLETION-080, EDITOR-040, EDITOR-143, EDITOR-144 and EDITOR-145: each setting of
/// the page has the default of its specification, says what it takes, and agents may change it.
#[test]
fn options_settings_when_read_should_have_the_defaults_and_the_page_of_the_specification() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let choice = |values: Value| json!({ "kind": "choice", "values": values });
    let of_rich_text = [
        ("editor.copy-rich-text", json!(true), json!({ "kind": "boolean" })),
        ("editor.rich-text-maximum-length", json!(10_240), json!({ "kind": "number", "minimum": 1, "maximum": 1_000_000 })),
    ];
    let cases = [
        ("comparison.display-mode", json!("wholeLine"), choice(json!(["wholeLine", "codeContour", "blockOutline", "mixedOutline"]))),
        ("comparison.show-overview-margin", json!(true), json!({ "kind": "boolean" })),
        ("comparison.open-from-margin", json!("singleClick"), choice(json!(["singleClick", "doubleClick", "off"]))),
        ("completion-list.default-mode", json!("automatic"), choice(json!(["automatic", "tab-only", "last-used"]))),
        ("editor.box-selection", json!(false), json!({ "kind": "boolean" })),
        ("editor.adaptive-formatting", json!(true), json!({ "kind": "boolean" })),
        ("editor.vertical-scrolling-sensitivity", json!(3), json!({ "kind": "number", "minimum": 1, "maximum": 100 })),
        ("editor.horizontal-scrolling-sensitivity", json!(10), json!({ "kind": "number", "minimum": 1, "maximum": 100 })),
        ("editor.horizontal-scroll-bar-location", json!("adjust"), choice(json!(["adjust", "in-bottom-bar", "above-bottom-bar"]))),
    ];

    // Act
    let listed = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();

    // Assert
    for (name, default, allowed) in cases.into_iter().chain(of_rich_text.into_iter().filter(|_| cfg!(windows))) {
        let setting = listed.as_array().into_iter().flatten().find(|setting| setting.get("name") == Some(&json!(name))).cloned().unwrap_or_default();
        assert_eq!((setting.get("value"), setting.get("default")), (Some(&default), Some(&default)), "{name}");
        assert_eq!((setting.get("page"), setting.get("isForUserOnly")), (Some(&json!(PAGE)), Some(&json!(false))), "{name}");
        assert_eq!(setting.get("allowed"), Some(&allowed), "{name}");
    }
}

/// Covers OPTEDITOR-002, COMPARE-091, COMPARE-092, COMPARE-094 and COMPLETION-080: what is chosen on the page is what the setting has after OK.
#[test]
fn options_page_when_values_are_chosen_should_give_them_to_the_settings_with_ok() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    contents_of_page(&fixture, PAGE).expect("the page opens");
    let chosen = [
        ("comparison.display-mode", "mixedOutline", json!("mixedOutline")),
        ("comparison.show-overview-margin", "false", json!(false)),
        ("comparison.open-from-margin", "off", json!("off")),
        ("completion-list.default-mode", "tab-only", json!("tab-only")),
        ("editor.horizontal-scroll-bar-location", "above-bottom-bar", json!("above-bottom-bar")),
    ];

    // Act
    let outcomes = chosen.each_ref().map(|(name, value, _)| fixture.run("options.set-value", &[("setting", name), ("value", value)]));
    let accepted = fixture.run("options.accept", &[]);

    // Assert
    assert_eq!((outcomes, accepted), (chosen.each_ref().map(|_| CommandOutcome::Completed), CommandOutcome::Completed));
    let listed = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    for (name, _, expected) in chosen {
        let setting = listed.as_array().into_iter().flatten().find(|setting| setting.get("name") == Some(&json!(name))).cloned().unwrap_or_default();
        assert_eq!(setting.get("value"), Some(&expected), "{name}");
    }
}
