//! Behavior tests for the settings that color regular expressions and JSON and fade unnecessary code (SYNTAX-089 and SYNTAX-091 in
//! specs/editor/syntax-coloring.md, OPTCSHARP-004 in specs/options/pages/text-editor-csharp.md), with a language host that the test plays.

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, GroupPlace, OptionsEntry, Setting, SettingsRegistry, StateRegistry, register_options_entry};
use serde_json::{Value, json};

use crate::{
    colors_after_loading::{CSharpShell, no_host},
    scripted_host::ScriptedHost,
};

/// The setting for regular expressions, and the flag of the request that carries it.
const COLORIZE_REGULAR_EXPRESSIONS: (Setting<bool>, &str) =
    (Setting { name: "csharp.colorize-regular-expressions", default: true, description: "" }, "colorizeRegularExpressions");

/// The setting for JSON, and the flag of the request that carries it.
const COLORIZE_JSON: (Setting<bool>, &str) = (Setting { name: "csharp.colorize-json-strings", default: true, description: "" }, "colorizeJson");

/// Opens the files `First.cs` and then `Second.cs`, which stays on screen, and waits until both were asked about.
///
/// # Errors
///
/// Returns why that did not work.
fn open_two_files() -> Result<(CSharpShell, ScriptedHost), String> {
    let host = ScriptedHost::default();
    host.color(json!([{ "start": 6, "length": 3, "classification": "type.class" }]));
    let shell = CSharpShell::new(host.connector(), no_host(), &[("First.cs", "class One;\n"), ("Second.cs", "class Two;\n")])?;
    for (number, name) in ["First.cs", "Second.cs"].into_iter().enumerate() {
        shell.open_file(name);
        if !shell.wait_until(|_| host.received("classifyRequest").len() > number) {
            return Err(format!("{name} was not asked about"));
        }
    }
    shell.settle();
    Ok((shell, host))
}

/// Returns the values of both flags of the last request for the colors of the file `name`: regular expressions, then JSON.
fn last_flags(host: &ScriptedHost, name: &str) -> Option<(Option<bool>, Option<bool>)> {
    let requests = host.received("classifyRequest");
    let last = requests.iter().rfind(|request| request.get("path").and_then(Value::as_str).is_some_and(|path| path.ends_with(name)))?;
    let flag = |flag: &str| last.get(flag).and_then(Value::as_bool);
    Some((flag(COLORIZE_REGULAR_EXPRESSIONS.1), flag(COLORIZE_JSON.1)))
}

/// Covers SYNTAX-091 and SYNTAX-092: each setting is told to the language host as its own flag. A change colors the document on screen anew at once, and the
/// others when they are shown.
#[test]
fn set_when_a_setting_of_coloring_changes_should_ask_for_the_colors_anew() {
    // Arrange
    let (shell, host) = open_two_files().expect("the files open");
    assert_eq!(last_flags(&host, "Second.cs"), Some((Some(true), Some(true))), "both are colored unless the user says otherwise");
    let steps = [
        (COLORIZE_REGULAR_EXPRESSIONS.0, false, (Some(false), Some(true))),
        (COLORIZE_JSON.0, false, (Some(false), Some(false))),
        (COLORIZE_REGULAR_EXPRESSIONS.0, true, (Some(true), Some(false))),
    ];

    for (setting, is_on, expected) in steps {
        // Act
        shell.context.update(|app| SettingsRegistry::set(app, &setting, is_on));

        // Assert
        assert!(shell.wait_until(|_| last_flags(&host, "Second.cs") == Some(expected)), "{} is {is_on}: {:?}", setting.name, last_flags(&host, "Second.cs"));
    }
    shell.settle();
    assert_eq!(last_flags(&host, "First.cs"), Some((Some(true), Some(true))), "a hidden document was asked about before it was shown");
    shell.open_file("First.cs");
    let is_asked = shell.wait_until(|_| last_flags(&host, "First.cs") == Some((Some(true), Some(false))));
    assert!(is_asked, "the hidden document was not asked about when it was shown: {:?}", last_flags(&host, "First.cs"));
}

/// Covers SYNTAX-091: the old colors stay until the new ones are there.
#[test]
fn set_when_the_new_colors_have_not_come_should_keep_the_old_ones() {
    // Arrange
    let (shell, host) = open_two_files().expect("the files open");
    let before = shell.active_state("classifiedLines");
    host.hold_colors();

    // Act
    shell.context.update(|app| SettingsRegistry::set(app, &COLORIZE_JSON.0, false));

    // Assert
    shell.settle();
    assert_eq!(last_flags(&host, "Second.cs"), Some((Some(true), Some(false))), "the document was not asked about anew");
    assert!(before.to_string().contains("type.class"), "the document had no colors: {before}");
    assert_eq!(shell.active_state("classifiedLines"), before);
}

/// Covers OPTCSHARP-004, SYNTAX-089 and SYNTAX-091: the settings are on the page of the options window, on by default, and agents may change them. The option
/// for unused members is there as not implemented.
#[test]
fn options_page_when_opened_should_show_the_settings_of_coloring_in_their_groups() {
    // Arrange
    let shell = CSharpShell::new(ScriptedHost::default().connector(), no_host(), &[]).expect("the shell can be set up");
    shell.context.update(|app| {
        for (id, name, parent, place) in [("text-editor", "Text Editor", None, None), ("text-editor.c-sharp", "C#", Some("text-editor"), Some(10))] {
            let entry = OptionsEntry { id, name, parent, place: place.map(GroupPlace::new), search_words: &[] };
            register_options_entry(app, entry).expect("the option entry is new");
        }
    });
    let arguments = CommandArguments::default().with("page", "text-editor.c-sharp.advanced");

    // Act
    let outcome = shell.context.update(|app| CommandDispatcher::run(CommandId::new("tools.options"), &arguments, app));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let window = shell.context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or_default();
    let item_of = |heading: &str, label: &str| {
        let groups = window.get("contents").and_then(Value::as_array)?;
        let group = groups.iter().find(|group| group.get("heading") == Some(&json!(heading)))?;
        group.get("items").and_then(Value::as_array)?.iter().find(|item| item.get("label") == Some(&json!(label))).cloned()
    };
    let settings = shell.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    let expected = [
        ("Fading", "Fade out unused usings", "csharp.fade-out-unused-usings"),
        ("Fading", "Fade out unreachable code", "csharp.fade-out-unreachable-code"),
        ("Regular Expressions", "Colorize regular expressions", COLORIZE_REGULAR_EXPRESSIONS.0.name),
        ("JSON strings", "Colorize JSON strings", COLORIZE_JSON.0.name),
    ];
    for (heading, label, name) in expected {
        let item = item_of(heading, label).unwrap_or_else(|| panic!("`{label}` is not under `{heading}`"));
        let shown = ["setting", "value", "isImplemented"].map(|field| item.get(field).cloned().unwrap_or_default());
        assert_eq!(shown, [json!(name), json!(true), json!(true)], "{label}");
        let listed = settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&json!(name)))).cloned().unwrap_or_default();
        assert_eq!(listed.get("isForUserOnly"), Some(&json!(false)), "agents may change {name}");
        assert_eq!(listed.get("default"), Some(&json!(true)), "{name}");
    }
    let members = item_of("Fading", "Fade out unused members").expect("the option for unused members is on the page");
    assert_eq!(members.get("isImplemented"), Some(&json!(false)), "{members}");
}
