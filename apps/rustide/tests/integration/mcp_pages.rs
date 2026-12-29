//! Tests for the two pages of the section MCP in the options window and its icon in the status bar (specs/options/mcp-page.md): what they show, what OK,
//! Cancel, Enable All and Disable All do, and what counts before and after the settings file was read. Connections are in `mcp_connections.rs`, and what agents
//! try in `mcp_and_agents.rs`.

use std::{collections::BTreeSet, fs, rc::Rc};

use gpui::{App, Modifiers, VisualTestContext, px, size};
use rustide_commands::{AgentAccess, AgentPermission, Command, CommandAvailability, CommandId, CommandOutcome, PermissionNeed};
use rustide_user_interface::{
    AgentPermissionEntry, AgentPermissions, CommandDispatcher, GroupPlace, PUSH, QuestionService, StatusBarGroup, StatusBarItem, StatusBarSide,
    register_status_bar_group,
};
use serde_json::{Value, json};

use crate::mcp_shell::{DANGEROUS_ACTIONS, ENABLED, GENERAL, Home, McpShell, PERMISSIONS, Permission, refused_for, settings_with, text};

/// The text below the main switch.
const SWITCH_DESCRIPTION: &str = "While this is off, Rustide accepts no AI agent at all. Once it is on, programs on this computer that run under your account can connect, and an icon in the status bar shows it. Dangerous actions stay off until you allow them on the next page. Switching this off disconnects all agents and switches all dangerous actions off again.";

/// What comes before the reason when agents cannot reach Rustide although MCP is switched on.
const NOBODY_CAN_CONNECT: &str = "MCP is switched on, but no AI agent can connect, because Rustide could not open a port for it: ";

/// What the page Dangerous Actions says while the main switch is not ticked.
const SWITCH_ON_FIRST: &str = "Switch on MCP first, on the page General.";

/// The end of the description of a permission that nothing needs.
const NOT_NEEDED: &str = " Nothing in Rustide needs this yet.";

/// The first two lines of the icon's tooltip while nobody is connected.
const IS_ON: &str = "MCP is on: AI agents can work in Rustide.\nNo agent is connected.";

/// The permission of the Containers window that keeps agents from reading something and that no command names (CONTAINERS-100, CONTAINERS-103).
const READING: &str = "Read Container Contents";

/// A permission of a feature that Rustide does not have, so that no command needs it before a test registers one.
const SEND_MAIL: AgentPermission = AgentPermission { name: "Send Mail", description: "Agents may send the mail that the feature of a test has written." };

/// Something that the user does in the window of the question.
type Leaving = fn(&mut VisualTestContext);

/// Returns what a click on the answer `label` of the question that is open ended with.
fn answer(shell: &McpShell, label: &str) -> CommandOutcome {
    let question = shell.state("shell.question");
    let answers = question.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let id = answers.iter().find(|answer| text(answer, "label") == label).map_or("", |answer| text(answer, "id"));
    let number = question.get("id").and_then(Value::as_u64).unwrap_or_default().to_string();
    shell.run("window.answer-question", &[("question", &number), ("answer", id)])
}

/// Returns the lines of the list in `question`, the state `shell.question`: the text and the detail of each.
fn lines_of(question: &Value) -> Vec<String> {
    let items = question.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    items.iter().map(|item| format!("{} {}", text(item, "text"), text(item, "detail"))).collect()
}

/// Returns the names of all permissions that something needs, in the order of the page.
fn needed(shell: &McpShell) -> Vec<&'static str> {
    let known = shell.permissions_needed();
    PERMISSIONS.iter().map(|permission| permission.name).filter(|name| known.iter().any(|needed| needed == name)).collect()
}

/// Returns whether the button or box with the label `label` is enabled on the page that is shown.
fn is_enabled(shell: &McpShell, label: &str) -> Option<bool> {
    shell.item("label", label).get("isEnabled").and_then(Value::as_bool)
}

/// Returns `settings` without the name `name`.
fn without(mut settings: Value, name: &str) -> Value {
    if let Some(values) = settings.as_object_mut() {
        values.remove(name);
    }
    settings
}

/// Covers MCPOPTIONS-002, MCPOPTIONS-010, MCPOPTIONS-011, MCPOPTIONS-013 and MCPOPTIONS-014: everything on the page General, in its order, and the switch off.
#[test]
fn options_window_when_general_is_shown_should_hold_its_texts_and_the_switch_off() {
    // Arrange
    let shell = McpShell::new(&Value::Null).expect("the app starts");

    // Act
    let outcome = shell.open_at(GENERAL);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let expected = json!([
        {
            "kind": "text",
            "text": "AI agents can work in Rustide through MCP, the Model Context Protocol. They can read what Rustide shows and edit your documents.",
        },
        { "kind": "group", "heading": "MCP", "items": [
            {
                "kind": "check-box", "setting": ENABLED, "label": "Let AI agents work in Rustide (MCP)", "description": SWITCH_DESCRIPTION, "value": false,
                "isChanged": false, "isEnabled": true, "isImplemented": true, "requiresRestart": false, "message": null,
            },
            { "kind": "text", "text": "No agent is connected." },
        ] },
        { "kind": "group", "heading": "Files", "items": [{
            "kind": "text",
            "text": "Agents may open files in the folder of the open solution, and in the folders that were named when the agent was set up.",
        }] },
    ]);
    assert_eq!(shell.state("options.window").get("contents"), Some(&expected));
}

/// Covers MCPOPTIONS-020 to MCPOPTIONS-022, MCPOPTIONS-025, MCPOPTIONS-035 and MCPOPTIONS-036: everything on the page Dangerous Actions in its order, all off,
/// and in red what nothing needs yet.
#[test]
fn options_window_when_dangerous_actions_is_shown_should_hold_every_permission_off_in_its_group() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");

    // Act
    shell.open_at(DANGEROUS_ACTIONS);

    // Assert
    let needed = needed(&shell);
    let mut expected: Vec<String> = [
        "These actions can lose your work, reach other people or run programs. AI agents can take them only if you allow it here; what you do yourself is not affected.",
        "Enable All",
        "Disable All",
    ]
    .map(str::to_owned)
    .into();
    let mut heading = "";
    for Permission { group, name, description, .. } in PERMISSIONS {
        if heading != group {
            heading = group;
            expected.push(group.to_owned());
        }
        expected.push(format!("{name}: {description}{}", if needed.contains(&name) { "" } else { NOT_NEEDED }));
    }
    expected.extend(
        [
            "Switching something off stops new actions at once. What an agent has already started goes on until it ends or you stop it.",
            "These switches limit what agents do through Rustide. They cannot stop an agent that runs programs in another way, for example in a terminal of its own.",
            "Risks of AI agents, in the user manual",
            "This part of the manual is not written yet.",
        ]
        .map(str::to_owned),
    );
    let line_of = |item: &Value| match text(item, "kind") {
        "text" => text(item, "text").to_owned(),
        "group" => text(item, "heading").to_owned(),
        "check-box" => format!("{}: {}", text(item, "label"), text(item, "description")),
        _ => text(item, "label").to_owned(),
    };
    let shown: Vec<String> = shell.items().iter().map(line_of).collect();
    for (index, line) in expected.iter().enumerate() {
        assert_eq!(shown.get(index), Some(line), "item {index}");
    }
    assert_eq!(shown.len(), expected.len(), "{shown:?}");
    for Permission { name, .. } in PERMISSIONS {
        let item = shell.item("label", name);
        let is_needed = Some(json!(needed.contains(&name)));
        assert_ne!(item.get("value"), Some(&json!(true)), "{name} is on at first");
        assert_eq!((item.get("isEnabled"), item.get("isImplemented")), (is_needed.as_ref(), is_needed.as_ref()), "{name}");
    }
    let link = shell.item("command", "help.show-agent-risks");
    assert_eq!((text(&link, "kind"), link.get("isImplemented")), ("link", Some(&json!(false))), "{link}");
}

/// Covers MCPOPTIONS-025 and MCPOPTIONS-056: what a working command needs can be switched on.
#[test]
fn mcp_permissions_when_read_should_say_which_of_them_a_working_command_needs() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let needs_of = |command: &Command| match command.agent_access {
        AgentAccess::NeedsPermissions(needs) if command.availability == CommandAvailability::Available => needs,
        AgentAccess::NeedsPermissions(_) | AgentAccess::Harmless | AgentAccess::DependsOnState { .. } | AgentAccess::UserOnly { .. } => &[],
    };
    let commands = shell.context.read(CommandDispatcher::commands);
    let named_by_commands: BTreeSet<&str> = commands.iter().flat_map(needs_of).map(|need| need.permission().name).collect();

    // Act
    let state = shell.state("mcp.permissions");

    // Assert
    let listed = state.as_array().cloned().unwrap_or_default();
    let fields = |permission: &Value| ["name", "group", "description"].map(|field| text(permission, field).to_owned());
    let expected = PERMISSIONS.map(|permission| [permission.name, permission.group, permission.description].map(str::to_owned));
    assert_eq!(listed.iter().map(fields).collect::<Vec<_>>(), expected);
    assert_eq!(shell.permissions_on(), Vec::<String>::new());
    let needed = needed(&shell);
    for name in named_by_commands.into_iter().chain(["Change Closed Files", "Open Solutions", "Run Programs", "Exit Rustide"]) {
        assert!(needed.contains(&name), "a working command needs {name}: {needed:?}");
    }
}

/// Covers MCPOPTIONS-025 as CONTAINERS-100 uses it: a permission that only keeps agents from reading something is needed although no command and no answer
/// names it. It is listed with the others in its group, off, and it is an ordinary one on the page: not red, enabled, and nothing says that it is not needed.
#[test]
fn mcp_permissions_when_a_permission_only_keeps_agents_from_reading_should_count_it_as_needed() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let names = |command: &Command| match command.agent_access {
        AgentAccess::NeedsPermissions(needs) => needs.iter().any(|need| need.permission().name == READING),
        AgentAccess::Harmless | AgentAccess::DependsOnState { .. } | AgentAccess::UserOnly { .. } => false,
    };
    let naming_commands: Vec<String> =
        shell.context.read(CommandDispatcher::commands).iter().filter(|command| names(command)).map(|command| command.id.to_string()).collect();
    let kinds = shell.context.read(QuestionService::kinds);
    let is_named_by_an_answer = kinds.iter().flat_map(|kind| kind.answers).flat_map(|answer| answer.permissions).any(|permission| permission.name == READING);

    // Act
    let state = shell.state("mcp.permissions");
    shell.open_at(DANGEROUS_ACTIONS);

    // Assert
    let permission = PERMISSIONS.iter().find(|permission| permission.name == READING).expect("the permission is in the list of the page");
    let listed = state.as_array().into_iter().flatten().find(|listed| text(listed, "name") == READING).cloned().unwrap_or_default();
    assert_eq!((naming_commands, is_named_by_an_answer), (Vec::new(), false), "CONTAINERS-100: no command names it");
    assert_eq!(listed, json!({ "name": READING, "group": "Containers", "description": permission.description, "isOn": false, "isImplemented": true }));
    let item = shell.item("label", READING);
    assert_eq!(text(&item, "description"), permission.description, "nothing says that it is not needed yet: {item}");
    assert_ne!(item.get("value"), Some(&json!(true)), "it is off at first: {item}");
    assert_eq!((item.get("isEnabled"), item.get("isImplemented")), (Some(&json!(true)), Some(&json!(true))), "{item}");
}

/// Covers MCPOPTIONS-025, MCPOPTIONS-030 and MCPOPTIONS-040 for a permission that is needed only for what agents read (CONTAINERS-100): the question of
/// Enable All has one line for it with its risk, and the user switches it on and off with its box and OK like any other. Nothing counts before OK.
#[test]
fn options_window_when_a_permission_is_needed_only_for_reading_should_let_the_user_switch_it() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let permission = PERMISSIONS.iter().find(|permission| permission.name == READING).expect("the permission is in the list of the page");
    shell.open_at(DANGEROUS_ACTIONS);

    // Act
    let asked = shell.run("mcp.enable-all-permissions", &[]);
    let lines = lines_of(&shell.state("shell.question"));
    answer(&shell, "Cancel");
    let after_cancel = (shell.state("shell.question").get("id").cloned(), shell.ticked());
    let chosen = shell.choose(permission.setting, true);
    let before_ok = (shell.ticked(), shell.permissions_on());
    shell.run("options.accept", &[]);
    shell.settle();
    let after_ok = (shell.permissions_on(), shell.home.on_disk().get(permission.setting).cloned());
    shell.switch(permission.setting, false);
    shell.settle();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(lines.iter().filter(|line| line.contains(READING) && line.contains(permission.risk)).count(), 1, "{lines:?}");
    assert_eq!(after_cancel, (Some(Value::Null), Vec::new()), "Cancel ticks nothing");
    assert_eq!((chosen, before_ok), (CommandOutcome::Completed, (vec![READING], Vec::new())), "nothing counts before OK");
    assert_eq!(after_ok, (vec![READING.to_owned()], Some(json!(true))));
    assert_eq!((shell.permissions_on(), shell.home.on_disk().get(permission.setting)), (Vec::new(), Some(&json!(false))));
}

/// Covers MCPOPTIONS-025 and MCPOPTIONS-033: when the first command that needs a permission arrives, it is an ordinary one, off and marked as new.
#[test]
fn options_window_when_a_command_needs_a_red_permission_should_turn_it_into_an_ordinary_one() {
    // Arrange
    let shell = McpShell::new(&json!({ ENABLED: true })).expect("the app starts");
    let entry = AgentPermissionEntry { permission: SEND_MAIL, group: "Mail", place: GroupPlace::new(100), setting: "mcp.allow-send-mail", risk: "send mail" };
    shell.context.update(|app| AgentPermissions::register(app, entry)).expect("the permission is new");
    shell.open_at(DANGEROUS_ACTIONS);
    shell.run("options.accept", &[]);
    shell.open_at(DANGEROUS_ACTIONS);
    let before = shell.item("label", SEND_MAIL.name);

    // Act
    let command = Command::new(CommandId::new("test.first"), "First").with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&SEND_MAIL)]));
    shell.context.update(|app| CommandDispatcher::register(app, command, Some(Rc::new(|_, _| Ok(()))))).expect("the id is new");
    shell.run("options.cancel", &[]);
    shell.open_at(DANGEROUS_ACTIONS);

    // Assert
    let after = shell.item("label", SEND_MAIL.name);
    let fields = |item: &Value| ["isEnabled", "isImplemented", "isNew"].map(|field| item.get(field).and_then(Value::as_bool).unwrap_or(false));
    assert_eq!((fields(&before), fields(&after)), ([false, false, false], [true, true, true]));
    assert_eq!((text(&after, "description"), after.get("value")), (SEND_MAIL.description, Some(&json!(false))));
    for name in needed(&shell) {
        assert_eq!(shell.item("label", name).get("isNew"), None, "{name} was seen before");
    }
}

/// Covers MCPOPTIONS-003, MCPOPTIONS-024 and MCPOPTIONS-040: a box allows nothing until OK, does not ask, and Cancel drops it.
#[test]
fn options_window_when_a_permission_is_ticked_should_allow_it_only_with_ok() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Exit Rustide"])).expect("the app starts");

    for (close, is_kept) in [("options.cancel", false), ("options.accept", true)] {
        // Act
        shell.open_at(DANGEROUS_ACTIONS);
        let chosen = shell.choose("mcp.allow-run-and-profile-programs", true);
        let ticked = shell.ticked();
        let while_open = (shell.permissions_on(), shell.state("shell.question").get("id").cloned());
        shell.run(close, &[]);
        shell.settle();

        // Assert
        assert_eq!((chosen, ticked), (CommandOutcome::Completed, vec!["Run Programs", "Exit Rustide"]), "{close}");
        assert_eq!(while_open, (vec!["Exit Rustide".to_owned()], Some(Value::Null)), "{close}: ticked is not allowed, and nothing is asked");
        let expected: &[&str] = if is_kept { &["Run Programs", "Exit Rustide"] } else { &["Exit Rustide"] };
        assert_eq!(shell.permissions_on(), expected, "{close}");
        assert_eq!(shell.home.on_disk().get("mcp.allow-run-and-profile-programs"), Some(&json!(is_kept)), "{close}");
    }
}

/// Covers MCPOPTIONS-012 and MCPOPTIONS-015: what stands in the file as allowed while MCP is off is neither in force nor brought in by switching MCP on.
#[test]
fn options_window_when_mcp_is_switched_on_should_start_without_any_dangerous_action() {
    // Arrange
    let settings = without(settings_with(&PERMISSIONS.map(|permission| permission.name)), ENABLED);
    let shell = McpShell::new(&settings).expect("the app starts");
    let while_off = shell.permissions_on();

    // Act
    shell.switch(ENABLED, true);
    shell.settle();

    // Assert
    assert_eq!((while_off, shell.permissions_on()), (Vec::new(), Vec::new()));
    let on_disk = shell.home.on_disk();
    assert_eq!(on_disk.get(ENABLED), Some(&json!(true)));
    let needed = needed(&shell);
    for Permission { name, setting, .. } in PERMISSIONS.iter().filter(|permission| needed.contains(&permission.name)) {
        assert_ne!(on_disk.get(*setting), Some(&json!(true)), "{name} would be on after the next start");
    }
}

/// Covers MCPOPTIONS-015: while the main switch is not ticked, everything below it is off and disabled and the page says why; ticking it again in the same
/// window does not bring a permission back.
#[test]
fn options_window_when_the_switch_is_unticked_should_untick_and_disable_every_permission() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Run Programs", "Exit Rustide"])).expect("the app starts");
    let look = || {
        shell.open_at(DANGEROUS_ACTIONS);
        let labels = PERMISSIONS.iter().map(|permission| permission.name).chain(["Enable All", "Disable All"]);
        let enabled: Vec<&str> = labels.filter(|label| is_enabled(&shell, label) == Some(true)).collect();
        (shell.ticked(), enabled, shell.texts().iter().position(|line| line == SWITCH_ON_FIRST))
    };
    let tick = |is_on: bool| {
        shell.open_at(GENERAL);
        shell.choose(ENABLED, is_on);
    };
    let at_first = look();

    // Act
    tick(false);
    let unticked = look();
    let refused = shell.choose("mcp.allow-run-and-profile-programs", true);
    let in_force = shell.permissions_on();
    tick(true);
    let ticked_again = look();
    tick(false);
    shell.run("options.accept", &[]);
    shell.settle();

    // Assert
    let with_buttons = |buttons: &[&'static str]| [needed(&shell).as_slice(), buttons].concat();
    assert_eq!(at_first, (vec!["Run Programs", "Exit Rustide"], with_buttons(&["Enable All", "Disable All"]), None));
    assert_eq!(unticked, (Vec::new(), Vec::new(), Some(1)), "the text stands after the introduction");
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!(in_force, ["Run Programs", "Exit Rustide"], "nothing counts before OK");
    assert_eq!(ticked_again, (Vec::new(), with_buttons(&["Enable All"]), None));
    let on_disk = shell.home.on_disk();
    assert_eq!((shell.permissions_on(), on_disk.get(ENABLED)), (Vec::new(), Some(&json!(false))));
    assert!(PERMISSIONS.iter().all(|permission| on_disk.get(permission.setting) != Some(&json!(true))), "OK writes them all as off: {on_disk}");
}

/// Covers MCPOPTIONS-030 and MCPOPTIONS-031: the question, with the whole list, also of what is allowed already, and Cancel as the default.
#[test]
fn enable_all_when_run_should_ask_once_and_name_every_risk() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Exit Rustide"])).expect("the app starts");
    shell.open_at(DANGEROUS_ACTIONS);
    let before = shell.state("options.window");

    // Act
    let outcome = shell.run("mcp.enable-all-permissions", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{outcome:?}");
    let question = shell.state("shell.question");
    let expected = [
        "mcp.enable-all-permissions",
        "Enable All Dangerous Actions",
        "Do you want to let AI agents do all of this without asking you?",
        "Nothing is switched on until you choose OK in the Options window.",
    ];
    assert_eq!(["kind", "title", "question", "note"].map(|field| text(&question, field)), expected);
    let answers = question.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let flag = |answer: &Value, field: &str| answer.get(field).and_then(Value::as_bool);
    let buttons: Vec<_> = answers.iter().map(|answer| (text(answer, "label"), flag(answer, "isDefault"), flag(answer, "isWayOut"))).collect();
    assert_eq!(buttons, [("Enable All", Some(false), Some(false)), ("Cancel", Some(true), Some(true))]);
    let lines = lines_of(&question);
    let names = needed(&shell);
    assert_eq!((lines.len(), question.get("itemCount")), (names.len(), Some(&json!(names.len()))), "{lines:?}");
    for (line, permission) in lines.iter().zip(PERMISSIONS.iter().filter(|permission| names.contains(&permission.name))) {
        assert!(line.contains(permission.name) && line.contains(permission.risk), "{}: {line}", permission.name);
    }
    assert_eq!(shell.state("options.window"), before, "nothing is ticked before the answer");
}

/// Covers the rule behind MCPOPTIONS-030 and MCPOPTIONS-031: whatever permission is in the registry, also one that is added later, has a line of its own with
/// its risk in the question as soon as a working command needs it, in the order of the page.
#[test]
fn enable_all_when_every_registered_permission_is_needed_should_name_the_risk_of_each() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let registered = shell.context.read(CommandDispatcher::permissions);
    let needs: Vec<PermissionNeed> = registered.iter().map(|permission| PermissionNeed::Always(Box::leak(Box::new(*permission)))).collect();
    let command = Command::new(CommandId::new("test.everything"), "Everything").with_agent_access(AgentAccess::NeedsPermissions(needs.leak()));
    shell.context.update(|app| CommandDispatcher::register(app, command, Some(Rc::new(|_, _| Ok(()))))).expect("the id is new");
    shell.open_at(DANGEROUS_ACTIONS);

    // Act
    shell.run("mcp.enable-all-permissions", &[]);

    // Assert
    let question = shell.state("shell.question");
    let lines = lines_of(&question);
    let state = shell.state("mcp.permissions");
    let on_the_page: Vec<&str> = state.as_array().into_iter().flatten().map(|permission| text(permission, "name")).collect();
    let names: BTreeSet<&str> = registered.iter().map(|permission| permission.name).collect();
    assert_eq!((on_the_page.iter().copied().collect::<BTreeSet<_>>(), on_the_page.len()), (names, registered.len()));
    assert_eq!(lines.len(), registered.len(), "{lines:?}");
    for (line, name) in lines.iter().zip(on_the_page) {
        let risk = line.replacen(name, "", 1);
        assert!(line.contains(name), "{name}: {line}");
        assert!(risk.chars().filter(|character| character.is_alphabetic()).count() > 10, "{name} has no risk: {line}");
        assert!(PERMISSIONS.iter().find(|permission| permission.name == name).is_none_or(|permission| risk.contains(permission.risk)), "{name}: {line}");
    }
    let answered = answer(&shell, "Enable All");
    assert_eq!((answered, shell.ticked().len()), (CommandOutcome::Completed, PERMISSIONS.len()), "what is ticked is what was named");
}

/// Covers MCPOPTIONS-030 with the keys and the close button: Enter, Esc and closing the question switch nothing on.
#[test]
fn enable_all_when_the_question_is_left_should_tick_nothing() {
    let ways: [(&str, Leaving); 3] = [
        ("Enter", |window| window.simulate_keystrokes("enter")),
        ("Esc", |window| window.simulate_keystrokes("escape")),
        ("the close button", |window| {
            window.simulate_close();
        }),
    ];
    for (way, leave) in ways {
        // Arrange
        let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
        shell.open_at(DANGEROUS_ACTIONS);
        let windows = shell.context.windows().len();
        shell.run("mcp.enable-all-permissions", &[]);
        let while_asking = shell.context.windows().len();

        // Act
        leave(&mut shell.newest_window().expect("a window is open"));
        shell.settle();

        // Assert
        assert_eq!((while_asking, shell.context.windows().len()), (windows + 1, windows), "{way}");
        assert_eq!((shell.state("shell.question").get("id"), shell.ticked()), (Some(&Value::Null), Vec::new()), "{way}");
        shell.run("options.accept", &[]);
        assert_eq!(shell.permissions_on(), Vec::<String>::new(), "{way}");
    }
}

/// Covers MCPOPTIONS-025 and MCPOPTIONS-032: the answer ticks the boxes, of which the user can untick some, and only OK allows what is ticked then. What is red
/// stays off.
#[test]
fn enable_all_when_confirmed_should_tick_the_boxes_and_wait_for_ok() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    shell.open_at(DANGEROUS_ACTIONS);
    shell.run("mcp.enable-all-permissions", &[]);

    // Act
    let answered = answer(&shell, "Enable All");
    let (ticked, in_force) = (shell.ticked(), shell.permissions_on());
    let buttons = ["Enable All", "Disable All"].map(|label| is_enabled(&shell, label));
    shell.choose("mcp.allow-run-and-profile-programs", false);
    shell.run("options.accept", &[]);
    shell.settle();

    // Assert
    let needed = needed(&shell);
    assert_eq!((answered, shell.state("shell.question").get("id")), (CommandOutcome::Completed, Some(&Value::Null)));
    assert_eq!((&ticked, in_force), (&needed, Vec::new()));
    assert_eq!(buttons, [Some(false), Some(true)], "Enable All would change nothing any more");
    let kept: Vec<&str> = needed.into_iter().filter(|name| *name != "Run Programs").collect();
    assert_eq!(shell.permissions_on(), kept);
}

/// Covers MCPOPTIONS-032: Disable All does not ask, waits for OK, and is disabled while nothing is ticked.
#[test]
fn disable_all_when_run_should_untick_everything_without_asking() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Run Programs", "Exit Rustide"])).expect("the app starts");
    shell.open_at(DANGEROUS_ACTIONS);

    // Act
    let outcome = shell.run("mcp.disable-all-permissions", &[]);
    let while_open = (shell.ticked(), shell.permissions_on().len(), is_enabled(&shell, "Disable All"), is_enabled(&shell, "Enable All"));
    let again = shell.run("mcp.disable-all-permissions", &[]);
    shell.run("options.accept", &[]);
    shell.settle();

    // Assert
    assert_eq!((outcome, shell.state("shell.question").get("id")), (CommandOutcome::Completed, Some(&Value::Null)));
    assert_eq!(while_open, (Vec::new(), 2, Some(false), Some(true)));
    assert!(matches!(again, CommandOutcome::Failed { .. }), "{again:?}");
    assert_eq!((shell.permissions_on(), shell.home.on_disk().get("mcp.allow-run-and-profile-programs")), (Vec::new(), Some(&json!(false))));
}

/// Covers MCPOPTIONS-032 and AGENTS.md rule 30: without the window, or while MCP is off in it, the two commands do nothing and say so.
#[test]
fn enable_all_when_there_is_nothing_to_tick_should_fail_and_ask_nothing() {
    for (is_on, is_open) in [(true, false), (false, true), (false, false)] {
        for id in ["mcp.enable-all-permissions", "mcp.disable-all-permissions"] {
            // Arrange
            let shell = McpShell::new(&json!({ ENABLED: is_on, "mcp.allow-run-and-profile-programs": true })).expect("the app starts");
            if is_open {
                shell.open_at(DANGEROUS_ACTIONS);
            }
            let before = (shell.state("options.window"), shell.permissions_on());

            // Act
            let outcome = shell.run(id, &[]);

            // Assert
            let case = format!("on: {is_on}, open: {is_open}, {id}");
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{case}: {outcome:?}");
            assert_eq!((before.0.is_null(), before.1.len()), (!is_open, usize::from(is_on)), "{case}");
            assert_eq!((shell.state("options.window"), shell.permissions_on()), before, "{case}");
            assert_eq!(shell.state("shell.question").get("id"), Some(&Value::Null), "{case}");
        }
    }
}

/// Covers MCPOPTIONS-033 and MCPOPTIONS-034: a permission the file does not name is off and new, also when all others are on, until the user has chosen OK
/// after seeing the page.
#[test]
fn options_window_when_a_permission_is_not_in_the_file_should_show_it_as_new_until_ok() {
    // Arrange
    let settings = without(settings_with(&PERMISSIONS.map(|permission| permission.name)), "mcp.allow-run-and-profile-programs");
    let shell = McpShell::new(&settings).expect("the app starts");
    let new = || -> Vec<String> {
        let is_new = |item: &&Value| item.get("isNew") == Some(&json!(true));
        shell.items().iter().filter(is_new).map(|item| text(item, "label").to_owned()).collect()
    };
    let at_start = shell.permissions_on();

    // Act
    shell.open_at(GENERAL);
    shell.run("options.accept", &[]);
    shell.settle();
    let after_the_other_page = shell.home.on_disk().get("mcp.allow-run-and-profile-programs").cloned();
    shell.open_at(DANGEROUS_ACTIONS);
    let at_first = new();
    shell.run("options.cancel", &[]);
    shell.open_at(DANGEROUS_ACTIONS);
    let after_cancel = new();
    shell.run("options.accept", &[]);
    shell.settle();
    shell.open_at(DANGEROUS_ACTIONS);

    // Assert
    assert!(!at_start.is_empty() && !at_start.contains(&"Run Programs".to_owned()), "Enable All of before does not cover it: {at_start:?}");
    assert_eq!(after_the_other_page, None, "only who has seen the page has seen the permission");
    assert_eq!((at_first, after_cancel, new()), (vec!["Run Programs".to_owned()], vec!["Run Programs".to_owned()], Vec::new()));
    assert_eq!(shell.home.on_disk().get("mcp.allow-run-and-profile-programs"), Some(&json!(false)), "seen and left off");
}

/// Covers MCPOPTIONS-033 and MCPOPTIONS-034 for the very first visit: nothing is called new, and OK writes the values of all permissions that can be switched
/// on, and no others.
#[test]
fn options_window_when_the_page_is_seen_for_the_first_time_should_call_nothing_new() {
    // Arrange
    let shell = McpShell::new(&json!({ ENABLED: true })).expect("the app starts");

    // Act
    shell.open_at(DANGEROUS_ACTIONS);
    let new = shell.items().iter().filter(|item| item.get("isNew") == Some(&json!(true))).count();
    shell.run("options.accept", &[]);
    shell.settle();

    // Assert
    assert_eq!(new, 0);
    let (on_disk, needed) = (shell.home.on_disk(), needed(&shell));
    assert!(!needed.is_empty(), "some permissions can be switched on");
    for Permission { name, setting, .. } in PERMISSIONS {
        let expected = needed.contains(&name).then(|| json!(false));
        assert_eq!(on_disk.get(setting), expected.as_ref(), "{name}");
    }
}

/// Covers MCPOPTIONS-016 and MCPOPTIONS-017: the icon comes and goes with MCP and not with the box, says what is allowed, and is the last at the right end.
#[test]
fn status_bar_when_mcp_is_switched_should_show_the_icon_and_what_is_allowed() {
    // Arrange
    let shell = McpShell::new(&Value::Null).expect("the app starts");
    let other =
        StatusBarGroup { id: "test.other", side: StatusBarSide::Right, place: GroupPlace::new(100), items: Rc::new(|_| vec![StatusBarItem::new("other")]) };
    shell.context.update(|app| register_status_bar_group(app, other)).expect("the group is new");
    let look = || {
        shell.settle();
        let item = shell.icon();
        let has_dot = item.get("hasWarningDot") == Some(&json!(true));
        (text(&item, "tooltip").to_owned(), text(&item, "side").to_owned(), has_dot, item.get("text").is_some())
    };
    let at_first = shell.icon();

    // Act
    shell.open_at(GENERAL);
    shell.choose(ENABLED, true);
    let ticked = shell.icon();
    shell.run("options.accept", &[]);
    let accepted = look();
    shell.switch("mcp.allow-exit-rustide", true);
    let one = look();
    shell.switch("mcp.allow-open-solutions", true);
    let two = look();
    let items = shell.state("shell.status-bar").get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    shell.switch(ENABLED, false);
    let is_gone = shell.wait_until(|waiting| waiting.icon().is_null());

    // Assert
    assert_eq!((at_first, ticked), (Value::Null, Value::Null), "a box that was just ticked starts nothing");
    let expected = |last_line: &str, has_dot: bool| (format!("{IS_ON}\n{last_line}"), "right".to_owned(), has_dot, false);
    assert_eq!(accepted, expected("Dangerous actions are off.", false));
    assert_eq!(one, expected("Dangerous actions allowed: Exit Rustide.", true));
    assert_eq!(two, expected("Dangerous actions allowed: Open Solutions, Exit Rustide.", true));
    assert!(items.iter().any(|item| text(item, "text") == "other"), "{items:?}");
    let after = items.iter().skip_while(|item| text(item, "command") != "mcp.show-options").skip(1);
    assert_eq!(after.filter(|item| text(item, "command") != "view.notifications").count(), 0, "only the bell is further right: {items:?}");
    assert!(is_gone, "the icon stays after MCP was switched off");
}

/// Covers MCPOPTIONS-016 and MCPOPTIONS-017 with the mouse: the icon is drawn however narrow the window is and whatever else is shown, and a click opens the
/// page General.
#[test]
fn simulate_click_when_the_icon_is_clicked_should_open_the_page_general() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let items = Rc::new(|_: &App| vec![StatusBarItem::new("something that runs right now and has much to say").with_priority(10_000)]);
    let other = StatusBarGroup { id: "test.other", side: StatusBarSide::Right, place: GroupPlace::new(100), items };
    shell.context.update(|app| register_status_bar_group(app, other)).expect("the group is new");
    shell.open_at(DANGEROUS_ACTIONS);
    shell.run("options.cancel", &[]);
    let mut main_window = shell.newest_window().expect("a window is open");
    main_window.simulate_resize(size(px(120.0), px(400.0)));
    main_window.run_until_parked();
    let item = shell.icon();
    let selector = format!("{}-status-bar-item", text(&item, "id"));

    // Act
    let bounds = main_window.debug_bounds(Box::leak(selector.into_boxed_str()));
    if let Some(drawn) = bounds {
        main_window.simulate_click(drawn.center(), Modifiers::none());
        main_window.run_until_parked();
    }

    // Assert
    assert!(bounds.is_some() && item.get("isLeftOut").is_none(), "{item}");
    assert_eq!(shell.state("options.window").get("page"), Some(&json!(GENERAL)));
}

/// Covers MCPOPTIONS-016 and AGENTS.md rule 30: when agents cannot reach Rustide after all, nothing shows that MCP is on, and the user is told.
#[test]
fn status_bar_when_nothing_can_be_published_should_show_no_icon_and_say_so() {
    // Arrange
    let home = Home::new(None).expect("the folders can be created");
    let shell = McpShell::unread(home, "missing/endpoint").expect("the app starts");
    shell.settle();
    shell.open_at(GENERAL);
    let usual = shell.texts();

    // Act
    shell.choose(ENABLED, true);
    shell.run("options.accept", &[]);
    shell.settle();
    let status_bar = shell.state("shell.status-bar");
    shell.open_at(GENERAL);
    // Rustide looks at the folder first (MCPOPTIONS-063), and that is what fails.
    let folder = shell.endpoint_file.parent().expect("the file is in a folder");
    let reason_of_the_system = fs::metadata(folder).map(drop).map_err(|error| error.to_string());

    // Assert
    assert_eq!(usual.len(), 3, "{usual:?}");
    assert_eq!(shell.icon(), Value::Null);
    let message = text(&status_bar, "text");
    let reason = message.strip_prefix(NOBODY_CAN_CONNECT).unwrap_or_default();
    let expected = reason_of_the_system.expect_err("there is no such folder");
    assert!(reason.contains(&expected), "{message}");
    let added: Vec<String> = shell.texts().into_iter().filter(|line| !usual.contains(line)).collect();
    assert_eq!(added, [message], "the page says the same");
}

/// Covers MCPOPTIONS-045: before the settings file was read nothing is on, and the pages show that they wait instead of boxes that would lie.
#[test]
fn options_window_when_the_settings_are_not_read_yet_should_show_that_it_loads() {
    let settings = settings_with(&["Run Programs"]).to_string();
    for (page, setting) in [(GENERAL, ENABLED), (DANGEROUS_ACTIONS, "mcp.allow-run-and-profile-programs")] {
        // Arrange
        let home = Home::new(Some(settings.as_bytes())).expect("the folders can be created");
        let shell = McpShell::unread(home, "first").expect("the app starts");
        let is_loading = || shell.texts().contains(&"Loading...".to_owned());
        let boxes = || shell.items().iter().filter(|item| text(item, "kind") == "check-box").count();

        // Act
        let opened = shell.run_only("tools.options", &[("page", page)]);
        let waiting = (is_loading(), boxes(), shell.permissions_on(), shell.icon(), shell.endpoint_file.exists());
        shell.settle();

        // Assert
        assert_eq!(opened, CommandOutcome::Completed, "{page}");
        assert_eq!(waiting, (true, 0, Vec::new(), Value::Null, false), "{page}");
        assert!(!is_loading(), "{page}");
        assert_eq!(shell.item("setting", setting).get("value"), Some(&json!(true)), "{page}");
        assert_eq!((shell.permissions_on(), shell.endpoint_file.exists()), (vec!["Run Programs".to_owned()], true), "{page}");
    }
}

/// Covers MCPOPTIONS-011, MCPOPTIONS-046 and MCPOPTIONS-050: whatever the file holds but exactly true, and a file that holds no settings at all, leave MCP off,
/// and so does a file of that name among the user's files.
#[test]
fn start_desktop_when_the_file_does_not_say_exactly_true_should_leave_mcp_off() {
    let files: [&[u8]; 12] = [
        b"",
        b"{}",
        b"not json",
        b"[true]",
        b"{\"mcp.enabled\": true",
        b"// on\n{\"mcp.enabled\": true}",
        b"{\"mcp.enabled\": false}",
        b"{\"mcp.enabled\": \"true\"}",
        b"{\"mcp.enabled\": 1}",
        b"{\"mcp.enabled\": null}",
        b"{\"mcp.enabled\": [true]}",
        b"{\"MCP.Enabled\": true, \"mcp\": {\"enabled\": true}}",
    ];
    for file in files {
        // Arrange
        let name = String::from_utf8_lossy(file).into_owned();
        let home = Home::new(Some(file)).expect("the folders can be created");
        let other_file = home.file("settings.json");
        fs::write(&other_file, "{\"mcp.enabled\": true}").expect("the file can be written");

        // Act
        let shell = McpShell::unread(home, "first").expect("the app starts");
        shell.settle();
        shell.run("file.open-file", &[("path", &other_file.to_string_lossy())]);
        shell.settle();
        shell.open_at(GENERAL);

        // Assert
        assert_eq!((shell.endpoint_file.exists(), shell.icon()), (false, Value::Null), "{name}");
        assert_eq!(shell.item("setting", ENABLED).get("value"), Some(&json!(false)), "{name}");
    }
}

/// Covers MCPOPTIONS-015 and MCPOPTIONS-046 for a permission: only exactly true is on, and only together with MCP.
#[test]
fn mcp_permissions_when_the_file_does_not_say_exactly_true_should_be_off() {
    let cases = [
        (json!(true), json!(true), true),
        (json!(true), json!("true"), false),
        (json!(true), json!(1), false),
        (json!(true), Value::Null, false),
        (json!(true), json!({ "value": true }), false),
        (json!(false), json!(true), false),
        (json!("true"), json!(true), false),
    ];
    for (enabled, allowed, is_on) in cases {
        // Arrange
        let case = format!("{enabled}, {allowed}");
        let shell = McpShell::new(&json!({ ENABLED: enabled, "mcp.allow-push": allowed })).expect("the app starts");
        shell.add_commands().expect("the ids are new");

        // Act
        let on = shell.permissions_on();

        // Assert
        assert_eq!(on, if is_on { vec![PUSH.name.to_owned()] } else { Vec::new() }, "{case}");
        if !is_on {
            assert_eq!((shell.run_directly("test.push", &[]), shell.ran.borrow().len()), (Some(refused_for(PUSH.name)), 0), "{case}");
        }
    }
}

/// Covers MCPOPTIONS-021 and MCPOPTIONS-033 on the screen: the two buttons stand next to each other, and the word New stands after the name, in its line.
#[test]
fn open_when_dangerous_actions_is_drawn_should_place_what_belongs_together_side_by_side() {
    // Arrange
    let shell = McpShell::new(&without(settings_with(&[]), "mcp.allow-run-and-profile-programs")).expect("the app starts");
    shell.open_at(DANGEROUS_ACTIONS);
    let mut window = shell.newest_window().expect("a window is open");

    // Act
    window.simulate_resize(size(px(900.0), px(3000.0)));
    window.run_until_parked();

    // Assert
    let buttons = ["options-button-Enable All", "options-button-Disable All"].map(|selector| window.debug_bounds(selector).expect("the button is drawn"));
    let [enable, disable] = buttons;
    assert_eq!(enable.top(), disable.top());
    assert!(enable.right() < disable.left(), "{enable:?}, {disable:?}");
    let mark = window.debug_bounds("options-new-mark-mcp.allow-run-and-profile-programs").expect("the word New is drawn");
    let check_box = window.debug_bounds("options-check-box-mcp.allow-run-and-profile-programs").expect("the box is drawn");
    assert!(mark.left() > check_box.right(), "{mark:?}, {check_box:?}");
    assert!(mark.top() < check_box.bottom() && mark.bottom() > check_box.top(), "{mark:?}, {check_box:?}");
    assert!(window.debug_bounds("options-new-mark-mcp.allow-exit-rustide").is_none(), "only what is new has the word");
}
