//! Integration tests for the page Environment > Documents of the options window (OPTENV-004).

use rustide_user_interface::register_documents_page;
use serde_json::{Value, json};

use crate::global_shell::GlobalShell;

/// Covers OPTENV-004 and OPTIONS-081: the question about global actions can be switched off on the page, and only by the user. The page is there once.
#[test]
fn register_documents_page_when_called_should_put_the_question_about_global_actions_on_it() {
    // Arrange
    let shell = GlobalShell::new(&[]).expect("the shell can be set up");

    // Act
    let results = shell.context.update(|app| [register_documents_page(app), register_documents_page(app)]);

    // Assert
    assert!(matches!(results, [Ok(()), Err(_)]), "{results:?}");
    let settings = shell.state("options.settings");
    let name = json!("edit.ask-before-global-undo-in-edited-files");
    let setting = settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&name))).cloned().unwrap_or_default();
    let read = |field: &str| setting.get(field).cloned().unwrap_or(Value::Null);
    assert_eq!((read("page"), read("isForUserOnly")), (json!("environment.documents"), json!(true)), "{setting}");
}
