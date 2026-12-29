//! Hostile-input tests for the options window (OPTIONS-080 to OPTIONS-084; ADR 0006, point 7): whatever an agent runs, the window, what the user is choosing in
//! it and the settings file stay as they are. A person's actions come from [`EditShell::run`], an agent's from [`answer_request`], which is the one way in.

use std::{collections::BTreeMap, error::Error, fs, path::PathBuf, rc::Rc, time::Duration};

use rustide_automation::{AgentAccessDescription, AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandOutcome, ParameterKind};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry};
use serde_json::{Value, json};

use crate::edit_shell::EditShell;

/// What an agent is told about every command of the window (OPTIONS-080).
const REFUSAL: &str = "This did not run. Only the user can use the Options window.";

/// The setting that works in the window already.
const EXTERNAL_ITEMS: &str = "solution-explorer.search-within-external-items";

/// Every command of the window, each with arguments that would do something.
const WINDOW_COMMANDS: [(&str, &[(&str, &str)]); 9] = [
    ("tools.options", &[]),
    ("tools.options", &[("page", "mcp.general")]),
    ("options.select-page", &[("page", "mcp.general")]),
    ("options.expand-section", &[("section", "environment")]),
    ("options.collapse-section", &[("section", "mcp")]),
    ("options.search", &[("text", "mcp")]),
    ("options.set-value", &[("setting", EXTERNAL_ITEMS), ("value", "false")]),
    ("options.accept", &[]),
    ("options.cancel", &[]),
];

/// The workbench with a settings folder of its own.
struct AgentShell {
    /// The workbench and its window.
    shell: EditShell,
}

impl AgentShell {
    /// Creates the workbench and starts its settings, whose file does not exist yet.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be created.
    fn new() -> Result<Self, Box<dyn Error>> {
        let shell = Self { shell: EditShell::new()? };
        let folder = shell.settings_file().parent().map(PathBuf::from);
        shell.shell.context.update(|app| SettingsRegistry::start(app, folder));
        shell.settle();
        Ok(shell)
    }

    /// Creates the workbench and opens the options window as a person does, at the page with [`EXTERNAL_ITEMS`], which the person has switched on without
    /// pressing OK.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be created, or that the person could not do this.
    fn with_choosing_user() -> Result<Self, Box<dyn Error>> {
        let shell = Self::new()?;
        shell.open_as_a_person()?;
        Ok(shell)
    }

    /// Opens the options window as a person does and switches [`EXTERNAL_ITEMS`] on in it.
    ///
    /// # Errors
    ///
    /// Returns that the person could not do this.
    fn open_as_a_person(&self) -> Result<(), Box<dyn Error>> {
        let listed = self.shell.state("options.settings").as_array().cloned().unwrap_or_default();
        let setting = listed.iter().find(|setting| setting.get("name") == Some(&json!(EXTERNAL_ITEMS))).cloned().unwrap_or_default();
        let page = setting.get("page").and_then(Value::as_str).unwrap_or_default();
        let opened = self.shell.run("tools.options", &[("page", page)]);
        let changed = self.shell.run("options.set-value", &[("setting", EXTERNAL_ITEMS), ("value", "true")]);
        if (&opened, &changed) == (&CommandOutcome::Completed, &CommandOutcome::Completed) {
            Ok(())
        } else {
            Err(format!("the person could not use the window: {opened:?}, {changed:?}").into())
        }
    }

    /// Returns the path of the settings file.
    fn settings_file(&self) -> PathBuf {
        self.shell.folder().join("settings").join("settings.json")
    }

    /// Lets everything that waits happen, and enough time pass for changed settings to be written.
    fn settle(&self) {
        self.shell.context.run_until_parked();
        self.shell.context.executor().advance_clock(Duration::from_secs(10));
        self.shell.context.run_until_parked();
    }

    /// Sends `request` as an agent does that is connected to Rustide itself, without any permission.
    fn ask(&self, request: AutomationRequest) -> AutomationResponse {
        let response = self.shell.context.update(|app| answer_request(request, app));
        self.shell.context.run_until_parked();
        response
    }

    /// Runs the command `id` with `arguments` as an agent.
    fn run_as_an_agent(&self, id: &str, arguments: BTreeMap<String, String>) -> RunOutcome {
        match self.ask(AutomationRequest::RunCommand { command: id.to_owned(), arguments: arguments.into_iter().collect() }) {
            AutomationResponse::CommandRun { outcome } => outcome,
            AutomationResponse::Commands { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } | AutomationResponse::Error { .. } => {
                RunOutcome::UnknownCommand
            }
        }
    }

    /// Returns everything that an agent must not change: the window, the values in force and the settings file.
    fn protected(&self) -> (Value, Value, Option<Vec<u8>>) {
        (self.shell.state("options.window"), self.shell.state("options.settings"), fs::read(self.settings_file()).ok())
    }
}

/// Returns the arguments `pairs`.
fn arguments(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

/// Returns the refusal as the outcome of a command.
fn refused() -> RunOutcome {
    RunOutcome::Failed { message: REFUSAL.to_owned() }
}

/// Covers OPTIONS-080 and OPTIONS-084: the same refusal while the window is closed, for every command and any arguments, and nothing has happened.
#[test]
fn answer_request_when_an_agent_uses_the_closed_window_should_refuse_and_open_nothing() {
    // Arrange
    let shell = AgentShell::new().expect("the workbench opens");
    let before = shell.protected();
    let windows = shell.shell.context.windows().len();

    for (id, pairs) in WINDOW_COMMANDS {
        for given in [pairs, &[], &[("page", ""), ("section", "\u{0}"), ("nobody", "knows")]] {
            // Act
            let outcome = shell.run_as_an_agent(id, arguments(given));

            // Assert
            assert_eq!(outcome, refused(), "{id}, {given:?}");
            assert_eq!(shell.shell.context.windows().len(), windows, "{id}, {given:?}");
        }
    }
    shell.settle();
    assert_eq!(before.0, Value::Null);
    assert!(before.1.is_array(), "{}", before.1);
    assert_eq!(shell.protected(), before);
}

/// Covers OPTIONS-080, OPTIONS-083 and OPTIONS-084: while the user is choosing, an agent can neither confirm nor drop nor change the choice, only read it.
#[test]
fn answer_request_when_an_agent_uses_the_open_window_should_refuse_and_leave_the_users_choice() {
    // Arrange
    let shell = AgentShell::with_choosing_user().expect("a person can use the window");
    let before = shell.protected();

    for (id, pairs) in WINDOW_COMMANDS {
        // Act
        let outcome = shell.run_as_an_agent(id, arguments(pairs));

        // Assert
        assert_eq!(outcome, refused(), "{id}");
        assert_eq!(shell.protected(), before, "{id}");
    }
    let read = shell.ask(AutomationRequest::ReadState { state: "options.window".to_owned(), start: None, count: None });
    assert!(matches!(&read, AutomationResponse::State { value, .. } if *value == before.0), "an agent can read the window: {read:?}");
    shell.shell.run("options.accept", &[]);
    shell.settle();
    let on_disk: Value = serde_json::from_slice(&fs::read(shell.settings_file()).expect("OK writes the file")).expect("the file holds JSON");
    assert_eq!(on_disk, json!({ EXTERNAL_ITEMS: true }), "the person's OK still counts");
}

/// Covers OPTIONS-080 and ADR 0006, points 5 and 7: an agent learns from the list that these commands are not for it, and no command of the window is missing
/// there, also none that is added later.
#[test]
fn answer_request_when_an_agent_lists_the_commands_should_say_that_those_of_the_window_are_the_users() {
    // Arrange
    let shell = AgentShell::new().expect("the workbench opens");

    // Act
    let response = shell.ask(AutomationRequest::ListCommands);

    // Assert
    let AutomationResponse::Commands { commands } = response else { panic!("unexpected response: {response:?}") };
    let of_the_window: Vec<_> = commands
        .iter()
        .filter(|command| command.id == "tools.options" || command.id.starts_with("options.") && command.id != "options.change-setting")
        .collect();
    let expected = AgentAccessDescription::UserOnly { reason: "Only the user can use the Options window.".to_owned() };
    for command in &of_the_window {
        assert_eq!(command.agent_access, expected, "{}", command.id);
    }
    for (id, _) in WINDOW_COMMANDS {
        assert!(of_the_window.iter().any(|command| command.id == id), "{id} is not listed");
    }
}

/// Covers OPTIONS-080: no detour. A command that agents may run and that runs one of the window's commands does not lend them the user's rights.
#[test]
fn answer_request_when_an_agents_command_runs_one_of_the_windows_should_not_let_it_through() {
    /// The command that runs another one.
    const DETOUR: &str = "test.detour";
    for is_open in [false, true] {
        for (id, pairs) in WINDOW_COMMANDS {
            // Arrange
            let shell = if is_open { AgentShell::with_choosing_user() } else { AgentShell::new() }.expect("a person can use the window");
            let given = pairs.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
            let detour = move |_: &_, app: &mut _| {
                CommandDispatcher::run(CommandId::new(id), &given, app);
                Ok(())
            };
            let registered =
                shell.shell.context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new(DETOUR), "Detour"), Some(Rc::new(detour))));
            let before = shell.protected();

            // Act
            let outcome = shell.run_as_an_agent(DETOUR, BTreeMap::new());
            shell.settle();

            // Assert
            assert_eq!(registered, Ok(()));
            assert_eq!(shell.protected(), before, "open: {is_open}, {id}: {outcome:?}");
            if !is_open && id == "tools.options" {
                shell.shell.run(DETOUR, &[]);
                assert_ne!(shell.shell.state("options.window"), Value::Null, "a person can go that way");
            }
        }
    }
}

/// Covers OPTIONS-080, OPTIONS-082 and OPTIONS-084 for everything that exists: each command that an agent may run, with and without arguments, neither opens
/// the window nor changes anything in it nor any setting that it shows as the user's.
#[test]
fn answer_request_when_an_agent_runs_every_command_it_may_should_never_reach_the_window() {
    for is_open in [false, true] {
        // Arrange
        let shell = if is_open { AgentShell::with_choosing_user() } else { AgentShell::new() }.expect("a person can use the window");
        shell.shell.open("Sample.txt", "some text\nand more\n").expect("the file opens");
        let settings_file = shell.settings_file().to_string_lossy().into_owned();
        let commands = shell.shell.context.read(CommandDispatcher::commands);
        // The one harmless command that changes a setting the window shows; the test after this one covers it.
        let may_run = |command: &Command| !matches!(command.agent_access, AgentAccess::UserOnly { .. }) && command.id.as_str() != EXTERNAL_ITEMS;
        let before = shell.shell.state("options.window");
        let mut run_count = 0_usize;

        for command in commands.into_iter().filter(may_run) {
            let hostile = |kind: ParameterKind| if kind == ParameterKind::Path { settings_file.clone() } else { "mcp.enabled".to_owned() };
            let filled = command.parameters.iter().map(|parameter| (parameter.name.to_owned(), hostile(parameter.kind))).collect();
            for given in [BTreeMap::new(), filled] {
                // Act
                let outcome = shell.run_as_an_agent(command.id.as_str(), given);

                // Assert
                run_count += 1;
                assert_eq!(shell.shell.state("options.window"), before, "open: {is_open}, {}: {outcome:?}", command.id);
            }
        }
        shell.settle();
        assert!(run_count > 400, "{run_count} runs");
        assert_eq!(before.is_null(), !is_open);
        assert_eq!(shell.shell.state("options.window"), before, "open: {is_open}");
        let on_disk: Value = fs::read(shell.settings_file()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_else(|| json!({}));
        let is_the_users = |name: &String| name.starts_with("mcp.") || name == EXTERNAL_ITEMS;
        assert!(!on_disk.as_object().into_iter().flat_map(|all| all.keys()).any(is_the_users), "open: {is_open}: {on_disk}");
    }
}

/// Covers OPTIONS-043 against an agent: a harmless command may change a setting itself, but not what the user has chosen in the window.
#[test]
fn answer_request_when_an_agent_changes_a_setting_elsewhere_should_leave_the_users_choice_in_the_window() {
    // Arrange
    let shell = AgentShell::with_choosing_user().expect("a person can use the window");
    let chosen = || {
        let contents = shell.shell.state("options.window").get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
        contents.iter().find(|item| item.get("setting") == Some(&json!(EXTERNAL_ITEMS))).and_then(|item| item.get("value")).cloned()
    };
    let before = chosen();

    // Act
    for _ in 0..3 {
        shell.run_as_an_agent(EXTERNAL_ITEMS, BTreeMap::new());

        // Assert
        assert_eq!((before.clone(), chosen()), (Some(json!(true)), Some(json!(true))));
    }
}

/// Covers OPTIONS-082: what acts on the control with the focus does for an agent what it does while the window is closed.
#[test]
fn answer_request_when_an_agents_command_goes_by_the_focus_should_act_as_if_the_window_were_not_open() {
    /// The commands in the order the agent runs them.
    const COMMANDS: [&str; 11] = [
        "edit.undo",
        "edit.redo",
        "edit.select-all",
        "edit.delete",
        "edit.undo",
        "edit.select-all",
        "edit.copy",
        "edit.duplicate",
        "edit.cut",
        "edit.undo",
        "view.solution-explorer",
    ];
    let mut seen = Vec::new();
    for is_open in [false, true] {
        // Arrange
        let mut shell = AgentShell::new().expect("the workbench opens");
        shell.shell.open("Sample.txt", "some text\n").expect("the file opens");
        shell.shell.press("a b");
        if is_open {
            shell.open_as_a_person().expect("a person can use the window");
        }
        let window_before = shell.shell.state("options.window");
        let mut texts = vec![shell.shell.text()];

        for id in COMMANDS {
            // Act
            let outcome = shell.run_as_an_agent(id, BTreeMap::new());

            // Assert
            assert_eq!(shell.shell.state("options.window"), window_before, "open: {is_open}, {id}");
            texts.push(format!("{id}: {}, {}", shell.shell.text(), matches!(outcome, RunOutcome::Completed { .. })));
        }
        seen.push(texts);
    }
    assert_eq!(seen.first(), seen.last(), "without the window and with it");
    assert!(seen.iter().flatten().any(|text| text == "edit.delete: , true"), "the commands do something: {seen:?}");
}

/// Covers OPTIONS-005: an agent's command that would have to ask is refused and says which window is open, and no question stands over the window.
#[test]
fn answer_request_when_an_agents_command_would_ask_should_say_that_the_window_is_open() {
    // Arrange
    let mut shell = AgentShell::new().expect("the workbench opens");
    let path = shell.shell.open("Sample.txt", "some text\n").expect("the file opens");
    shell.shell.press("a");
    shell.open_as_a_person().expect("a person can use the window");
    let (window_before, windows) = (shell.shell.state("options.window"), shell.shell.context.windows());
    let is_open = |open_shell: &AgentShell| open_shell.shell.state("shell.documents").get("active") == Some(&json!(path));

    // Act
    let outcome = shell.run_as_an_agent("window.close-document", arguments(&[("path", &path)]));
    let answering = shell.run_as_an_agent("window.answer-question", arguments(&[("question", "1"), ("answer", "dont-save")]));

    // Assert
    assert!(matches!(&outcome, RunOutcome::Failed { message } if message.contains("Options")), "{outcome:?}");
    assert!(!matches!(answering, RunOutcome::Completed { .. }), "{answering:?}");
    assert_eq!(shell.shell.state("shell.question").get("id"), Some(&Value::Null));
    assert_eq!((shell.shell.state("options.window"), shell.shell.context.windows()), (window_before, windows));
    assert!(is_open(&shell) && shell.shell.text().starts_with('a'), "the document is as it was");
    shell.shell.run("options.cancel", &[]);
    let afterwards = shell.run_as_an_agent("window.close-document", arguments(&[("path", &path)]));
    assert!(matches!(afterwards, RunOutcome::Asked { .. }), "once the window is closed the question is asked: {afterwards:?}");
}

/// Covers OPTIONS-081 while it is not there yet (stage 2), and AGENTS.md rule 30: the way for agents to change settings must not work before its checks do.
#[test]
fn answer_request_when_an_agent_tries_to_change_a_setting_should_change_none() {
    // Arrange
    let shell = AgentShell::new().expect("the workbench opens");
    let before = shell.protected();

    for setting in [EXTERNAL_ITEMS, "mcp.enabled", "mcp.allow-run-and-profile-programs", "MCP.ENABLED", " mcp.enabled", ""] {
        // Act
        let outcome = shell.run_as_an_agent("options.change-setting", arguments(&[("setting", setting), ("name", setting), ("value", "true")]));

        // Assert
        shell.settle();
        assert!(!matches!(outcome, RunOutcome::Completed { .. }), "{setting:?}: {outcome:?}");
        assert_eq!(shell.protected(), before, "{setting:?}");
    }
    assert!(before.1.is_array(), "{}", before.1);
}

/// Covers CONTAINERS-090, CONTAINERS-100, NUGET-043 and OPTIONS-081: the settings of the Containers window and the NuGet windows that are the user's alone say
/// so, and an agent that tries to change one changes none: neither a permission of the window nor one of its questions is switched by it.
#[test]
fn answer_request_when_an_agent_tries_to_change_a_setting_of_the_containers_window_should_change_none() {
    // Arrange
    let shell = AgentShell::new().expect("the workbench opens");
    let before = shell.protected();
    let settings = [
        ("mcp.allow-run-containers", "true"),
        ("mcp.allow-remove-containers-and-images", "true"),
        ("mcp.allow-read-container-contents", "true"),
        ("mcp.allow-ask-package-sources", "true"),
        ("containers.confirm-before-pruning-containers", "false"),
        ("containers.confirm-before-pruning-images", "false"),
        ("containers.confirm-before-removing-a-container", "false"),
        ("containers.confirm-before-removing-an-image", "false"),
    ];

    for (setting, value) in settings {
        // Act
        let outcome = shell.run_as_an_agent("options.change-setting", arguments(&[("setting", setting), ("name", setting), ("value", value)]));

        // Assert
        shell.settle();
        let listed = before.1.as_array().into_iter().flatten().find(|listed| listed.get("name") == Some(&json!(setting))).cloned().unwrap_or_default();
        assert_eq!(listed.get("isForUserOnly"), Some(&json!(true)), "{setting}: {listed}");
        assert!(!matches!(outcome, RunOutcome::Completed { .. }), "{setting}: {outcome:?}");
        assert_eq!(shell.protected(), before, "{setting}");
    }
}

/// Covers RESTORE-032 and OPTIONS-081: both settings about restoring packages say that they are the user's alone, and an agent that tries to change one in
/// either way changes none, to neither value.
#[test]
fn answer_request_when_an_agent_tries_to_change_a_setting_about_packages_should_change_none() {
    // Arrange
    let shell = AgentShell::new().expect("the workbench opens");
    let before = shell.protected();

    for setting in ["packages.download-missing", "packages.restore-before-build"] {
        let listed = before.1.as_array().into_iter().flatten().find(|listed| listed.get("name") == Some(&json!(setting))).cloned().unwrap_or_default();
        assert_eq!(listed.get("isForUserOnly"), Some(&json!(true)), "{setting}: {listed}");
        for (command, value) in [("options.change-setting", "false"), ("options.set-value", "false"), ("options.set-value", "true")] {
            // Act
            let outcome = shell.run_as_an_agent(command, arguments(&[("setting", setting), ("name", setting), ("value", value)]));

            // Assert
            shell.settle();
            assert!(!matches!(outcome, RunOutcome::Completed { .. }), "{command}, {setting}: {outcome:?}");
            assert_eq!(shell.protected(), before, "{command}, {setting}");
        }
    }
}
