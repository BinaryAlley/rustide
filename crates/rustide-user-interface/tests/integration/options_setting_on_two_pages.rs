//! Integration tests for a setting that two pages of the options window show (OPTIONS-081, OPTIONS-083): agents may change it only when no page keeps it for
//! the user.

use rustide_user_interface::{OptionsItem, OptionsPage, OptionsSetting, register_options_page};
use serde_json::json;

use crate::options_shell::{IS_ON, OptionsShell, entry_of};

/// Covers OPTIONS-081 and OPTIONS-083. A setting that one page keeps for the user is listed as one that agents may change as soon as another page, whose
/// identifier comes first, calls it harmless.
#[test]
fn register_options_page_when_only_one_of_two_pages_calls_a_setting_harmless_should_keep_it_for_the_user() {
    for (id, parent) in [("gamma.again", "gamma"), ("alpha.again", "alpha")] {
        // Arrange
        let shell = OptionsShell::new().expect("the shell can be set up");
        let before = shell.listed(&IS_ON).get("isForUserOnly").cloned();
        let harmless = OptionsSetting::check_box(&IS_ON, "Switch it on here too").harmless_for_agents();
        let page = OptionsPage { entry: entry_of(id, "Again", Some(parent), Some(900)), contents: vec![OptionsItem::Setting(harmless)] };

        // Act
        let registered = shell.shell.context.update(|app| register_options_page(app, page));

        // Assert
        assert_eq!((registered, before), (Ok(()), Some(json!(true))), "{id}");
        assert_eq!(shell.listed(&IS_ON).get("isForUserOnly"), Some(&json!(true)), "{id}: the page General says nothing, so the setting is the user's");
    }
}
