//! Behavior tests for the page Debugging > General of the options window (specs/options/pages/debugging.md, OPTDEBUG-001, OPTDEBUG-027, OPTDEBUG-028), read as
//! automation reads it, and for the command of the Debug menu that opens it (OPTDEBUG-029).

use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{OptionsEntry, Setting, SettingsRegistry, register_options_entry};
use serde_json::{Value, json};

use crate::debugging_shell::DebuggingShell;

/// The command of the Debug menu (OPTDEBUG-029).
const OPTIONS: &str = "debug.options";

/// The identifier of the page.
const PAGE: &str = "debugging.general";

/// The rows of the page from top to bottom, each with its label and whether it works while the features that bring two of them are not there.
const ROWS: [(&str, bool); 34] = [
    ("Ask before deleting all breakpoints", false),
    ("Break all processes when one process breaks", true),
    ("Enable address-level debugging", false),
    ("Show disassembly if source is not available", false),
    ("Enable breakpoint filters", false),
    ("Use the new exception window", false),
    ("Enable My Code Only", true),
    ("Warn if no user code on start debugging", true),
    ("Automatically deoptimize debugged functions when possible", false),
    ("Suppress JIT optimization on module load", true),
    ("Prevent using precompiled images on module load", true),
    ("Step over properties and operators", true),
    ("Enable property evaluation and other implicit function calls", false),
    ("Call string-conversion function on objects in variables windows", false),
    ("Enable source server support", false),
    ("Print source server diagnostic messages to the Output window", false),
    ("Always run untrusted source server commands without prompting", false),
    ("Enable Source Link support", false),
    ("Fall back to the credential helper for all Source Link requests", false),
    ("Require source files to exactly match the original version", true),
    ("Redirect all Output window text to the Immediate window", false),
    ("Show raw structure of objects in variables windows", false),
    ("Warn when using custom debugger visualizers against potentially unsafe processes", false),
    ("Enable Diagnostic Tools while debugging", false),
    ("Show elapsed time in the editor while debugging", true),
    ("Enable Hot Reload", false),
    ("Show Run To Click button while debugging", false),
    ("Automatically close the console when debugging stops", cfg!(windows)),
    ("Bring Rustide to the foreground when breaking in the debugger", true),
    ("Enable fast expression evaluation", false),
    ("Enable the External Sources node in Solution Explorer", false),
    ("Keep expanded data tips open until clicked away", false),
    ("Automatically decompile to source when needed", false),
    ("Highlight current statement and statements with breakpoints", true),
];

/// The row that stands last on the page.
const LAST_ROW: (&str, bool) = ("Show variable values inline in editor while debugging", false);

/// Sets up the shell with the section Debugging, which Rustide announces for every feature with a page in it.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_section() -> Result<DebuggingShell, String> {
    let debugging = DebuggingShell::new()?;
    let section = OptionsEntry { id: "debugging", name: "Debugging", parent: None, place: None, search_words: &[] };
    debugging.shell.context.update(|app| register_options_entry(app, section)).map_err(|error| format!("{error:?}"))?;
    Ok(debugging)
}

/// Returns the settings on the page that the options window shows, without the frame around them.
fn rows(debugging: &DebuggingShell) -> Vec<Value> {
    let contents = debugging.shell.state("options.window").get("contents").cloned().unwrap_or_default();
    let groups = contents.as_array().cloned().unwrap_or_default();
    groups.iter().flat_map(|group| group["items"].as_array().cloned().unwrap_or_default()).collect()
}

/// Returns the row called `label`.
fn row(debugging: &DebuggingShell, label: &str) -> Value {
    rows(debugging).into_iter().find(|row| row["label"] == label).unwrap_or_default()
}

/// Covers OPTDEBUG-029: the command opens the options window at the page.
#[test]
fn debug_options_when_run_should_open_the_options_window_at_the_page() {
    // Arrange
    let debugging = shell_with_section().expect("the shell can be set up");

    // Act
    let outcome = debugging.shell.run(OPTIONS);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let window = debugging.shell.state("options.window");
    assert_eq!((&window["selected"], &window["page"]), (&json!(PAGE), &json!(PAGE)), "{window}");
}

/// Covers OPTDEBUG-029 and OPTIONS-080: no agent opens the window with it, whatever is turned on.
#[test]
fn debug_options_when_an_agent_runs_it_should_be_refused() {
    // Arrange
    let debugging = shell_with_section().expect("the shell can be set up");

    // Act
    let outcomes = [debugging.run_as_agent(OPTIONS), debugging.run_as_allowed_agent(OPTIONS)];

    // Assert
    for outcome in outcomes {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Options window")), "{outcome:?}");
    }
    assert_eq!(debugging.shell.state("options.window"), Value::Null);
}

/// Covers OPTDEBUG-001 and OPTIONS-033: the page has the rows of the specification in their order, without those that are left out. The ones that are planned
/// are red and cannot be used.
#[test]
fn options_window_when_the_page_is_shown_should_have_the_rows_of_the_specification() {
    // Arrange
    let debugging = shell_with_section().expect("the shell can be set up");

    // Act
    debugging.shell.run(OPTIONS);

    // Assert
    let shown: Vec<(String, Value, Value)> = rows(&debugging)
        .iter()
        .map(|row| (row["label"].as_str().unwrap_or_default().to_owned(), row["isImplemented"].clone(), row["isEnabled"].clone()))
        .collect();
    let expected: Vec<(String, Value, Value)> =
        ROWS.into_iter().chain([LAST_ROW]).map(|(label, works)| (label.to_owned(), json!(works), json!(works))).collect();
    assert_eq!(shown, expected);
}

/// Covers OPTDEBUG-033 and OPTDEBUG-028: the option that closes the console window can be changed at its page with both values, and agents may change it.
#[cfg(windows)]
#[test]
fn options_window_when_closing_the_console_is_chosen_should_change_the_setting() {
    // Arrange
    let debugging = shell_with_section().expect("the shell can be set up");
    debugging.shell.run(OPTIONS);
    let label = "Automatically close the console when debugging stops";
    let name = "debug.close-console-when-stopped";
    let mut shown = vec![row(&debugging, label)["value"].clone()];

    // Act
    for value in ["true", "false"] {
        debugging.shell.run_with("options.set-value", &CommandArguments::default().with("setting", name).with("value", value));
        shown.push(row(&debugging, label)["value"].clone());
    }

    // Assert
    assert_eq!(shown, [json!(false), json!(true), json!(false)]);
    assert_eq!(entry(&debugging, name)["isForUserOnly"], json!(false));
}

/// Covers OPTDEBUG-022: the warning cannot be changed while My Code Only is off, also before the change is confirmed.
#[test]
fn options_window_when_my_code_only_is_switched_off_should_disable_the_warning() {
    // Arrange
    let debugging = shell_with_section().expect("the shell can be set up");
    debugging.shell.run(OPTIONS);
    let is_enabled = || row(&debugging, "Warn if no user code on start debugging")["isEnabled"].clone();
    let at_first = is_enabled();

    // Act
    let arguments = CommandArguments::default().with("setting", "debug.my-code-only").with("value", "false");
    let outcome = debugging.shell.run_with("options.set-value", &arguments);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((at_first, is_enabled()), (json!(true), json!(false)));
}

/// Covers OPTDEBUG-027, OPTDEBUG-032, DIAGTOOLS-006, DIAGTOOLS-146 and AGENTS.md rule 30: the rows of the settings that other features bring work as soon as
/// these are registered.
#[test]
fn options_window_when_another_feature_registers_its_setting_should_make_its_row_work() {
    let cases = [
        ("debug.confirm-delete-all-breakpoints", "Ask before deleting all breakpoints", true),
        ("debug.show-elapsed-time", "Show elapsed time in the editor while debugging", false),
        ("debug.diagnostic-tools", "Enable Diagnostic Tools while debugging", false),
        ("debug.show-run-to-click", "Show Run To Click button while debugging", false),
        ("debug.keep-expanded-values-open", "Keep expanded data tips open until clicked away", false),
    ];
    for (name, label, is_for_user_only) in cases {
        // Arrange
        let debugging = shell_with_section().expect("the shell can be set up");
        debugging.shell.run(OPTIONS);
        let before = row(&debugging, label);
        let is_there = debugging.shell.context.read(|app| SettingsRegistry::settings(app).iter().any(|(registered, _)| *registered == name));

        // Act
        let setting = Setting { name, default: true, description: "What the other feature says of it." };
        let registered = debugging.shell.context.update(|app| SettingsRegistry::register(app, &setting));

        // Assert
        // Once the feature is part of this crate it brings the setting itself, and the row works from the beginning.
        assert_eq!(registered.is_ok(), !is_there, "case: {name}");
        assert_eq!((&before["isImplemented"], &before["isEnabled"]), (&json!(is_there), &json!(is_there)), "case: {name}");
        let after = row(&debugging, label);
        assert_eq!([&after["isImplemented"], &after["isEnabled"], &after["value"]], [&json!(true); 3], "case: {name}");
        assert_eq!(entry(&debugging, name)["isForUserOnly"], json!(is_for_user_only), "case: {name}");
    }
}

/// Returns what the state `options.settings` tells of the setting `name`.
fn entry(debugging: &DebuggingShell, name: &str) -> Value {
    let settings = debugging.shell.state("options.settings");
    settings.as_array().into_iter().flatten().find(|entry| entry["name"] == name).cloned().unwrap_or_default()
}

/// Covers OPTDEBUG-028 and OPTIONS-081: what protects the user is for the user only, and agents may change the rest.
#[test]
fn options_settings_when_read_should_keep_what_protects_the_user_from_agents() {
    // Arrange
    let cases = [
        ("debug.my-code-only", false),
        ("debug.warn-without-my-code", true),
        ("debug.suppress-optimization", false),
        ("debug.prevent-precompiled-code", false),
        ("debug.step-over-properties", false),
        ("debug.break-all-programs", false),
        ("debug.require-matching-source", true),
        ("debug.bring-to-front-on-pause", false),
        ("debug.highlight-statements", false),
        ("debug.show-elapsed-time", false),
    ];
    let debugging = shell_with_section().expect("the shell can be set up");

    for (name, is_for_user_only) in cases {
        // Act
        let told = entry(&debugging, name);

        // Assert
        assert_eq!((&told["page"], &told["isForUserOnly"]), (&json!(PAGE), &json!(is_for_user_only)), "case: {name}: {told}");
    }
}
