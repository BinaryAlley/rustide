//! Integration tests for the page of Quick Find in the options window (QUICKFIND-040, OPTENV-006).

use rustide_quick_find::register_quick_find_options;
use rustide_user_interface::{OptionsEntry, Setting, SettingsRegistry, register_options_entry};
use serde_json::{Value, json};

use crate::quick_find_shell::QuickFindShell;

/// The setting that keeps the results of searches, as Find in Files registers it.
const KEEP_RESULTS: Setting<bool> =
    Setting { name: "find-in-files.keep-results-by-default", default: false, description: "Whether every search keeps its results." };

/// Covers OPTENV-006: the settings that Quick Find follows are on the page, and the page is registered once.
#[test]
fn register_quick_find_options_when_called_should_put_the_settings_on_the_page() {
    // Arrange
    let shell = QuickFindShell::headless().expect("the shell can be set up");

    // Act
    let results = shell.context.update(|app| [register_quick_find_options(app), register_quick_find_options(app)]);

    // Assert
    assert!(matches!(results, [Ok(()), Err(_)]), "{results:?}");
    let settings = shell.state("options.settings");
    let page_of = |name: &str| settings.as_array().and_then(|all| all.iter().find(|setting| setting["name"] == name)).map(|setting| setting["page"].clone());
    for name in ["find.fill-from-editor", "find.limit-to-selection", "find.show-informational-messages", "find.show-warning-messages"] {
        assert_eq!(page_of(name), Some(json!("environment.find-and-replace")), "{name}");
    }
    assert_eq!(page_of("find.box-width"), Some(Value::Null), "the grip sets the width, not the page");
}

/// Covers QUICKFIND-040 and AGENTS.md rules 30 and 60: without Find in Files its check box is there in red and cannot be used. It works as soon as that
/// feature has registered the setting, also after the page.
#[test]
fn register_quick_find_options_when_find_in_files_is_missing_should_show_its_setting_in_red() {
    // Arrange
    let shell = QuickFindShell::headless().expect("the shell can be set up");
    let section = OptionsEntry { id: "environment", name: "Environment", parent: None, place: None, search_words: &[] };
    let registered = shell.context.update(|app| [register_options_entry(app, section), register_quick_find_options(app)]);
    shell.run("tools.options", &[("page", "environment.find-and-replace")]);
    let shown = || -> Vec<Value> {
        let contents = shell.state("options.window")["contents"].clone();
        let item = contents.as_array().and_then(|all| all.iter().find(|item| item["label"] == "Keep search results by default")).cloned().unwrap_or_default();
        ["isImplemented", "isEnabled", "value"].map(|field| item[field].clone()).to_vec()
    };

    // Act
    let without_the_feature = shown();
    let added = shell.context.update(|app| SettingsRegistry::register(app, &KEEP_RESULTS));

    // Assert
    assert!(registered.iter().all(Result::is_ok) && added.is_ok(), "{registered:?}, {added:?}");
    assert_eq!(without_the_feature[..2], [json!(false), json!(false)]);
    assert_eq!(shown(), [json!(true), json!(true), json!(false)]);
}
