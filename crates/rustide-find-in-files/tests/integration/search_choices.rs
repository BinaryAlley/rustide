//! Integration tests for the choices of Find in Files that are kept for the next search and over a restart (FINDFILES-007, ADR 0004).

use std::{fs, path::Path};

use rustide_user_interface::SettingsRegistry;
use serde_json::{Value, json};

use crate::find_shell::{FIND_ALL, FIND_NEXT, FindShell, SEARCH, shop};

/// The settings in which the choices are kept.
const SETTINGS: [&str; 5] = [
    "find-in-files.earlier-texts",
    "find-in-files.look-in",
    "find-in-files.match-case",
    "find-in-files.match-whole-word",
    "find-in-files.use-regular-expressions",
];

/// Returns the choices in the state of `shell`: the text, the earlier texts, the three options and the place.
fn choices(shell: &FindShell) -> Value {
    let state = shell.state(SEARCH);
    ["text", "earlierTexts", "matchCase", "matchWholeWord", "useRegularExpressions", "lookIn"].into_iter().map(|name| state.get(name).cloned()).collect()
}

/// Returns what the settings file in `folder` holds, or null when there is none.
fn settings_in(folder: &Path) -> Value {
    fs::read(folder.join("settings.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Covers the defaults of FINDFILES-003.
#[test]
fn find_all_when_nothing_was_chosen_yet_should_start_from_the_defaults() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let before = choices(&shell);

    // Act
    shell.run(FIND_ALL, &[("text", "total")]);

    // Assert
    assert_eq!(before, json!(["", [], false, false, false, "entire-solution"]));
    assert_eq!(choices(&shell), json!(["total", ["total"], false, false, false, "entire-solution"]));
    assert_eq!(shell.results()["resultCount"], 6);
}

/// Covers FINDFILES-007: what a search was given holds for the next one, whichever command that is.
#[test]
fn find_all_when_options_are_left_out_should_take_those_chosen_last() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Cart.cs"));
    shell.run(FIND_NEXT, &[("text", "t.tal"), ("useRegularExpressions", "true"), ("matchCase", "true"), ("lookIn", "current-project")]);

    // Act
    shell.run(FIND_ALL, &[("matchCase", "false")]);

    // Assert
    let search = shell.results()["search"].clone();
    let expected = [("text", json!("t.tal")), ("matchCase", json!(false)), ("useRegularExpressions", json!(true)), ("lookIn", json!("current-project"))];
    for (name, value) in expected {
        assert_eq!(search[name], value, "{name}: {search}");
    }
    assert_eq!(shell.results()["resultCount"], 3);
}

/// Covers FINDFILES-003: the last 20 texts, the latest first, each once.
#[test]
fn find_all_when_many_texts_were_searched_should_keep_the_last_twenty() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    for index in 0..25 {
        shell.run(FIND_ALL, &[("text", &format!("text {index}"))]);
    }

    // Act
    shell.run(FIND_ALL, &[("text", "text 10")]);

    // Assert
    let expected: Vec<String> = [10].into_iter().chain((5..25).rev().filter(|index| *index != 10)).map(|index| format!("text {index}")).collect();
    assert_eq!(expected.len(), 20);
    assert_eq!(shell.state(SEARCH)["earlierTexts"], json!(expected));
}

/// Covers FINDFILES-007 and ADR 0004: the choices are in the settings file, and the next Rustide starts with them.
#[test]
fn find_all_when_rustide_is_started_again_should_have_the_same_choices() {
    // Arrange
    let files = shop();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let shell = FindShell::with_settings(Some(folder.path()), 0).expect("the shell can be set up");
    shell.open_solution(&files);
    shell.open(&files.path("Shop/App/Cart.cs"));
    shell.find("Price", &[]);
    shell.find("Tot.l", &[("matchCase", "true"), ("matchWholeWord", "true"), ("useRegularExpressions", "true"), ("lookIn", "current-directory")]);
    let chosen = choices(&shell);
    drop(shell);

    // Act
    let restarted = FindShell::with_settings(Some(folder.path()), 1).expect("the shell can be set up");

    // Assert
    assert_eq!(choices(&restarted), chosen);
    assert_eq!(chosen, json!(["Tot.l", ["Tot.l", "Price"], true, true, true, "current-directory"]));
    let kept = settings_in(folder.path());
    let expected = [json!(["Tot.l", "Price"]), json!("current-directory"), json!(true), json!(true), json!(true)];
    for (name, value) in SETTINGS.into_iter().zip(expected) {
        assert_eq!(kept[name], value, "{name}: {kept}");
    }
}

/// Covers ADR 0004 and AGENTS.md rule 57: the settings are registered, so that they can be listed and changed elsewhere.
#[test]
fn create_when_called_should_register_its_settings_with_descriptions() {
    // Act
    let shell = FindShell::with_settings(None, 0).expect("the shell can be set up");

    // Assert
    let registered = shell.context.read(SettingsRegistry::settings);
    for name in SETTINGS {
        let description = registered.iter().find(|(known, _)| *known == name).map(|(_, description)| *description);
        assert!(description.is_some_and(|text| !text.trim().is_empty()), "{name}: {registered:?}");
    }
}

/// Covers ADR 0004: people edit the file, and another Rustide may know other values. What makes no sense counts as not chosen.
#[test]
fn find_all_when_the_settings_file_holds_nonsense_should_use_the_defaults_for_it() {
    // Arrange
    let many: Vec<String> = (0..1_000).map(|index| format!("text {index}")).collect();
    let cases = [
        ("wrong types", json!({ SETTINGS[0]: "Total", SETTINGS[1]: 3, SETTINGS[2]: "yes", SETTINGS[3]: null, SETTINGS[4]: [] }), json!([])),
        ("a place that does not exist", json!({ SETTINGS[1]: "the-moon" }), json!([])),
        ("too many texts", json!({ SETTINGS[0]: many }), json!(many[..20])),
        ("texts that are empty or twice there", json!({ SETTINGS[0]: ["", "a", "a", "b", ""] }), json!(["a", "b"])),
    ];

    for (case, settings, earlier_texts) in cases {
        let files = shop();
        let folder = tempfile::tempdir().expect("a temporary folder can be made");
        fs::write(folder.path().join("settings.json"), settings.to_string()).expect("the file can be written");

        // Act
        let shell = FindShell::with_settings(Some(folder.path()), 0).expect("the shell can be set up");

        // Assert
        let text = earlier_texts[0].as_str().unwrap_or_default().to_owned();
        assert_eq!(choices(&shell), json!([text, earlier_texts, false, false, false, "entire-solution"]), "{case}");
        shell.open_solution(&files);
        assert_eq!(shell.find("Total", &[])["resultCount"], 6, "{case}");
    }
}
