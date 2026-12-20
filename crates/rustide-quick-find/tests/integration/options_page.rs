//! Integration tests for the page of Quick Find in the options window (QUICKFIND-040, OPTENV-006).

use rustide_quick_find::register_quick_find_options;
use serde_json::{Value, json};

use crate::quick_find_shell::QuickFindShell;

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
