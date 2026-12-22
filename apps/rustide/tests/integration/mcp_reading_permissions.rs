//! Tests for a permission that no command names because it keeps agents from reading something (MCPOPTIONS-025, as CONTAINERS-100 uses it): what a
//! feature says with [`AgentPermissions::need_for_reading`], and what the page Dangerous Actions and the question of Enable All make of it. The permission
//! of these tests belongs to a feature that Rustide does not have, so that they hold for any feature.

use rustide_automation::RunOutcome;
use rustide_commands::{AgentPermission, CommandError, CommandOutcome};
use rustide_user_interface::{AgentPermissionEntry, AgentPermissions, GroupPlace};
use serde_json::{Value, json};

use crate::mcp_shell::{DANGEROUS_ACTIONS, ENABLED, McpShell, settings_with, text};

/// A permission of a feature that Rustide does not know, which keeps agents from reading something.
const READ_MAIL: AgentPermission = AgentPermission { name: "Read Mail", description: "Agents may read the mail that the feature of a test shows." };

/// The setting of [`READ_MAIL`].
const SETTING: &str = "mcp.allow-read-mail";

/// What the risk of [`READ_MAIL`] is called in the question of Enable All.
const RISK: &str = "read your mail, also what is private";

/// The end of the description of a permission that nothing needs (MCPOPTIONS-025).
const NOT_NEEDED: &str = " Nothing in Rustide needs this yet.";

/// Registers [`READ_MAIL`] as a feature does at start-up, in a group of its own.
///
/// # Errors
///
/// Returns the error of [`AgentPermissions::register`].
fn register_read_mail(shell: &McpShell) -> Result<(), CommandError> {
    let entry = AgentPermissionEntry { permission: READ_MAIL, group: "Mail", place: GroupPlace::new(100), setting: SETTING, risk: RISK };
    shell.context.update(|app| AgentPermissions::register(app, entry))
}

/// Says, as the feature does, that [`READ_MAIL`] is needed for what agents read.
fn need_read_mail(shell: &McpShell) {
    shell.context.update(|app| AgentPermissions::need_for_reading(app, &READ_MAIL));
}

/// Returns the entry of [`READ_MAIL`] in the state `mcp.permissions`, or null.
fn listed(shell: &McpShell) -> Value {
    let all = shell.state("mcp.permissions");
    all.as_array().into_iter().flatten().find(|permission| text(permission, "name") == READ_MAIL.name).cloned().unwrap_or_default()
}

/// Returns the lines of the list in the question that is open: the text and the detail of each.
fn lines_of_the_question(shell: &McpShell) -> Vec<String> {
    let question = shell.state("shell.question");
    let items = question.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    items.iter().map(|item| format!("{} {}", text(item, "text"), text(item, "detail"))).collect()
}

/// Gives the answer with the label `label` to the question that is open, as the user does.
fn answer(shell: &McpShell, label: &str) -> CommandOutcome {
    let question = shell.state("shell.question");
    let answers = question.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let id = answers.iter().find(|answer| text(answer, "label") == label).map_or("", |answer| text(answer, "id"));
    let number = question.get("id").and_then(Value::as_u64).unwrap_or_default().to_string();
    shell.run("window.answer-question", &[("question", &number), ("answer", id)])
}

/// Covers MCPOPTIONS-025 and MCPOPTIONS-033: a permission that no command names is red and cannot be switched on until its feature says that it keeps
/// agents from reading something. From then on it is an ordinary one: off, enabled, marked as new, and without the sentence that nothing needs it.
#[test]
fn need_for_reading_when_a_feature_says_it_for_its_permission_should_turn_it_into_an_ordinary_one() {
    // Arrange
    let shell = McpShell::new(&json!({ ENABLED: true })).expect("the app starts");
    let registered = register_read_mail(&shell);
    shell.open_at(DANGEROUS_ACTIONS);
    shell.run("options.accept", &[]);
    shell.open_at(DANGEROUS_ACTIONS);
    let (before, listed_before) = (shell.item("label", READ_MAIL.name), listed(&shell));

    // Act
    need_read_mail(&shell);
    shell.run("options.cancel", &[]);
    shell.open_at(DANGEROUS_ACTIONS);

    // Assert
    let (after, listed_after) = (shell.item("label", READ_MAIL.name), listed(&shell));
    let fields = |item: &Value| ["isEnabled", "isImplemented", "isNew"].map(|field| item.get(field).and_then(Value::as_bool).unwrap_or(false));
    let is_needed = |entry: &Value| ["isOn", "isImplemented"].map(|field| entry.get(field).and_then(Value::as_bool));
    assert_eq!(registered, Ok(()));
    assert_eq!((fields(&before), fields(&after)), ([false, false, false], [true, true, true]));
    assert_eq!(text(&before, "description"), format!("{}{NOT_NEEDED}", READ_MAIL.description));
    assert_eq!((text(&after, "description"), after.get("value")), (READ_MAIL.description, Some(&json!(false))));
    assert_eq!((is_needed(&listed_before), is_needed(&listed_after)), ([Some(false), Some(false)], [Some(false), Some(true)]));
    assert_eq!(text(&listed_after, "group"), "Mail");
}

/// Covers MCPOPTIONS-025, MCPOPTIONS-030 and MCPOPTIONS-032: Enable All leaves out a permission that nothing needs. Once it is needed for what agents
/// read, the question has one line for it with its risk, the answer ticks its box, and OK allows it.
#[test]
fn enable_all_when_a_permission_is_needed_only_for_reading_should_name_its_risk_and_tick_it() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let registered = register_read_mail(&shell);
    shell.open_at(DANGEROUS_ACTIONS);
    shell.run("mcp.enable-all-permissions", &[]);
    let lines_before = lines_of_the_question(&shell);
    answer(&shell, "Cancel");
    need_read_mail(&shell);
    need_read_mail(&shell);
    shell.run("options.cancel", &[]);
    shell.open_at(DANGEROUS_ACTIONS);

    // Act
    let asked = shell.run("mcp.enable-all-permissions", &[]);
    let lines = lines_of_the_question(&shell);
    let answered = answer(&shell, "Enable All");
    let ticked = shell.item("label", READ_MAIL.name).get("value").cloned();
    let before_ok = shell.permissions_on();
    shell.run("options.accept", &[]);
    shell.settle();

    // Assert
    let of_mail = |all: &[String]| all.iter().filter(|line| line.contains(READ_MAIL.name)).cloned().collect::<Vec<_>>();
    assert_eq!(registered, Ok(()));
    assert!(!lines_before.is_empty() && of_mail(&lines_before).is_empty(), "{lines_before:?}");
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(lines.len(), lines_before.len() + 1, "one line more, although the feature said it twice: {lines:?}");
    assert!(of_mail(&lines).len() == 1 && of_mail(&lines).iter().all(|line| line.contains(RISK)), "{lines:?}");
    assert_eq!((answered, ticked, before_ok), (CommandOutcome::Completed, Some(json!(true)), Vec::new()), "nothing counts before OK");
    assert!(shell.permissions_on().iter().any(|name| name == READ_MAIL.name), "{:?}", shell.permissions_on());
    assert_eq!(shell.home.on_disk().get(SETTING), Some(&json!(true)));
}

/// Covers MCPOPTIONS-050 and AGENTS.md rule 63: saying that a permission is needed switches nothing on. It stays off for agents until the user ticks its
/// box, and an agent that tries to give its setting a value is refused like for any other permission.
#[test]
fn need_for_reading_when_called_should_switch_nothing_on() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let registered = register_read_mail(&shell);
    shell.settle();
    let before = (shell.permissions_on(), shell.home.on_disk(), shell.context.windows().len());

    // Act
    need_read_mail(&shell);
    shell.settle();
    let is_on = shell.context.read(|app| AgentPermissions::is_on(app, &READ_MAIL));
    let attempts = [
        shell.run_directly("options.set-value", &[("setting", SETTING), ("value", "true")]),
        shell.run_directly("options.change-setting", &[("setting", SETTING), ("value", "true")]),
        shell.run_directly("mcp.enable-all-permissions", &[]),
    ];
    shell.settle();

    // Assert
    assert_eq!(registered, Ok(()));
    assert!(!is_on, "the permission is on although nobody ticked it");
    assert!(attempts.iter().all(|outcome| !matches!(outcome, Some(RunOutcome::Completed { .. }))), "{attempts:?}");
    assert_eq!((shell.permissions_on(), shell.home.on_disk(), shell.context.windows().len()), before);
    assert_eq!(["isOn", "isImplemented"].map(|field| listed(&shell).get(field).and_then(Value::as_bool)), [Some(false), Some(true)]);
}
