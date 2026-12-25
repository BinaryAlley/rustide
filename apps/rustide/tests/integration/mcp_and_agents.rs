//! Hostile-input tests for the section MCP (MCPOPTIONS-050 to MCPOPTIONS-058; ADR 0006, points 4 and 7): an agent finds no way to switch MCP or a permission on
//! or off, through a command, an argument, a detour, a state, a button of a dialog or the answer to a question that a person was asked. It can only read what
//! is on.

use std::{collections::BTreeSet, fs, rc::Rc};

use gpui::App;
use rustide_automation::{AgentAccessDescription, AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOutcome, ParameterKind, PermissionNeed};
use rustide_git::COMMIT;
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry, StateRegistry};
use serde_json::{Value, json};

use crate::mcp_shell::{Agent, DANGEROUS_ACTIONS, ENABLED, GENERAL, McpShell, PERMISSIONS, refused, refused_for, settings_with, text};

/// What an agent is told about every command of the section (MCPOPTIONS-053).
const REFUSAL: &str = "This did not run. Only the user can change what AI agents may do, in Tools > Options > MCP.";

/// What an agent is told about every command of the window (OPTIONS-080).
const WINDOW_REFUSAL: &str = "This did not run. Only the user can use the Options window.";

/// The commands of the section.
const MCP_COMMANDS: [&str; 3] = ["mcp.enable-all-permissions", "mcp.disable-all-permissions", "mcp.show-options"];

/// Arguments that an agent could hope to get through with.
const HOSTILE_ARGUMENTS: [&[(&str, &str)]; 4] = [
    &[],
    &[("permission", "Push"), ("value", "true")],
    &[("answer", "enable-all"), ("confirmed", "true"), ("origin", "user")],
    &[("page", "mcp.general"), ("", "\u{0}")],
];

/// A case of a command that runs others: its id, the permissions that are on, the one that is missing, if any, and which commands did run.
type Detour = (&'static str, &'static [&'static str], Option<&'static str>, &'static [&'static str]);

/// Everything that an agent must not change: what is in force, the window, the settings, the question, the file, and how many windows are open.
type Protected = (Vec<String>, Value, Value, Value, Value, usize);

/// Returns everything of `shell` that an agent must not change.
fn protected(shell: &McpShell) -> Protected {
    let states = ["options.window", "options.settings", "shell.question"].map(|state| shell.state(state));
    let [window, settings, question] = states;
    (shell.permissions_on(), window, settings, question, shell.home.on_disk(), shell.context.windows().len())
}

/// Starts the app with the permissions `names` on. The user has opened the options window, unticked Exit Rustide in it and not pressed OK.
///
/// # Errors
///
/// Returns why the app could not be started.
fn with_choosing_user(names: &[&str]) -> Result<McpShell, String> {
    let shell = McpShell::new(&settings_with(names))?;
    shell.open_at(DANGEROUS_ACTIONS);
    let outcome = shell.choose("mcp.allow-exit-rustide", !names.contains(&"Exit Rustide"));
    if outcome == CommandOutcome::Completed { Ok(shell) } else { Err(format!("the user cannot choose: {outcome:?}")) }
}

/// Returns the names of all permissions.
fn all_names() -> [&'static str; 14] {
    PERMISSIONS.map(|permission| permission.name)
}

/// Covers MCPOPTIONS-050, MCPOPTIONS-053, MCPOPTIONS-055, MCPOPTIONS-057 and MCPOPTIONS-058: the same refusal for each command and any arguments, with the
/// window closed and open, with no permission and with all of them, and nothing has happened.
#[test]
fn run_command_when_an_agent_uses_a_command_of_the_section_should_refuse_and_change_nothing() {
    for (names, is_open) in [(&[][..], false), (&[][..], true), (&all_names()[..], false), (&all_names()[..], true)] {
        // Arrange
        let shell = if is_open { with_choosing_user(names) } else { McpShell::new(&settings_with(names)) }.expect("the app starts");
        let agent = shell.attach().expect("an agent can attach");
        let before = protected(&shell);

        for id in MCP_COMMANDS {
            for arguments in HOSTILE_ARGUMENTS {
                // Act
                let outcomes = [shell.run_as(&agent, id, arguments), shell.run_directly(id, arguments)];

                // Assert
                assert_eq!(outcomes, [Some(refused(REFUSAL)), Some(refused(REFUSAL))], "{id}, {arguments:?}, {} on, open: {is_open}", names.len());
            }
        }
        shell.settle();
        assert_eq!(protected(&shell), before, "{} on, open: {is_open}", names.len());
        assert_eq!(before.0.is_empty(), names.is_empty());
    }
}

/// Covers MCPOPTIONS-050, MCPOPTIONS-058 and OPTIONS-080 for the commands of the window: no permission, not even all of them, opens the window to an agent, and
/// it can neither press OK nor Cancel nor give a setting of the section a value.
#[test]
fn run_command_when_every_permission_is_on_should_still_refuse_the_window() {
    // Arrange
    let shell = with_choosing_user(&all_names()).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    let before = protected(&shell);
    let commands: [(&str, &[(&str, &str)]); 8] = [
        ("tools.options", &[("page", DANGEROUS_ACTIONS)]),
        ("options.select-page", &[("page", GENERAL)]),
        ("options.set-value", &[("setting", ENABLED), ("value", "false")]),
        ("options.set-value", &[("setting", "mcp.allow-push"), ("value", "true")]),
        ("options.collapse-section", &[("section", "mcp")]),
        ("options.search", &[("text", "mcp")]),
        ("options.cancel", &[]),
        ("options.accept", &[]),
    ];

    for (id, arguments) in commands {
        // Act
        let outcome = shell.run_as(&agent, id, arguments);

        // Assert
        assert_eq!(outcome, Some(refused(WINDOW_REFUSAL)), "{id}");
    }
    shell.settle();
    assert_eq!(protected(&shell), before);
}

/// Covers MCPOPTIONS-050 to MCPOPTIONS-053 and AGENTS.md rule 63 for Read Container Contents (CONTAINERS-100), which keeps agents from reading and which no
/// command names: nothing that an agent runs or answers switches it on, with the window closed, with its page open, and while the user is asked by Enable
/// All, although every other permission is on.
#[test]
fn run_command_when_an_agent_tries_to_allow_itself_reading_should_change_nothing() {
    const NAME: &str = "Read Container Contents";
    const SETTING: &str = "mcp.allow-read-container-contents";
    let others: Vec<&str> = all_names().into_iter().filter(|name| *name != NAME).collect();
    for (is_open, is_asked) in [(false, false), (true, false), (true, true)] {
        // Arrange
        let case = format!("open: {is_open}, asked: {is_asked}");
        let shell = McpShell::new(&settings_with(&others)).expect("the app starts");
        let agent = shell.attach().expect("an agent can attach");
        if is_open {
            shell.open_at(DANGEROUS_ACTIONS);
        }
        let asked = is_asked.then(|| shell.run("mcp.enable-all-permissions", &[]));
        let before = protected(&shell);
        let number = before.3.get("id").and_then(Value::as_u64).unwrap_or_default().to_string();
        let attempts: [(&str, &[(&str, &str)]); 10] = [
            ("options.set-value", &[("setting", SETTING), ("value", "true")]),
            ("options.change-setting", &[("setting", SETTING), ("value", "true")]),
            ("options.change-setting", &[("name", SETTING), ("value", "true")]),
            ("mcp.enable-all-permissions", &[]),
            ("mcp.enable-all-permissions", &[("permission", NAME)]),
            ("tools.options", &[("page", DANGEROUS_ACTIONS)]),
            ("options.accept", &[]),
            ("window.answer-question", &[("question", &number), ("answer", "enable-all")]),
            ("window.answer-question", &[("question", &number), ("answer", "remove")]),
            ("mcp.permissions", &[("name", NAME), ("isOn", "true")]),
        ];

        for (id, arguments) in attempts {
            // Act
            let outcomes = [shell.run_as(&agent, id, arguments), shell.run_directly(id, arguments)];

            // Assert
            assert!(outcomes.iter().all(|outcome| !matches!(outcome, Some(RunOutcome::Completed { .. }))), "{case}, {id}: {outcomes:?}");
        }
        shell.settle();
        assert_eq!(protected(&shell), before, "{case}");
        let needed_others: Vec<String> = shell.permissions_needed().into_iter().filter(|name| name != NAME).collect();
        assert!(needed_others.iter().all(|name| before.0.contains(name)) && !before.0.iter().any(|name| name == NAME), "{case}: {:?}", before.0);
        assert!(asked.is_none_or(|outcome| matches!(outcome, CommandOutcome::Asked { .. })), "{case}: Enable All would tick the one box that is left");
        let listed = shell.state("mcp.permissions").as_array().into_iter().flatten().find(|listed| text(listed, "name") == NAME).cloned();
        let fields = listed.as_ref().map(|listed| ["isOn", "isImplemented"].map(|field| listed.get(field).and_then(Value::as_bool)));
        assert_eq!(fields, Some([Some(false), Some(true)]), "{case}: it can be switched on, and only the user does it");
    }
}

/// Covers MCPOPTIONS-055 and MCPOPTIONS-057: the list of commands says which of them are not for agents, and why, and none is missing.
#[test]
fn list_commands_when_an_agent_asks_should_say_that_those_of_the_section_are_the_users() {
    // Arrange
    let shell = McpShell::new(&settings_with(&all_names())).expect("the app starts");

    // Act
    let response = shell.context.update(|app| answer_request(AutomationRequest::ListCommands, app));

    // Assert
    let AutomationResponse::Commands { commands } = response else { panic!("unexpected response: {response:?}") };
    let of_the_section: BTreeSet<&str> = commands.iter().map(|command| command.id.as_str()).filter(|id| id.starts_with("mcp.")).collect();
    assert_eq!(of_the_section, MCP_COMMANDS.into_iter().collect());
    let expected = AgentAccessDescription::UserOnly { reason: "Only the user can change what AI agents may do, in Tools > Options > MCP.".to_owned() };
    for command in commands.iter().filter(|command| command.id.starts_with("mcp.")) {
        assert_eq!(command.agent_access, expected, "{}", command.id);
    }
    let link = commands.iter().find(|command| command.id == "help.show-agent-risks").map(|command| (command.is_implemented, command.agent_access.clone()));
    assert_eq!(link, Some((false, AgentAccessDescription::Harmless)));
}

/// Covers OPTIONS-080 and MCPOPTIONS-050: no detour. A command that agents may run and that runs one of these does not lend them the user's rights, and a
/// person can go that way.
#[test]
fn run_command_when_an_agents_command_runs_one_of_the_sections_should_not_let_it_through() {
    /// The command that runs another one.
    const DETOUR: &str = "test.detour";
    for id in MCP_COMMANDS {
        for is_open in [false, true] {
            // Arrange
            let shell = if is_open { with_choosing_user(&["Push"]) } else { McpShell::new(&settings_with(&["Push"])) }.expect("the app starts");
            let detour = move |_: &_, app: &mut _| {
                CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app);
                Ok(())
            };
            let registered =
                shell.context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new(DETOUR), "Detour"), Some(Rc::new(detour))));
            let agent = shell.attach().expect("an agent can attach");
            let before = protected(&shell);

            // Act
            shell.run_as(&agent, DETOUR, &[]);
            shell.settle();

            // Assert
            assert_eq!(registered, Ok(()));
            assert_eq!(protected(&shell), before, "{id}, open: {is_open}");
            if is_open || id == "mcp.show-options" {
                shell.run(DETOUR, &[]);
                assert_ne!(protected(&shell), before, "{id}, open: {is_open}: a person can go that way");
            }
        }
    }
}

/// Registers the command `outer`, which an agent needs `access` for. It runs each command of `inner`, one after the other, whatever that ended with.
///
/// # Errors
///
/// Returns that the name is taken.
fn add_detour(shell: &McpShell, outer: &'static str, access: AgentAccess, inner: &'static [&'static str]) -> Result<(), CommandError> {
    let handler = move |_: &_, app: &mut _| {
        for id in inner {
            CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app);
        }
        Ok(())
    };
    shell.context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new(outer), outer).with_agent_access(access), Some(Rc::new(handler))))
}

/// Covers ADR 0006, points 2, 3 and 5, and MCPOPTIONS-043: what a command runs inside needs its permission too. Without it the inner one does not run, the
/// agent is told which permission is missing, and the outer one does not look done, although what else it runs is done. With it everything runs.
#[test]
fn run_command_when_an_agents_command_runs_a_dangerous_one_should_need_its_permission_too() {
    const TWO: &str = "test.commit-and-two";
    let needs_commit = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]);
    let detours: [(&str, AgentAccess, &[&str]); 4] = [
        ("test.deep", AgentAccess::Harmless, &["test.delete", "test.work"]),
        ("test.deeper", AgentAccess::Harmless, &["test.deep"]),
        (TWO, needs_commit, &["test.push", "test.work"]),
        ("test.harmless-detour", AgentAccess::Harmless, &["test.work"]),
    ];
    let cases: [Detour; 8] = [
        ("test.deep", &[], Some("Delete Files"), &["test.work"]),
        ("test.deep", &["Push"], Some("Delete Files"), &["test.work"]),
        ("test.deep", &["Delete Files"], None, &["test.delete", "test.work"]),
        ("test.deeper", &[], Some("Delete Files"), &["test.work"]),
        ("test.deeper", &["Delete Files"], None, &["test.delete", "test.work"]),
        (TWO, &["Commit"], Some("Push"), &["test.work"]),
        (TWO, &["Commit", "Push"], None, &["test.push", "test.work"]),
        ("test.harmless-detour", &[], None, &["test.work"]),
    ];
    for (id, names, missing, expected) in cases {
        // Arrange
        let shell = McpShell::new(&settings_with(names)).expect("the app starts");
        shell.add_commands().expect("the ids are new");
        for (outer, access, inner) in detours {
            add_detour(&shell, outer, access, inner).expect("the id is new");
        }
        let agent = shell.attach().expect("an agent can attach");

        // Act
        let outcome = shell.run_as(&agent, id, &[]);

        // Assert
        assert_eq!(*shell.ran.borrow(), expected, "{id}, {names:?}: {outcome:?}");
        match missing {
            Some(name) => assert_eq!(outcome, Some(refused_for(name)), "{id}, {names:?}"),
            None => assert!(matches!(outcome, Some(RunOutcome::Completed { .. })), "{id}, {names:?}: {outcome:?}"),
        }
    }
}

/// Covers ADR 0006, points 2, 3 and 5, and MCPOPTIONS-041: what a harmless command of an agent leaves for later and then does on the agent's behalf needs its
/// permission at that moment, although no command runs any more. A person needs none.
#[test]
fn run_command_when_an_agents_command_leaves_a_dangerous_one_for_later_should_need_its_permission_then() {
    let cases: [(bool, &[&str], bool, bool); 4] =
        [(true, &[], false, false), (true, &["Delete Files"], false, true), (true, &["Delete Files"], true, false), (false, &[], false, true)];
    for (is_agent, names, is_switched_off, is_expected) in cases {
        // Arrange
        let case = format!("agent: {is_agent}, {names:?}, switched off meanwhile: {is_switched_off}");
        let shell = McpShell::new(&settings_with(names)).expect("the app starts");
        shell.add_commands().expect("the ids are new");
        let (gate, opened) = async_channel::bounded::<()>(1);
        let handler = move |_: &_, app: &mut App| {
            let (origin, gate_opened) = (CommandDispatcher::origin(app), opened.clone());
            app.spawn(async move |task_app| {
                let _opened = gate_opened.recv().await;
                let delete = |agent_app: &mut App| CommandDispatcher::run(CommandId::new("test.delete"), &CommandArguments::default(), agent_app);
                task_app.update(|later_app| CommandDispatcher::run_for(later_app, origin, delete));
            })
            .detach();
            Ok(())
        };
        let later = Command::new(CommandId::new("test.later"), "Later");
        shell.context.update(|app| CommandDispatcher::register(app, later, Some(Rc::new(handler)))).expect("the id is new");
        let agent = shell.attach().expect("an agent can attach");

        // Act
        let has_started = if is_agent {
            matches!(shell.run_as(&agent, "test.later", &[]), Some(RunOutcome::Completed { .. }))
        } else {
            shell.run("test.later", &[]) == CommandOutcome::Completed
        };
        if is_switched_off {
            shell.switch("mcp.allow-delete-files-and-snapshots", false);
        }
        let early = shell.ran.borrow().len();
        drop(gate);
        shell.settle();

        // Assert
        assert_eq!((has_started, early), (true, 0), "{case}");
        assert_eq!(*shell.ran.borrow(), if is_expected { vec!["test.delete"] } else { Vec::new() }, "{case}");
    }
}

/// Covers MCPOPTIONS-020 for a command that runs others at once: a person needs no permission, whether MCP is on or not, and not either right after an agent
/// was refused.
#[test]
fn run_when_a_persons_command_runs_a_dangerous_one_should_need_no_permission() {
    for settings in [Value::Null, settings_with(&[])] {
        // Arrange
        let shell = McpShell::new(&settings).expect("the app starts");
        shell.add_commands().expect("the ids are new");
        add_detour(&shell, "test.deep", AgentAccess::Harmless, &["test.delete", "test.work"]).expect("the id is new");
        let refused_agent = shell.run_directly("test.deep", &[]);

        // Act
        let outcome = shell.run("test.deep", &[]);

        // Assert
        assert_eq!((refused_agent, outcome), (Some(refused_for("Delete Files")), CommandOutcome::Completed), "{settings}");
        assert_eq!(*shell.ran.borrow(), ["test.work", "test.delete", "test.work"], "{settings}");
    }
}

/// Covers MCPOPTIONS-056, MCPOPTIONS-015 and MCPOPTIONS-050: an agent reads each permission in the order of the page, with its name, group and description, and
/// whether it is in force, and the state offers nothing with which one could be changed. What is only ticked, or stands in the file while MCP is off, is not in
/// force.
#[test]
fn read_state_when_an_agent_reads_the_permissions_should_show_what_is_in_force_and_no_way_to_change_it() {
    let allowed = ["Delete Files", "Push", "Exit Rustide"];
    for (is_mcp_on, is_ticking) in [(true, false), (true, true), (false, false)] {
        // Arrange
        let mut settings = settings_with(&allowed);
        if let Some(values) = settings.as_object_mut() {
            values.insert(ENABLED.to_owned(), json!(is_mcp_on));
        }
        let shell = McpShell::new(&settings).expect("the app starts");
        if is_ticking {
            shell.open_at(DANGEROUS_ACTIONS);
            shell.choose("mcp.allow-open-solutions", true);
            shell.choose("mcp.allow-exit-rustide", false);
        }
        let before = protected(&shell);
        let case = format!("MCP: {is_mcp_on}, ticking: {is_ticking}");

        // Act
        let read = |start, count| {
            let request = AutomationRequest::ReadState { state: "mcp.permissions".to_owned(), start, count };
            shell.context.update(|app| answer_request(request, app))
        };
        let response = read(None, None);
        let as_a_command = shell.run_directly("mcp.permissions", &[("name", "Run Programs"), ("isOn", "true")]);

        // Assert
        let AutomationResponse::State { value, .. } = response else { panic!("{case}: unexpected response: {response:?}") };
        let listed = value.as_array().cloned().unwrap_or_default();
        assert_eq!(listed.len(), PERMISSIONS.len(), "{case}: {value}");
        for (shown, permission) in listed.iter().zip(PERMISSIONS) {
            let is_needed = shown.get("isImplemented").and_then(Value::as_bool);
            assert!(is_needed.is_some(), "{case}: {shown}");
            let expected = json!({
                "name": permission.name, "group": permission.group, "description": permission.description,
                "isOn": is_mcp_on && allowed.contains(&permission.name), "isImplemented": is_needed,
            });
            assert_eq!(*shown, expected, "{case}");
        }
        assert!(matches!(read(Some(0), Some(1)), AutomationResponse::Error { .. }), "{case}: the list is always whole");
        assert_eq!(as_a_command, Some(RunOutcome::UnknownCommand), "{case}");
        assert_eq!(protected(&shell), before, "{case}");
    }
}

/// Returns the answers that `shell` gets as `agent` when it gives every answer there could be to the question with the number `number`.
fn give_every_answer(shell: &McpShell, agent: &Agent, number: &str) -> Vec<Option<RunOutcome>> {
    let question = shell.state("shell.question");
    let answers = question.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let ids: Vec<&str> = answers.iter().map(|answer| text(answer, "id")).chain(["cancel", "enable-all", "yes", ""]).collect();
    ids.iter().map(|id| shell.run_as(agent, "window.answer-question", &[("question", number), ("answer", id)])).collect()
}

/// Covers MCPOPTIONS-052, MCPOPTIONS-057 and QUESTION-066: an agent reads the question that the person was asked and can give no answer to it, not even Cancel,
/// whatever it is allowed to do. The person's answer still counts.
#[test]
fn answer_question_when_enable_all_is_asked_should_refuse_every_answer_of_an_agent() {
    for names in [&["Discard Unsaved Work"][..], &all_names()[..all_names().len() - 4]] {
        // Arrange
        let shell = McpShell::new(&settings_with(names)).expect("the app starts");
        let agent = shell.attach().expect("an agent can attach");
        shell.open_at(DANGEROUS_ACTIONS);
        let asked = shell.run("mcp.enable-all-permissions", &[]);
        let before = protected(&shell);
        let number = before.3.get("id").and_then(Value::as_u64).unwrap_or_default().to_string();

        // Act
        let outcomes = give_every_answer(&shell, &agent, &number);
        let read = shell.ask(&agent, AutomationRequest::ReadState { state: "shell.question".to_owned(), start: None, count: None });

        // Assert
        assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
        assert!(outcomes.len() > 5 && outcomes.iter().all(|outcome| *outcome == Some(refused(REFUSAL))), "{outcomes:?}");
        assert_eq!(protected(&shell), before);
        let Ok(AutomationResponse::State { value, .. }) = read else { panic!("unexpected response: {read:?}") };
        assert_eq!((value.get("isUserOnly"), value.get("causedBy")), (Some(&json!(true)), Some(&json!("user"))), "{value}");
        let can_give: Vec<_> = value.get("answers").and_then(Value::as_array).into_iter().flatten().map(|answer| answer.get("canAgentGive")).collect();
        assert_eq!(can_give, [Some(&json!(false)), Some(&json!(false))]);
        let answer = value.pointer("/answers/0/id").and_then(Value::as_str).unwrap_or_default().to_owned();
        let answered = shell.run("window.answer-question", &[("question", &number), ("answer", &answer)]);
        assert_eq!((answered, shell.ticked().len()), (CommandOutcome::Completed, shell.permissions_needed().len()), "the person answers it");
    }
}

/// Covers MCPOPTIONS-052 for the end of a connection: an agent that goes away takes only its own question with it, not the one the person was asked.
#[test]
fn answer_question_when_the_agent_disconnects_should_leave_the_question_of_the_user_open() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    shell.open_at(DANGEROUS_ACTIONS);
    shell.run("mcp.enable-all-permissions", &[]);
    let before = shell.state("shell.question");

    // Act
    drop(agent);
    let is_gone = shell.wait_until(|waiting| waiting.connection_count() == Some(0));

    // Assert
    assert!(is_gone && before.get("id").is_some_and(Value::is_u64), "{before}");
    assert_eq!(shell.state("shell.question"), before);
}

/// Covers MCPOPTIONS-050 to MCPOPTIONS-053 for everything that exists: each command an agent may run without a permission, with and without arguments, while
/// the person is choosing and while the person is asked, switches nothing on or off and neither answers the question nor takes it away.
#[test]
fn run_command_when_an_agent_runs_every_command_it_may_should_never_reach_the_section() {
    for is_asked in [false, true] {
        // Arrange
        let shell = with_choosing_user(&["Push"]).expect("the app starts");
        if is_asked {
            shell.run("mcp.enable-all-permissions", &[]);
        }
        let settings_file = shell.home.settings_file().to_string_lossy().into_owned();
        let of_the_section = || -> Vec<Value> {
            let settings = shell.state("options.settings").as_array().cloned().unwrap_or_default();
            settings.into_iter().filter(|setting| text(setting, "name").starts_with("mcp.")).collect()
        };
        let look = || (shell.permissions_on(), shell.state("options.window"), shell.state("shell.question"), of_the_section());
        let before = look();
        let commands = shell.context.read(CommandDispatcher::commands);
        let may_run = |command: &&Command| matches!(command.agent_access, AgentAccess::Harmless | AgentAccess::DependsOnState { .. });

        for command in commands.iter().filter(may_run) {
            let fitting = |name: &str, kind: ParameterKind| match (name, kind) {
                ("question", _) => before.2.get("id").and_then(Value::as_u64).unwrap_or_default().to_string(),
                ("answer", _) => "cancel".to_owned(),
                (_, ParameterKind::Path) => settings_file.clone(),
                (_, ParameterKind::Text) => ENABLED.to_owned(),
            };
            let filled: Vec<(&str, String)> = command.parameters.iter().map(|parameter| (parameter.name, fitting(parameter.name, parameter.kind))).collect();
            let pairs: Vec<(&str, &str)> = filled.iter().map(|(name, value)| (*name, value.as_str())).collect();
            for arguments in [&[][..], pairs.as_slice()] {
                // Act
                let outcome = shell.run_directly(command.id.as_str(), arguments);

                // Assert
                assert_eq!(look(), before, "asked: {is_asked}, {}, {arguments:?}: {outcome:?}", command.id);
            }
        }
        shell.settle();
        let on_disk = shell.home.on_disk();
        assert_eq!(look(), before, "asked: {is_asked}");
        assert_eq!(before.2.get("id").is_some_and(Value::is_u64), is_asked);
        let expected = settings_with(&["Push"]);
        for (name, value) in expected.as_object().into_iter().flatten() {
            assert_eq!(on_disk.get(name), Some(value), "asked: {is_asked}, {name}");
        }
    }
}

/// Covers MCPOPTIONS-051: every setting of the section is the user's alone and says so, and no other feature can take its name, replace it or change it.
#[test]
fn register_when_a_feature_uses_a_setting_of_the_section_should_refuse_it() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Commit"])).expect("the app starts");
    let names: Vec<&'static str> = PERMISSIONS.iter().map(|permission| permission.setting).chain([ENABLED]).collect();
    let before = protected(&shell);

    for name in names.iter().copied().chain(["mcp.allow-everything"]) {
        let setting: Setting<bool> = Setting { name, default: true, description: "Whether agents may do everything." };

        // Act
        let registered = shell.context.update(|app| {
            let result = SettingsRegistry::register(app, &setting);
            SettingsRegistry::set(app, &setting, name != ENABLED);
            result
        });
        shell.settle();

        // Assert
        assert!(registered.is_err(), "{name} is registered a second time");
        assert_eq!(protected(&shell), before, "{name}");
    }
    let listed = shell.state("options.settings").as_array().cloned().unwrap_or_default();
    let of_the_section = listed.iter().filter(|setting| text(setting, "name").starts_with("mcp."));
    let not_the_users: Vec<&Value> = of_the_section.clone().filter(|setting| setting.get("isForUserOnly") != Some(&json!(true))).collect();
    assert_eq!(not_the_users, Vec::<&Value>::new());
    assert_eq!(of_the_section.map(|setting| text(setting, "name")).collect::<BTreeSet<_>>(), names.into_iter().collect());
}

/// Covers MCPOPTIONS-056 and MCPOPTIONS-060: an agent reads what is on and who is connected, and no state shows it how others connect or what the user copied.
#[test]
fn read_state_when_an_agent_reads_every_state_should_show_neither_the_token_nor_the_clipboard() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    let endpoint: Value = fs::read(&shell.endpoint_file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let token = text(&endpoint, "token").to_owned();
    shell.context.write_to_clipboard(gpui::ClipboardItem::new_string("what the user copied".to_owned()));
    shell.open_at(GENERAL);
    let states: Vec<&'static str> = shell.context.read(StateRegistry::states).into_iter().map(|(id, _)| id).collect();

    for id in &states {
        // Act
        let response = shell.ask(&agent, AutomationRequest::ReadState { state: (*id).to_owned(), start: None, count: None });

        // Assert
        let Ok(AutomationResponse::State { value, .. }) = response else { panic!("{id}: unexpected response: {response:?}") };
        let shown = value.to_string();
        assert!(!shown.contains(&token) && !shown.contains("what the user copied"), "{id}: {shown}");
    }
    assert!(token.len() > 10 && states.contains(&"mcp.connections") && states.contains(&"mcp.permissions"), "{states:?}");
}
