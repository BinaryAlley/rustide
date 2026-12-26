//! Behavior tests for the configuration boxes, the Configuration Manager and the start controls, read as automation reads them
//! (specs/build/configurations.md, specs/build/start-toolbar.md).

use std::{fmt::Write as _, fs};

use gpui::{Modifiers, MouseButton, point, px};
use rustide_build::BuildOptions;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, OPEN_SOLUTIONS};
use rustide_workspace::{RememberedConfigurationsFile, fixtures::FakeLanguageHost};
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    config_shell::{ConfigShell, PROJECT, SOLUTION},
};

/// Creates the standard shell with App and Lib.
fn standard_shell() -> ConfigShell {
    ConfigShell::new(SOLUTION, &[("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)], None)
}

/// What a test shell offers for reading state and running commands.
trait ShellState {
    /// Returns the state `id`.
    fn state_value(&self, id: &str) -> Value;
    /// Runs `id` with `arguments`.
    fn run_command(&self, id: &'static str, arguments: &CommandArguments) -> CommandOutcome;
}

impl ShellState for BuildShell {
    fn state_value(&self, id: &str) -> Value {
        self.state(id)
    }

    fn run_command(&self, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        self.run_with(id, arguments)
    }
}

impl ShellState for ConfigShell {
    fn state_value(&self, id: &str) -> Value {
        self.state(id)
    }

    fn run_command(&self, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        self.run_with(id, arguments)
    }
}

/// Returns the state `build.configurations`.
fn configurations(shell: &impl ShellState) -> Value {
    shell.state_value("build.configurations")
}

/// Returns the state `build.configuration-manager`.
fn manager(shell: &impl ShellState) -> Value {
    shell.state_value("build.configuration-manager")
}

/// Returns the main toolbar as the state `shell.toolbar` lists it.
fn toolbar(shell: &impl ShellState) -> Vec<Value> {
    shell.state_value("shell.toolbar").as_array().cloned().unwrap_or_default()
}

/// Returns the index of the toolbar entry of `command` and the entry.
fn toolbar_entry(shell: &impl ShellState, command: &str) -> Option<(usize, Value)> {
    toolbar(shell).into_iter().enumerate().find(|(_, entry)| entry.get("command") == Some(&json!(command)))
}

/// Runs `id` with the name-and-value argument pairs, as automation does.
fn run_with(shell: &impl ShellState, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    shell.run_command(id, &arguments)
}

/// Clears `field` of the state `build.configuration-manager`.
fn manager_field(shell: &impl ShellState, field: &str) -> Value {
    manager(shell).get(field).cloned().unwrap_or_default()
}

/// Covers BUILDCONFIG-001, BUILDCONFIG-002, BUILDCONFIG-007, STARTBAR-001, STARTBAR-002, STARTBAR-004, STARTBAR-005, STARTBAR-006 and STARTBAR-041: the
/// toolbar shows the two answer boxes after the undo and redo group, then the five start controls with their labels, tooltips and enablement. The startup
/// item, Start (DEBUGRUN-075) and Start Without Debugging work; the others are marked as not implemented. The solution of this shell has no project, so
/// there is no startup item, and Start and Start Without Debugging are disabled.
#[test]
fn debug_toolbar_when_solution_is_open_should_show_boxes_and_start_controls_in_order() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    // Act
    let entries = toolbar(&shell);

    // Assert
    let (configuration_index, configuration) = toolbar_entry(&shell, "build.set-configuration").expect("the configuration box is in the toolbar");
    assert_eq!(entries.get(configuration_index.wrapping_sub(1)).and_then(|entry| entry.get("kind")), Some(&json!("separator")));
    assert_eq!(configuration.get("kind"), Some(&json!("dropDownBox")));
    assert_eq!(configuration.get("label"), Some(&json!("Solution Configurations")));
    assert_eq!(configuration.get("text"), Some(&json!("Debug")));
    assert_eq!(configuration.get("tooltip"), Some(&json!("Solution Configurations")));
    assert_eq!(
        (configuration.get("isImplemented"), configuration.get("isEnabled"), configuration.get("isOpen")),
        (Some(&json!(true)), Some(&json!(true)), Some(&json!(false)))
    );
    let platform = entries.get(configuration_index.wrapping_add(1)).cloned().unwrap_or_default();
    assert_eq!(platform.get("command"), Some(&json!("build.set-platform")));
    assert_eq!(platform.get("label"), Some(&json!("Solution Platforms")));
    assert_eq!(platform.get("text"), Some(&json!("Any CPU")));
    assert_eq!(platform.get("tooltip"), Some(&json!("Solution Platforms")));
    let controls: Vec<Value> = entries.iter().skip(configuration_index.saturating_add(2)).take(5).cloned().collect();
    let expected = [
        ("debug.select-startup-item", "Startup Item", "Startup Item", true, true),
        ("debug.start", "Start", "Start (F5)", false, true),
        ("debug.start-without-debugging", "Start Without Debugging", "Start Without Debugging (Ctrl+F5)", false, true),
        ("debug.hot-reload", "Hot Reload", "Hot Reload (Alt+F10)", false, false),
        (
            "debug.refresh-linked-browsers",
            "Linked Browsers",
            "Linked Browsers - Disabled\nTurn Linked Browsers on, then open or refresh your project in a browser to connect.",
            true,
            false,
        ),
    ];
    for (index, (command, label, tooltip, is_enabled, is_implemented)) in expected.into_iter().enumerate() {
        let entry = controls.get(index).cloned().unwrap_or_default();
        assert_eq!(entry.get("command"), Some(&json!(command)), "control {command}");
        assert_eq!(entry.get("label"), Some(&json!(label)), "control {command}");
        assert_eq!(entry.get("tooltip"), Some(&json!(tooltip)), "control {command}");
        assert_eq!(entry.get("isImplemented"), Some(&json!(is_implemented)), "control {command}");
        assert_eq!(entry.get("isEnabled"), Some(&json!(is_enabled)), "control {command}");
    }
    assert_eq!(controls.first().and_then(|entry| entry.get("text")), Some(&json!("No Startup Item")));
    assert_eq!(entries.get(configuration_index.saturating_add(7)).and_then(|entry| entry.get("kind")), Some(&json!("separator")));
    for (command, permission) in
        [("debug.start", true), ("debug.start-without-debugging", true), ("debug.hot-reload", true), ("debug.refresh-linked-browsers", true)]
    {
        let registered = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(command)));
        assert!(
            registered.is_some_and(|registered| matches!(registered.agent_access, rustide_commands::AgentAccess::NeedsPermissions(_))),
            "{command} needs Run Programs"
        );
        assert!(permission);
    }
}

/// Covers BUILDCONFIG-020, BUILDCONFIG-060, STARTBAR-021 and DEBUGRUN-075: the state lists the solution's names in order, the default active pair, and the
/// rows of Start's list, of which Start works and the other runs a command that is not implemented yet.
#[test]
fn configurations_when_solution_is_open_should_list_names_active_pair_and_start_list_rows() {
    // Arrange
    let shell = standard_shell();

    // Act
    let state = configurations(&shell);
    let start = toolbar_entry(&shell, "debug.start").map_or_default(|(_, entry)| entry);

    // Assert
    assert_eq!(state.get("configurations"), Some(&json!(["Debug", "Release"])));
    assert_eq!(state.get("platforms"), Some(&json!(["Any CPU", "x64"])));
    assert_eq!(state.get("activeConfiguration"), Some(&json!("Debug")));
    assert_eq!(state.get("activePlatform"), Some(&json!("Any CPU")));
    assert_eq!(state.get("isEvaluating"), Some(&json!(false)));
    assert_eq!(
        (state.get("configurationListOpen"), state.get("platformListOpen"), state.get("hasUnsavedChanges")),
        (Some(&json!(false)), Some(&json!(false)), Some(&json!(false)))
    );
    let rows = start.pointer("/dropDown/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let commands: Vec<&str> = rows.iter().filter_map(|row| row.get("command").and_then(Value::as_str)).collect();
    assert_eq!(commands, ["debug.start", "solution-explorer.configure-startup-projects"]);
    assert_eq!(rows.first().and_then(|row| row.get("label")), Some(&json!("Start")));
    let implemented: Vec<Option<&Value>> = rows.iter().filter(|row| row.get("kind") != Some(&json!("separator"))).map(|row| row.get("isImplemented")).collect();
    assert_eq!(implemented, [Some(&json!(true)), Some(&json!(false))], "Start works, and the row below it is red until its command does: {rows:?}");
}

/// Covers BUILDCONFIG-021, BUILDCONFIG-022, BUILDCONFIG-060 and BUILDCONFIG-062: choosing a pair changes the active boxes at once, writes it to the
/// remembered pairs in Rustide's configuration folder, refuses unknown names and lists the known ones.
#[test]
fn set_configuration_and_platform_when_run_should_change_the_pair_and_remember_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let shell = ConfigShell::new(SOLUTION, &[("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)], Some(folder.path().to_path_buf()));

    // Act
    let configuration = shell.run_with("build.set-configuration", &CommandArguments::default().with("name", "Release"));
    let platform = shell.run_with("build.set-platform", &CommandArguments::default().with("name", "x64"));
    let unknown = shell.run_with("build.set-configuration", &CommandArguments::default().with("name", "Staging"));
    let state = configurations(&shell);
    let remembered = RememberedConfigurationsFile::new(folder.path());
    let is_written =
        shell.wait_until(|_| remembered.read().is_ok_and(|pairs| pairs.iter().any(|pair| pair.configuration == "Release" && pair.platform == "x64")));

    // Assert
    assert!(matches!(configuration, CommandOutcome::Completed), "{configuration:?}");
    assert!(matches!(platform, CommandOutcome::Completed), "{platform:?}");
    assert_eq!((state.get("activeConfiguration"), state.get("activePlatform")), (Some(&json!("Release")), Some(&json!("x64"))));
    let message = match unknown {
        CommandOutcome::Failed { message } => message,
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => {
            panic!("an unknown configuration must be refused: {other:?}")
        }
    };
    assert!(message.contains("Staging") && message.contains("Debug") && message.contains("Release"), "{message}");
    assert!(is_written, "the remembered pair is written in the background");
    let box_text = toolbar_entry(&shell, "build.set-platform").and_then(|(_, entry)| entry.get("text").cloned());
    assert_eq!(box_text, Some(json!("x64")), "the box shows the new value");
}

/// Covers BUILDCONFIG-022: opening the solution again in a new Rustide brings back the remembered pair, and a stale one falls back to the default.
#[test]
fn open_solution_when_a_pair_was_remembered_should_restore_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let projects = [("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)];
    let first = ConfigShell::with_folder(solution_folder.path(), SOLUTION, &projects, Some(folder.path().to_path_buf()));
    first.run_with("build.set-configuration", &CommandArguments::default().with("name", "Release"));
    first.run_with("build.set-platform", &CommandArguments::default().with("name", "x64"));
    let written = first.wait_until(|_| {
        RememberedConfigurationsFile::new(folder.path())
            .read()
            .is_ok_and(|pairs| pairs.iter().any(|pair| pair.configuration == "Release" && pair.platform == "x64"))
    });
    assert!(written, "the pair was written");
    drop(first);

    // Act
    let second = ConfigShell::with_folder(solution_folder.path(), SOLUTION, &projects, Some(folder.path().to_path_buf()));
    let restored = second.wait_until(|shell| {
        let state = configurations(shell);
        state.get("activeConfiguration") == Some(&json!("Release")) && state.get("activePlatform") == Some(&json!("x64"))
    });

    // Assert
    assert!(restored, "the remembered pair is active: {}", configurations(&second));
}

/// Covers BUILDCONFIG-004, BUILDCONFIG-005, BUILDCONFIG-006 and BUILDCONFIG-060: the list commands open and close the boxes' lists, and a build disables the
/// boxes and closes an open list (BUILD-031).
#[test]
fn list_commands_when_run_should_open_close_and_be_disabled_during_a_build() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    // Act
    let opened = (shell.run("build.platform-list"), {
        let state = configurations(&shell);
        (state.get("platformListOpen").cloned(), state.get("configurationListOpen").cloned())
    });
    let closed = (shell.run("build.close-platform-list"), configurations(&shell).get("platformListOpen").cloned());
    let toggled = (shell.run("build.configuration-list"), configurations(&shell).get("configurationListOpen").cloned());
    let toggled_off = (shell.run("build.configuration-list"), configurations(&shell).get("configurationListOpen").cloned());
    shell.run("build.configuration-list");
    let mut build = shell.start_build().expect("the build starts");
    let while_running = (
        shell.is_enabled("build.set-configuration"),
        shell.is_enabled("build.platform-list"),
        configurations(&shell).get("configurationListOpen").cloned(),
        shell.run_with("build.set-configuration", &CommandArguments::default().with("name", "Release")),
    );
    build.send_response(rustide_host_protocol::BuildOutcome::Cancelled, [0; 4]).expect("the host reads");
    shell.wait_for_end();
    let afterwards = shell.is_enabled("build.set-configuration");

    // Assert
    assert!(matches!(opened.0, CommandOutcome::Completed));
    assert_eq!(opened.1, (Some(json!(true)), Some(json!(false))));
    assert!(matches!(closed.0, CommandOutcome::Completed));
    assert_eq!(closed.1, Some(json!(false)));
    assert!(matches!(toggled.0, CommandOutcome::Completed));
    assert_eq!(toggled.1, Some(json!(true)));
    assert!(matches!(toggled_off.0, CommandOutcome::Completed));
    assert_eq!(toggled_off.1, Some(json!(false)));
    assert_eq!((while_running.0, while_running.1, while_running.2), (false, false, Some(json!(false))));
    assert!(matches!(while_running.3, CommandOutcome::Failed { .. }), "a change during a build is refused");
    assert!(afterwards);
}

/// Covers BUILDCONFIG-030, BUILDCONFIG-031, BUILDCONFIG-033, BUILDCONFIG-034, BUILDCONFIG-035, BUILDCONFIG-036 and BUILDCONFIG-061: the Configuration Manager
/// lists the projects in alphabetical order, selects one, changes its mapping and Build check for the active pair, sorts the grid and resizes columns.
#[test]
#[expect(clippy::too_many_lines, reason = "the test opens the manager and changes its rows, sort and widths in order")]
fn manager_commands_when_open_should_change_mappings_sort_and_resize_the_grid() {
    // Arrange
    let shell = standard_shell();
    let app = shell.path_of("App/App.csproj").to_string_lossy().into_owned();
    let lib = shell.path_of("Lib/Lib.csproj").to_string_lossy().into_owned();
    let opened = shell.run("build.configuration-manager");
    let initial = manager(&shell);

    // Act
    let selected = run_with(&shell, "build.manager-select-project", &[("project", &app)]);
    let solution_choice = run_with(&shell, "build.manager-choose-solution-configuration", &[("name", "Release")]);
    let project_choice = run_with(&shell, "build.manager-choose-project-configuration", &[("project", &app), ("name", "Release")]);
    let context = run_with(&shell, "build.set-project-context", &[("project", &lib), ("configuration", "Debug"), ("platform", "x64"), ("build", "false")]);
    let after_context = manager(&shell);
    let toggle = run_with(&shell, "build.manager-toggle-build", &[("project", &lib)]);
    let sorted_up = run_with(&shell, "build.manager-sort-column", &[("column", "project")]);
    let sorted_down = run_with(&shell, "build.manager-sort-column", &[("column", "project")]);
    let after_sort = manager(&shell);
    let resized = run_with(&shell, "build.manager-set-column-width", &[("column", "project"), ("width", "250")]);
    let after_resize = manager(&shell);
    let too_narrow = run_with(&shell, "build.manager-set-column-width", &[("column", "project"), ("width", "1")]);
    let after_widths = manager(&shell);
    let selected_after = manager_field(&shell, "selectedProject");
    let invalid = run_with(&shell, "build.manager-sort-column", &[("column", "nope")]);
    let closed = shell.run("build.close-configuration-manager");

    // Assert
    assert!(matches!(opened, CommandOutcome::Completed));
    assert_eq!(initial.get("isOpen"), Some(&json!(true)));
    assert_eq!(initial.get("rowCount"), Some(&json!(2)));
    let names: Vec<&str> =
        initial.get("rows").and_then(Value::as_array).into_iter().flatten().filter_map(|row| row.get("name").and_then(Value::as_str)).collect();
    assert_eq!(names, ["App", "Lib"]);
    let choices: Vec<&str> = initial.get("solutionConfigurationChoices").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    assert_eq!(choices, ["Debug", "Release", "<New...>", "<Edit...>"]);
    let platform_choices: Vec<&str> =
        initial.get("solutionPlatformChoices").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    assert_eq!(platform_choices, ["Any CPU", "x64", "<New...>", "<Edit...>"]);
    assert!(matches!(selected, CommandOutcome::Completed));
    assert_eq!(selected_after, json!(app));
    for (name, outcome) in [
        ("solve config", solution_choice),
        ("project config", project_choice),
        ("project context", context),
        ("toggle build", toggle),
        ("sort up", sorted_up),
        ("sort down", sorted_down),
        ("resize", resized),
        ("too narrow", too_narrow),
    ] {
        assert!(matches!(outcome, CommandOutcome::Completed), "{name}: {outcome:?}");
    }
    let app_row = after_context
        .get("rows")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("name") == Some(&json!("App"))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(app_row.get("configuration"), Some(&json!("Release")));
    assert_eq!(after_context.get("activeConfiguration"), Some(&json!("Release")));
    let lib_row = after_context
        .get("rows")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("name") == Some(&json!("Lib"))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        (lib_row.get("configuration"), lib_row.get("platform"), lib_row.get("isBuilt")),
        (Some(&json!("Debug")), Some(&json!("x64")), Some(&json!(false)))
    );
    assert_eq!(after_sort.get("sortColumn"), Some(&json!("project")));
    assert_eq!(after_sort.get("sortDirection"), Some(&json!("down")));
    let sorted_names: Vec<&str> =
        after_sort.get("rows").and_then(Value::as_array).into_iter().flatten().filter_map(|row| row.get("name").and_then(Value::as_str)).collect();
    assert_eq!(sorted_names, ["Lib", "App"]);
    assert_eq!(after_resize.get("columnWidths"), Some(&json!([250.0, 132.0, 131.0, 98.0, 99.0])));
    assert_eq!(after_widths.get("columnWidths"), Some(&json!([35.0, 132.0, 131.0, 98.0, 99.0])));
    assert!(matches!(invalid, CommandOutcome::Failed { .. }), "an unknown column is refused");
    assert!(matches!(closed, CommandOutcome::Completed));
    assert_eq!(manager_field(&shell, "isOpen"), json!(false));
}

/// Returns the dialog part `field` of the state `build.configuration-manager`.
fn dialog_field(shell: &impl ShellState, dialog: &str, field: &str) -> Value {
    dialog_in(&manager(shell), dialog, field)
}

/// Returns the dialog part `field` of the Configuration Manager state `state`.
fn dialog_in(state: &Value, dialog: &str, field: &str) -> Value {
    state.get(dialog).and_then(|dialog| dialog.get(field)).cloned().unwrap_or_default()
}

/// Answers the open question with `answer`, as a person clicks its button.
fn answer_question(shell: &impl ShellState, answer: &str) -> CommandOutcome {
    let question = shell.state_value("shell.question");
    let id = match question.get("id").cloned().unwrap_or_default() {
        Value::String(text) => text,
        other @ (Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_)) => other.to_string(),
    };
    let arguments = CommandArguments::default().with("question", id.as_str()).with("answer", answer);
    shell.run_command("window.answer-question", &arguments)
}

/// Covers BUILDCONFIG-033, BUILDCONFIG-034, BUILDCONFIG-040 to BUILDCONFIG-043 and BUILDCONFIG-047: the New Configuration and New Platform dialogs hold the
/// fields, choices, check boxes, messages and enablement of OK, and OK creates the name, makes it active and closes the dialog.
#[test]
#[expect(clippy::too_many_lines, reason = "the test checks the New Configuration and New Platform dialogs for the solution and a project in order")]
fn new_dialogs_when_commands_run_should_validate_names_and_create_configurations_and_platforms() {
    // Arrange
    let shell = standard_shell();
    let app = shell.path_of("App/App.csproj").to_string_lossy().into_owned();
    shell.run("build.configuration-manager");

    // Act — New Solution Configuration
    let open = run_with(&shell, "build.manager-choose-solution-configuration", &[("name", "<New...>")]);
    let initial = manager(&shell);
    let empty = (
        dialog_field(&shell, "newConfiguration", "title"),
        dialog_field(&shell, "newConfiguration", "target"),
        dialog_field(&shell, "newConfiguration", "name"),
        dialog_field(&shell, "newConfiguration", "copyFrom"),
        dialog_field(&shell, "newConfiguration", "copyChoices"),
        dialog_field(&shell, "newConfiguration", "createInProjects"),
        dialog_field(&shell, "newConfiguration", "createLabel"),
        dialog_field(&shell, "newConfiguration", "nameMessage"),
        dialog_field(&shell, "newConfiguration", "isOkEnabled"),
    );
    run_with(&shell, "build.new-configuration-set-name", &[("value", "Debug")]);
    let duplicate = (dialog_field(&shell, "newConfiguration", "isOkEnabled"), dialog_field(&shell, "newConfiguration", "nameMessage"));
    run_with(&shell, "build.new-configuration-set-name", &[("value", "Bad;Name")]);
    let forbidden = (dialog_field(&shell, "newConfiguration", "isOkEnabled"), dialog_field(&shell, "newConfiguration", "nameMessage"));
    run_with(&shell, "build.new-configuration-set-name", &[("value", "Staging")]);
    let allowed = dialog_field(&shell, "newConfiguration", "isOkEnabled");
    run_with(&shell, "build.new-configuration-set-copy-from", &[("value", "Release")]);
    run_with(&shell, "build.new-configuration-set-create-project-configurations", &[("value", "false")]);
    let confirm = shell.run("build.new-configuration-confirm");
    let after_create = manager(&shell);
    let configurations_state = configurations(&shell);

    // Act — New Project Configuration
    let open_project = run_with(&shell, "build.manager-choose-project-configuration", &[("project", &app), ("name", "<New...>")]);
    let project_title = dialog_field(&shell, "newConfiguration", "title");
    let project_target = dialog_field(&shell, "newConfiguration", "target");
    let project_create_label = dialog_field(&shell, "newConfiguration", "createLabel");
    run_with(&shell, "build.new-configuration-set-name", &[("value", "Profile")]);
    run_with(&shell, "build.new-configuration-set-copy-from", &[("value", "Release")]);
    let project_confirm = shell.run("build.new-configuration-confirm");
    let after_project = manager(&shell);

    // Act — New Solution Platform
    let open_platform = run_with(&shell, "build.manager-choose-solution-platform", &[("name", "<New...>")]);
    let platform_initial = (
        dialog_field(&shell, "newPlatform", "title"),
        dialog_field(&shell, "newPlatform", "name"),
        dialog_field(&shell, "newPlatform", "nameChoices"),
        dialog_field(&shell, "newPlatform", "copyFrom"),
        dialog_field(&shell, "newPlatform", "copyChoices"),
        dialog_field(&shell, "newPlatform", "createInProjects"),
        dialog_field(&shell, "newPlatform", "createLabel"),
        dialog_field(&shell, "newPlatform", "isOkEnabled"),
    );
    run_with(&shell, "build.new-platform-set-name", &[("value", "ARM64")]);
    run_with(&shell, "build.new-platform-set-copy-from", &[("value", "Any CPU")]);
    let platform_confirm = shell.run("build.new-platform-confirm");
    let after_platform = manager(&shell);

    // Act — New Project Platform
    let lib = shell.path_of("Lib/Lib.csproj").to_string_lossy().into_owned();
    let open_project_platform = run_with(&shell, "build.manager-choose-project-platform", &[("project", &lib), ("name", "<New...>")]);
    let project_platform_title = dialog_field(&shell, "newPlatform", "title");
    let project_platform_label = dialog_field(&shell, "newPlatform", "createLabel");
    run_with(&shell, "build.new-platform-set-name", &[("value", "RISC")]);
    let project_platform_confirm = shell.run("build.new-platform-confirm");
    let after_project_platform = manager(&shell);

    // Assert
    assert!(matches!(
        (open, confirm, open_project, project_confirm, open_platform, platform_confirm, open_project_platform, project_platform_confirm),
        (
            CommandOutcome::Completed,
            CommandOutcome::Completed,
            CommandOutcome::Completed,
            CommandOutcome::Completed,
            CommandOutcome::Completed,
            CommandOutcome::Completed,
            CommandOutcome::Completed,
            CommandOutcome::Completed
        )
    ));
    assert!(
        matches!(empty, (Value::String(title), Value::Null, Value::String(name), Value::String(copy), _, Value::Bool(true), Value::String(label), Value::Null, Value::Bool(false)) if title == "New Solution Configuration" && name.is_empty() && copy == "<Empty>" && label == "Create new project configurations")
    );
    assert_eq!(empty.4, json!(["<Empty>", "Debug", "Release"]));
    assert_eq!(duplicate, (json!(false), json!("There is already one with this name.")));
    assert_eq!(forbidden.0, json!(false));
    assert!(forbidden.1.as_str().is_some_and(|message| message.contains(';') || message.contains("cannot contain")), "{:?}", forbidden.1);
    assert_eq!(allowed, json!(true));
    assert_eq!(initial.get("openDialog"), Some(&json!("newConfiguration")));
    assert_eq!(after_create.get("openDialog"), Some(&Value::Null));
    assert_eq!(after_create.get("newConfiguration"), Some(&Value::Null));
    assert_eq!(configurations_state.get("configurations"), Some(&json!(["Debug", "Release", "Staging"])));
    assert_eq!(configurations_state.get("activeConfiguration"), Some(&json!("Staging")));
    assert_eq!(configurations_state.get("hasUnsavedChanges"), Some(&json!(true)));
    let staging_row = after_create.get("rows").and_then(Value::as_array).and_then(|rows| rows.first()).cloned().unwrap_or_default();
    assert_eq!(staging_row.get("configurations"), Some(&json!(["Debug", "Release"])), "the projects were not given the new configuration");
    assert_eq!((project_title.as_str(), project_target.as_str()), (Some("New Project Configuration"), Some(app.as_str())));
    assert_eq!(project_create_label, json!("Create new solution configurations"));
    let project_row = after_project
        .get("rows")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("name") == Some(&json!("App"))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(project_row.get("configurations"), Some(&json!(["Debug", "Release", "Profile"])));
    assert_eq!(after_project.get("activeConfiguration"), Some(&json!("Profile")));
    assert_eq!(
        platform_initial,
        (
            json!("New Solution Platform"),
            json!("ARM32"),
            json!(["ARM32", "ARM64", "x86"]),
            json!("Any CPU"),
            json!(["<Empty>", "Any CPU", "x64"]),
            json!(true),
            json!("Create new project platforms"),
            json!(true)
        )
    );
    assert_eq!(after_platform.get("activePlatform"), Some(&json!("ARM64")));
    assert_eq!(after_platform.get("solutionPlatformChoices"), Some(&json!(["Any CPU", "x64", "ARM64", "<New...>", "<Edit...>"])));
    assert_eq!((project_platform_title.as_str(), project_platform_label.as_str()), (Some("New Project Platform"), Some("Create new solution platforms")));
    assert!(after_project_platform.get("solutionPlatformChoices").and_then(Value::as_array).is_some_and(|choices| choices.contains(&json!("RISC"))));
    assert_eq!(after_project_platform.get("activePlatform"), Some(&json!("RISC")));
}

/// Covers BUILDCONFIG-044, BUILDCONFIG-045 and BUILDCONFIG-046: the Edit dialogs list names, start with the active one selected, rename it, and removing asks a
/// themed question with Remove and Cancel, Cancel being the default that keeps the name.
#[test]
#[expect(clippy::too_many_lines, reason = "the test opens the Edit dialog, renames, asks to remove, cancels and removes in order")]
fn edit_dialog_when_commands_run_should_rename_and_ask_before_removing() {
    // Arrange
    let shell = standard_shell();
    shell.run("build.configuration-manager");
    shell.run_with("build.set-configuration", &CommandArguments::default().with("name", "Release"));
    shell.run_with("build.manager-choose-solution-configuration", &CommandArguments::default().with("name", "<Edit...>"));

    // Act
    let state = manager(&shell);
    let open = (
        state.get("openDialog").cloned().unwrap_or_default(),
        dialog_field(&shell, "edit", "title"),
        dialog_field(&shell, "edit", "label"),
        dialog_field(&shell, "edit", "names"),
        dialog_field(&shell, "edit", "selected"),
        dialog_field(&shell, "edit", "canRemove"),
        dialog_field(&shell, "edit", "canRename"),
        dialog_field(&shell, "edit", "showRemoveFromProjects"),
        dialog_field(&shell, "edit", "removeFromProjects"),
    );
    let start = shell.run("build.edit-start-rename");
    let renaming = (
        dialog_field(&shell, "edit", "isRenaming"),
        dialog_field(&shell, "edit", "renameText"),
        dialog_field(&shell, "edit", "renameOriginal"),
        dialog_field(&shell, "edit", "isRenameValid"),
    );
    run_with(&shell, "build.edit-set-name", &[("value", "Debug")]);
    let duplicate = (dialog_field(&shell, "edit", "isRenameValid"), dialog_field(&shell, "edit", "renameMessage"));
    run_with(&shell, "build.edit-set-name", &[("value", "Production")]);
    let apply = shell.run("build.edit-apply-rename");
    let after_rename = manager(&shell);
    run_with(&shell, "build.edit-set-remove-from-projects", &[("value", "true")]);
    let ask_remove = shell.run("build.edit-remove");
    let question = shell.state("shell.question");
    let cancel = answer_question(&shell, "cancel");
    let after_cancel = manager(&shell);
    let ask_again = shell.run("build.edit-remove");
    let remove = answer_question(&shell, "remove");
    let after_remove = manager(&shell);

    // Assert
    assert_eq!(
        open,
        (
            Value::String("edit".to_owned()),
            Value::String("Edit Solution Configurations".to_owned()),
            Value::String("Name:".to_owned()),
            json!(["Debug", "Release"]),
            Value::String("Release".to_owned()),
            Value::Bool(true),
            Value::Bool(true),
            Value::Bool(true),
            Value::Bool(false)
        )
    );
    assert!(matches!(start, CommandOutcome::Completed));
    assert_eq!(renaming, (json!(true), json!("Release"), json!("Release"), json!(true)));
    assert_eq!(duplicate.0, json!(false));
    assert!(duplicate.1.as_str().is_some_and(|message| !message.is_empty()));
    assert!(matches!(apply, CommandOutcome::Completed), "{apply:?}");
    assert_eq!(dialog_in(&after_rename, "edit", "names"), json!(["Debug", "Production"]));
    assert_eq!(dialog_in(&after_rename, "edit", "selected"), json!("Production"));
    assert_eq!(dialog_in(&after_rename, "edit", "isRenaming"), json!(false));
    assert_eq!(after_rename.get("activeConfiguration"), Some(&json!("Production")));
    assert_eq!(dialog_in(&after_cancel, "edit", "removeFromProjects"), json!(true));
    assert!(matches!(ask_remove, CommandOutcome::Asked { .. }), "{ask_remove:?}");
    assert_eq!(question.get("kind"), Some(&json!("build.remove-active-name")));
    assert_eq!(question.get("title"), Some(&json!("Remove Configuration")));
    assert!(question.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("Production")), "{question}");
    let answers: Vec<&str> =
        question.get("answers").and_then(Value::as_array).into_iter().flatten().filter_map(|answer| answer.get("id").and_then(Value::as_str)).collect();
    assert_eq!(answers, ["remove", "cancel"]);
    assert!(matches!(cancel, CommandOutcome::Completed), "{cancel:?}");
    assert_eq!(dialog_in(&after_cancel, "edit", "names"), json!(["Debug", "Production"]), "Cancel keeps the name");
    assert!(matches!(ask_again, CommandOutcome::Asked { .. }), "{ask_again:?}");
    assert!(matches!(remove, CommandOutcome::Completed), "{remove:?}");
    assert_eq!(dialog_in(&after_remove, "edit", "names"), json!(["Debug"]), "Remove takes the name out");
    assert_eq!(after_remove.get("activeConfiguration"), Some(&json!("Debug")));
    assert_eq!(dialog_in(&after_remove, "edit", "canRemove"), json!(false), "the last configuration cannot be removed");
}

/// Covers BUILD-031 for Rename in an Edit dialog that was open when the build started: the new name is not applied while the build runs, the command says why,
/// and the dialog stays as it was, so that the name can be applied when the build has ended.
#[test]
fn edit_apply_rename_when_a_build_runs_should_fail_and_rename_nothing_until_it_has_ended() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let steps: [(&'static str, &[(&str, &str)]); 5] = [
        ("build.configuration-manager", &[]),
        ("build.manager-choose-solution-configuration", &[("name", "<Edit...>")]),
        ("build.edit-select", &[("name", "Release")]),
        ("build.edit-start-rename", &[]),
        ("build.edit-set-name", &[("value", "Final")]),
    ];
    let opened: Vec<CommandOutcome> = steps.iter().map(|(command, arguments)| run_with(&shell, command, arguments)).collect();
    let mut build = shell.start_build().expect("the build starts");
    let read = || (manager(&shell), configurations(&shell));
    let before = read();

    // Act
    let during = shell.run("build.edit-apply-rename");

    // Assert
    let after = read();
    build.send_response(rustide_host_protocol::BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
    let end = shell.wait_for_end();
    let afterwards = shell.run("build.edit-apply-rename");
    assert!(opened.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{opened:?}");
    assert!(matches!(&during, CommandOutcome::Failed { message } if message.contains("A build is running")), "{during:?}");
    assert_eq!(after, before);
    assert_eq!((end.as_str(), afterwards), ("succeeded", CommandOutcome::Completed));
    assert_eq!(configurations(&shell).get("configurations"), Some(&json!(["Debug", "Final"])));
}

/// Covers BUILD-031 and QUESTION-070 for a removal whose question was open when the build started: Remove removes nothing while the build runs, the answer
/// fails and says why, and the same question stays open, so that it can be answered when the build has ended.
#[test]
fn answer_question_when_a_build_started_after_the_removal_was_asked_should_fail_and_keep_the_question_until_it_has_ended() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let asked = run_with(&shell, "build.remove-configuration", &[("name", "Release")]);
    let mut build = shell.start_build().expect("the build starts");
    let read = || (configurations(&shell), shell.state_value("shell.question"));
    let before = read();

    // Act
    let during = answer_question(&shell, "remove");

    // Assert
    let after = read();
    build.send_response(rustide_host_protocol::BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
    let end = shell.wait_for_end();
    let afterwards = answer_question(&shell, "remove");
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert!(matches!(&during, CommandOutcome::Failed { message } if message.contains("A build is running")), "{during:?}");
    assert_eq!(after, before);
    assert_eq!((end.as_str(), afterwards), ("succeeded", CommandOutcome::Completed));
    assert_eq!(configurations(&shell).get("configurations"), Some(&json!(["Debug"])));
}

/// Covers BUILDCONFIG-033, BUILDCONFIG-044, BUILDCONFIG-045, BUILDCONFIG-046 and BUILDCONFIG-061: the Edit Platform dialog, project Edit dialogs and the direct
/// rename and remove commands work the same, and removal asks the question with the platform's title.
#[test]
fn edit_platform_and_project_dialogs_when_commands_run_should_rename_remove_and_ask() {
    // Arrange
    let shell = standard_shell();
    let app = shell.path_of("App/App.csproj").to_string_lossy().into_owned();
    shell.run("build.configuration-manager");

    // Act — solution platforms
    shell.run_with("build.manager-choose-solution-platform", &CommandArguments::default().with("name", "<Edit...>"));
    let platform_dialog = (dialog_field(&shell, "edit", "title"), dialog_field(&shell, "edit", "label"), dialog_field(&shell, "edit", "names"));
    shell.run_with("build.edit-select", &CommandArguments::default().with("name", "x64"));
    shell.run("build.edit-start-rename");
    run_with(&shell, "build.edit-set-name", &[("value", "AMD64")]);
    let renamed = shell.run("build.edit-apply-rename");
    let after_rename = dialog_field(&shell, "edit", "names");
    shell.run("build.edit-remove");
    let question = shell.state("shell.question");
    let removed = answer_question(&shell, "remove");
    let after_remove = dialog_field(&shell, "edit", "names");

    // Act — project configuration dialog
    shell.run_with("build.edit-close", &CommandArguments::default());
    run_with(&shell, "build.manager-choose-project-configuration", &[("project", &app), ("name", "<Edit...>")]);
    let project_dialog = (
        dialog_field(&shell, "edit", "title"),
        dialog_field(&shell, "edit", "target"),
        dialog_field(&shell, "edit", "showRemoveFromProjects"),
        dialog_field(&shell, "edit", "names"),
        dialog_field(&shell, "edit", "selected"),
    );
    shell.run_with("build.edit-close", &CommandArguments::default());

    // Act — direct commands
    let created = run_with(&shell, "build.create-configuration", &[("name", "Staging"), ("copyFrom", "Debug"), ("createInProjects", "true")]);
    let renamed_direct = run_with(&shell, "build.rename-configuration", &[("oldName", "Debug"), ("name", "Dev")]);
    let created_platform = run_with(&shell, "build.create-platform", &[("name", "ARM32"), ("createInProjects", "true")]);
    let renamed_platform = run_with(&shell, "build.rename-platform", &[("oldName", "ARM32"), ("name", "ARM")]);
    let ask_direct = run_with(&shell, "build.remove-platform", &[("name", "ARM")]);
    let direct_question = shell.state("shell.question");
    let keep = answer_question(&shell, "cancel");
    let state = configurations(&shell);

    // Assert
    assert_eq!(platform_dialog, (json!("Edit Solution Platforms"), json!("Platforms:"), json!(["Any CPU", "x64"])));
    assert!(matches!(renamed, CommandOutcome::Completed));
    assert_eq!(after_rename, json!(["Any CPU", "AMD64"]));
    assert_eq!(question.get("title"), Some(&json!("Remove Platform")));
    assert_eq!(question.get("kind"), Some(&json!("build.remove-name")));
    assert!(matches!(removed, CommandOutcome::Completed));
    assert_eq!(after_remove, json!(["Any CPU"]));
    assert_eq!(project_dialog, (json!("Edit Project Configurations"), json!(app), json!(false), json!(["Debug", "Release"]), json!("Debug")));
    assert!(
        matches!(
            (&created, &renamed_direct, &created_platform, &renamed_platform, &ask_direct, &keep),
            (
                CommandOutcome::Completed,
                CommandOutcome::Completed,
                CommandOutcome::Completed,
                CommandOutcome::Completed,
                CommandOutcome::Asked { .. },
                CommandOutcome::Completed
            )
        ),
        "created: {created:?}, renamed: {renamed_direct:?}, created platform: {created_platform:?}, renamed platform: {renamed_platform:?}, asked: {ask_direct:?}, kept: {keep:?}"
    );
    assert_eq!(direct_question.get("title"), Some(&json!("Remove Platform")));
    assert_eq!(state.get("configurations"), Some(&json!(["Dev", "Release", "Staging"])));
    assert_eq!(state.get("platforms"), Some(&json!(["Any CPU", "ARM"])), "the cancelled removal kept ARM");
}

/// Covers BUILDCONFIG-031, BUILDCONFIG-036, BUILDCONFIG-061 and BUILDCONFIG-062: the commands work without the dialog being open, and a changed name marks the
/// files unsaved; removing a project configuration asks with the project's name and removes it when answered Remove.
#[test]
fn project_remove_and_commands_without_dialog_should_change_the_model_and_ask() {
    // Arrange
    let shell = standard_shell();
    let app = shell.path_of("App/App.csproj").to_string_lossy().into_owned();

    // Act
    let context = run_with(&shell, "build.set-project-context", &[("project", &app), ("configuration", "Release"), ("platform", "x64"), ("build", "false")]);
    let remove = run_with(&shell, "build.remove-configuration", &[("name", "Release"), ("project", &app)]);
    let question = shell.state("shell.question");
    let answer = answer_question(&shell, "remove");
    let state = shell.state("build.configuration-manager");
    let app_row = state
        .get("rows")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("name") == Some(&json!("App"))))
        .cloned()
        .unwrap_or_default();

    // Assert
    assert!(
        matches!((&context, &remove, &answer), (CommandOutcome::Completed, CommandOutcome::Asked { .. }, CommandOutcome::Completed)),
        "context: {context:?}, remove: {remove:?}, answer: {answer:?}"
    );
    assert_eq!(state.get("isOpen"), Some(&json!(false)), "the commands work without the dialog");
    assert_eq!(question.get("title"), Some(&json!("Remove Configuration")));
    assert!(question.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("App") && text.contains("Release")), "{question}");
    assert_eq!(app_row.get("configurations"), Some(&json!(["Debug"])));
    assert_eq!(configurations(&shell).get("hasUnsavedChanges"), Some(&json!(true)));
}

/// Covers BUILDCONFIG-050, BUILDCONFIG-052 and BUILDCONFIG-053: Save All writes the solution and project files, keeping text another program added meanwhile,
/// and clears the unsaved mark; a file that cannot be written keeps the changes unsaved and the status bar names it.
#[test]
fn save_all_when_configurations_changed_should_write_the_files_and_keep_external_edits() {
    // Arrange
    let shell = standard_shell();
    let created = shell.run_with(
        "build.create-configuration",
        &CommandArguments::default().with("name", "Staging").with("copyFrom", "Debug").with("createInProjects", "true"),
    );
    let solution_path = shell.path_of("Shop.slnx");
    let app_path = shell.path_of("App/App.csproj");
    let solution_before = fs::read_to_string(&solution_path).expect("the solution file can be read");
    fs::write(&solution_path, format!("{solution_before}<!-- changed by another program -->\n")).expect("the solution file can be written");

    // Act
    let saved = shell.run("file.save-all");
    let written = shell.wait_until(|shell| configurations(shell).get("hasUnsavedChanges") == Some(&json!(false)));
    let solution_after = fs::read_to_string(&solution_path).expect("the solution file can be read");
    let app_after = fs::read_to_string(&app_path).expect("the project file can be read");
    let state = configurations(&shell);

    // Assert
    assert!(matches!(created, CommandOutcome::Completed));
    assert!(matches!(saved, CommandOutcome::Completed));
    assert!(written, "the files were written: {}", shell.state("shell.status-bar"));
    assert!(solution_after.contains("<!-- changed by another program -->"), "the external change stays");
    assert!(solution_after.contains("<BuildType Name=\"Staging\" />"), "{solution_after}");
    assert!(app_after.contains("<Configurations>Debug;Release;Staging</Configurations>"), "{app_after}");
    assert!(app_after.contains("Condition=\"'$(Configuration)|$(Platform)' == 'Staging|AnyCPU'\""), "{app_after}");
    assert!(state.get("configurations").and_then(Value::as_array).is_some_and(|names| names.contains(&json!("Staging"))));
    assert_eq!(state.get("hasUnsavedChanges"), Some(&json!(false)));
}

/// Covers BUILDCONFIG-053: when a file cannot be changed, nothing is written and the status bar names it while the changes stay unsaved.
#[test]
fn save_all_when_the_solution_file_is_missing_should_keep_the_changes_and_name_the_file() {
    // Arrange
    let shell = standard_shell();
    shell.run_with("build.create-configuration", &CommandArguments::default().with("name", "Staging"));
    let solution_path = shell.path_of("Shop.slnx");
    fs::remove_file(&solution_path).expect("the solution file can be removed");

    // Act
    shell.run("file.save-all");
    let named = shell.wait_until(|shell| {
        shell
            .state("shell.status-bar")
            .get("text")
            .and_then(Value::as_str)
            .is_some_and(|text| text.contains("Shop.slnx") && text.contains("could not be saved"))
    });
    let state = configurations(&shell);

    // Assert
    assert!(named, "the status bar names the file: {}", shell.state("shell.status-bar"));
    assert_eq!(state.get("hasUnsavedChanges"), Some(&json!(true)));
    assert!(!solution_path.exists(), "nothing was written");
}

/// Covers BUILDCONFIG-052: closing the solution with unsaved configuration files asks as for documents; Cancel keeps it open, Don't Save closes without
/// writing, and Save writes the files and then closes.
#[test]
fn close_solution_when_configuration_files_are_unsaved_should_ask_and_act_on_the_answer() {
    // Arrange — Cancel and Don't Save
    let shell = standard_shell();
    shell.run_with("build.create-configuration", &CommandArguments::default().with("name", "Staging"));
    let solution_path = shell.path_of("Shop.slnx");
    let before = fs::read_to_string(&solution_path).expect("the solution file can be read");
    let close = shell.run("file.close-solution");
    let question = shell.state("shell.question");
    let cancel = answer_question(&shell, "cancel");
    let still_open = shell.state("workspace.solution").get("path").cloned().unwrap_or_default();
    let close_again = shell.run("file.close-solution");
    let dont_save = answer_question(&shell, "dont-save");
    let closed = shell.state("workspace.solution");

    // Assert
    assert!(matches!(close, CommandOutcome::Asked { .. }), "close: {close:?}");
    assert_eq!(question.get("kind"), Some(&json!("documents.save-changes-before-closing-solution")));
    assert_eq!(question.get("title"), Some(&json!("Rustide")));
    assert!(question.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("save the changes")));
    assert!(matches!(cancel, CommandOutcome::Completed));
    assert_eq!(still_open, json!(solution_path.to_string_lossy()));
    assert!(matches!(close_again, CommandOutcome::Asked { .. }), "{close_again:?}");
    assert!(matches!(dont_save, CommandOutcome::Completed));
    assert!(closed.is_null(), "the solution is closed");
    assert_eq!(fs::read_to_string(&solution_path).expect("the solution file can be read"), before, "Don't Save writes nothing");

    // Arrange — Save
    let saving = standard_shell();
    saving.run_with("build.create-configuration", &CommandArguments::default().with("name", "Staging"));
    let saving_path = saving.path_of("Shop.slnx");
    saving.run("file.close-solution");
    let answer = answer_question(&saving, "save");
    let saved_and_closed = saving.wait_until(|saving_shell| {
        saving_shell.state("workspace.solution").is_null() && fs::read_to_string(&saving_path).is_ok_and(|text| text.contains("Staging"))
    });

    // Assert
    assert!(matches!(answer, CommandOutcome::Completed));
    assert!(saved_and_closed, "Save writes the file and closes the solution");
}

/// Covers BUILD-020, BUILDCONFIG-021 and BUILDCONFIG-052: before a build the changed configuration files are written, and the build asks for the active pair.
#[test]
fn build_solution_when_configurations_are_dirty_should_save_them_first_and_use_the_active_pair() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    shell.run_with("build.create-configuration", &CommandArguments::default().with("name", "Staging"));
    shell.run_with("build.set-platform", &CommandArguments::default().with("name", "Any CPU"));

    // Act
    let mut build = shell.start_build().expect("the build starts");
    let solution = fs::read_to_string(shell.path_of("Shop.slnx")).expect("the solution file can be read");
    build.send_response(rustide_host_protocol::BuildOutcome::Cancelled, [0; 4]).expect("the host reads");
    shell.wait_for_end();

    // Assert
    assert_eq!((build.request.configuration.as_deref(), build.request.platform.as_deref()), (Some("Staging"), Some("Any CPU")));
    assert!(solution.contains("Staging"), "the configuration was saved before the build started: {solution}");
}

/// Covers STARTBAR-001, STARTBAR-002, STARTBAR-021, STARTBAR-031, STARTBAR-040, STARTBAR-041 and DEBUGRUN-075: the Start and linked browsers lists open and
/// close, and list their rows in the state with their commands, labels, check marks and enablement. Start is not enabled in a solution without a project
/// that can be started: it fails, and starts neither a build nor a debugger.
#[test]
fn start_and_linked_browsers_lists_when_opened_should_list_their_rows() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    // Act
    let start_open = shell.run("debug.start-list");
    let start_entry = toolbar_entry(&shell, "debug.start").map_or_default(|(_, entry)| entry);
    let start_close = shell.run("debug.close-start-list");
    let start_closed = toolbar_entry(&shell, "debug.start").map_or_default(|(_, entry)| entry);
    let linked_open = shell.run("debug.linked-browsers-list");
    let linked_entry = toolbar_entry(&shell, "debug.refresh-linked-browsers").map_or_default(|(_, entry)| entry);
    let linked_close = shell.run("debug.close-linked-browsers-list");
    let outcome = shell.run("debug.start");
    let is_start_enabled = shell.is_enabled("debug.start");
    let (session, starts) = (shell.state("debug.session"), shell.state("debug.starts"));
    let startup = shell.run("debug.select-startup-item");

    // Assert
    assert!(matches!(
        (start_open, start_close, linked_open, linked_close),
        (CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed)
    ));
    assert_eq!(start_entry.pointer("/dropDown/isOpen"), Some(&json!(true)));
    assert_eq!(start_closed.pointer("/dropDown/isOpen"), Some(&json!(false)));
    let start_rows = start_entry.pointer("/dropDown/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let start_commands: Vec<&str> = start_rows.iter().filter_map(|row| row.get("command").and_then(Value::as_str)).collect();
    assert_eq!(start_commands, ["debug.start", "solution-explorer.configure-startup-projects"]);
    assert_eq!(linked_entry.pointer("/dropDown/isOpen"), Some(&json!(true)));
    let linked_rows = linked_entry.pointer("/dropDown/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let linked_commands: Vec<&str> = linked_rows.iter().filter_map(|row| row.get("command").and_then(Value::as_str)).collect();
    assert_eq!(
        linked_commands,
        ["debug.refresh-linked-browsers", "debug.open-linked-browsers-dashboard", "debug.toggle-linked-browsers", "debug.toggle-css-hot-reload"]
    );
    let linked_labels: Vec<&str> = linked_rows.iter().filter_map(|row| row.get("label").and_then(Value::as_str)).collect();
    assert_eq!(linked_labels, ["Refresh Linked Browsers", "Linked Browsers Dashboard", "Enable Linked Browsers", "Enable CSS Hot Reload"]);
    assert_eq!(linked_rows.first().and_then(|row| row.get("shortcut")), Some(&json!("Ctrl+Alt+Enter")));
    let linked_items: Vec<&Value> = linked_rows.iter().filter(|row| row.get("kind") != Some(&json!("separator"))).collect();
    assert_eq!(linked_items.first().and_then(|row| row.get("isEnabled")), Some(&json!(false)));
    assert_eq!(linked_items.get(2).and_then(|row| row.get("isEnabled")), Some(&json!(true)));
    assert_eq!(linked_items.get(3).and_then(|row| row.get("isEnabled")), Some(&json!(false)));
    assert_eq!(linked_items.get(3).and_then(|row| row.get("isChecked")), Some(&json!(true)));
    assert!(
        linked_rows.iter().filter(|row| row.get("kind") != Some(&json!("separator"))).all(|row| row.get("isImplemented") == Some(&json!(false))),
        "the rows are red until their controls work: {linked_rows:?}"
    );
    assert!(matches!(outcome, CommandOutcome::Failed { .. }) && !is_start_enabled, "Start is not enabled, so it fails: {outcome:?}");
    assert_eq!((session, starts), (json!({ "state": "stopped" }), json!({ "isStarting": false, "starts": [] })), "no debugger was started");
    assert!(shell.host.try_next_start().is_none(), "a process was started to build");
    assert!(matches!(&startup, CommandOutcome::Failed { message } if message.contains("can be started")), "the solution has no project: {startup:?}");
}

/// Covers BUILDCONFIG-004, BUILDCONFIG-005 and BUILDCONFIG-006: the configuration and platform lists draw their rows under the boxes, choose with the pointer
/// and with Up, Down, letters, Enter and Esc, and close without a change on Esc.
#[test]
fn configuration_lists_when_window_is_open_should_draw_rows_and_choose_by_pointer_and_keys() {
    // Arrange
    let mut shell = standard_shell();
    let (mut window, _main) = shell.open_window();

    // Act — keys
    shell.run("build.configuration-list");
    window.run_until_parked();
    let row0 = window.debug_bounds("debug-list-row-0").expect("the first configuration row is drawn");
    let row1 = window.debug_bounds("debug-list-row-1").expect("the second configuration row is drawn");
    window.simulate_keystrokes("down enter");
    window.run_until_parked();
    let after_keys = configurations(&shell);
    let row_gone = window.debug_bounds("debug-list-row-0").is_none();

    // Act — pointer
    shell.run("build.configuration-list");
    window.run_until_parked();
    let debug_row = window.debug_bounds("debug-list-row-0").expect("the configuration row is drawn");
    window.simulate_click(debug_row.center(), Modifiers::none());
    window.run_until_parked();
    let after_click = configurations(&shell);

    // Act — letters and Esc
    shell.run("build.configuration-list");
    window.run_until_parked();
    window.simulate_keystrokes("r");
    window.run_until_parked();
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let after_letter = configurations(&shell);
    shell.run("build.configuration-list");
    window.run_until_parked();
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    let after_escape = configurations(&shell);

    // Act — platform click
    shell.run("build.platform-list");
    window.run_until_parked();
    let x64 = window.debug_bounds("debug-list-row-1").expect("the x64 row is drawn");
    window.simulate_click(x64.center(), Modifiers::none());
    window.run_until_parked();
    let after_platform = configurations(&shell);

    // Assert
    assert!(row1.top() > row0.top() && row1.size.height == row0.size.height);
    assert_eq!(after_keys.get("activeConfiguration"), Some(&json!("Release")));
    assert_eq!(after_keys.get("configurationListOpen"), Some(&json!(false)));
    assert!(row_gone);
    assert_eq!(after_click.get("activeConfiguration"), Some(&json!("Debug")));
    assert_eq!(after_click.get("configurationListOpen"), Some(&json!(false)));
    assert_eq!(after_letter.get("activeConfiguration"), Some(&json!("Release")));
    assert_eq!(after_escape.get("configurationListOpen"), Some(&json!(false)));
    assert_eq!(after_escape.get("activeConfiguration"), Some(&json!("Release")));
    assert_eq!(after_platform.get("activePlatform"), Some(&json!("x64")));
    assert_eq!(after_platform.get("platformListOpen"), Some(&json!(false)));
}

/// Covers BUILDCONFIG-004 and BUILDCONFIG-005: when the rows fit under the box, the plain list draws no scroll bar over the right edge of its rows.
#[test]
fn configuration_lists_when_the_rows_fit_should_draw_no_scroll_bar() {
    // Arrange
    let mut shell = standard_shell();
    let (mut window, _main) = shell.open_window();

    // Act
    shell.run("build.configuration-list");
    window.run_until_parked();
    let row = window.debug_bounds("debug-list-row-0").expect("the first configuration row is drawn");
    let panel = window.debug_bounds("debug-toolbar-plain-panel").expect("the configuration list is drawn");
    let configuration_scroll_bar = window.debug_bounds("debug-toolbar-list-scroll");
    shell.run("build.platform-list");
    window.run_until_parked();
    let platform_scroll_bar = window.debug_bounds("debug-toolbar-list-scroll");

    // Assert
    assert!(row.right() <= panel.right(), "the row stays inside the list: {row:?}, {panel:?}");
    assert_eq!((configuration_scroll_bar, platform_scroll_bar), (None, None), "the rows fit, so no scroll bar covers them");
}

/// Covers BUILDCONFIG-004 and BUILDCONFIG-005: when the rows do not fit under the box, the list grows by the scroll bar's width and shows the scroll bar at
/// its right edge, clear of the rows.
#[test]
fn configuration_lists_when_the_rows_do_not_fit_should_show_a_scroll_bar_and_keep_the_rows_clear_of_it() {
    // Arrange
    let mut solution = String::from("<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n");
    for index in 0..60 {
        writeln!(solution, "    <BuildType Name=\"Profile{index:02}\" />").expect("writing to a string cannot fail");
    }
    solution.push_str("  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n  <Project Path=\"Lib/Lib.csproj\" />\n</Solution>\n");
    let mut shell = ConfigShell::new(&solution, &[("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)], None);
    let (mut window, _main) = shell.open_window();

    // Act
    shell.run("build.configuration-list");
    window.run_until_parked();
    let panel = window.debug_bounds("debug-toolbar-plain-panel").expect("the configuration list is drawn");
    let row = window.debug_bounds("debug-list-row-0").expect("the first configuration row is drawn");
    let scroll_bar = window.debug_bounds("debug-toolbar-list-scroll").expect("the rows do not fit, so a scroll bar is drawn");

    // Assert
    assert!(row.right() <= scroll_bar.left(), "the rows end before the scroll bar: {row:?}, {scroll_bar:?}");
    assert_eq!(panel.right() - scroll_bar.right(), px(1.0), "the scroll bar stands at the right edge of the list, inside its border");
}

/// Covers STARTBAR-021, STARTBAR-031, STARTBAR-040 and NOTDONE-001: the Start and linked browsers lists draw their rows as menus, hover and choose with the
/// pointer and keys, and close without a choice on Esc.
#[test]
fn start_and_linked_browsers_lists_when_window_is_open_should_draw_and_choose_rows() {
    // Arrange
    let mut shell = standard_shell();
    let (mut window, _main) = shell.open_window();

    // Act — linked browsers list by pointer
    shell.run("debug.linked-browsers-list");
    window.run_until_parked();
    let refresh = window.debug_bounds("debug-menu-row-0").expect("the refresh row is drawn");
    let dashboard = window.debug_bounds("debug-menu-row-2").expect("the dashboard row is drawn");
    let separator = window.debug_bounds("debug-menu-row-1");
    window.simulate_mouse_move(dashboard.center(), None, Modifiers::none());
    window.run_until_parked();
    window.simulate_click(dashboard.center(), Modifiers::none());
    window.run_until_parked();
    let linked_closed = toolbar_entry(&shell, "debug.refresh-linked-browsers").map_or_default(|(_, entry)| entry);

    // Act — Start list by Enter and Esc, and the linked list by keys
    shell.run("debug.start-list");
    window.run_until_parked();
    let start_row = window.debug_bounds("debug-menu-row-0").expect("Start's row is drawn");
    let startup_projects = window.debug_bounds("debug-menu-row-2").expect("Configure Startup Projects is drawn");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let start_closed = toolbar_entry(&shell, "debug.start").map_or_default(|(_, entry)| entry);
    shell.run("debug.linked-browsers-list");
    window.run_until_parked();
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    let escaped = toolbar_entry(&shell, "debug.refresh-linked-browsers").map_or_default(|(_, entry)| entry);
    shell.run("debug.linked-browsers-list");
    window.run_until_parked();
    window.simulate_keystrokes("down down enter");
    window.run_until_parked();
    let after_keys = toolbar_entry(&shell, "debug.refresh-linked-browsers").map_or_default(|(_, entry)| entry);

    // Assert
    assert!(dashboard.top() > refresh.top() && separator.is_none());
    assert!(startup_projects.top() > start_row.top());
    assert_eq!(linked_closed.pointer("/dropDown/isOpen"), Some(&json!(false)));
    assert_eq!(start_closed.pointer("/dropDown/isOpen"), Some(&json!(false)));
    assert_eq!(escaped.pointer("/dropDown/isOpen"), Some(&json!(false)));
    assert_eq!(after_keys.pointer("/dropDown/isOpen"), Some(&json!(false)));
}

/// Covers STARTBAR-021: when the solution has a web project, Start's list shows the Web Browser and Script Debugging rows, both red and with submenu arrows, in
/// the state and drawn.
#[test]
fn start_list_when_solution_has_a_web_project_should_show_browser_and_script_rows() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution = SOLUTION.replace("  <Project Path=\"Lib/Lib.csproj\" />\n", "");
    let mut shell = ConfigShell::with_web_folder(folder.path(), &solution, &[("App/App.csproj", PROJECT)], None);
    let (mut window, _main) = shell.open_window();

    // Act
    let start = shell.run("debug.start-list");
    window.run_until_parked();
    let entry = toolbar_entry(&shell, "debug.start").map_or_default(|(_, entry)| entry);
    let rows = entry.pointer("/dropDown/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let drawn_browser = window.debug_bounds("debug-menu-row-2").is_some();
    let drawn_script = window.debug_bounds("debug-menu-row-3").is_some();

    // Assert
    assert!(matches!(start, CommandOutcome::Completed), "{start:?}");
    let commands: Vec<&str> = rows.iter().filter_map(|row| row.get("command").and_then(Value::as_str)).collect();
    assert_eq!(commands, ["debug.start", "debug.select-web-browser", "debug.toggle-script-debugging", "solution-explorer.configure-startup-projects"]);
    let browser = rows.iter().find(|row| row.get("command") == Some(&json!("debug.select-web-browser"))).cloned().unwrap_or_default();
    let script = rows.iter().find(|row| row.get("command") == Some(&json!("debug.toggle-script-debugging"))).cloned().unwrap_or_default();
    assert_eq!(browser.get("label"), Some(&json!("Web Browser")));
    assert_eq!(script.get("label"), Some(&json!("Script Debugging")));
    assert_eq!((browser.get("isImplemented"), script.get("isImplemented")), (Some(&json!(false)), Some(&json!(false))));
    assert!(drawn_browser && drawn_script, "both rows are drawn in the open list");
}

/// Covers BUILDCONFIG-030 to BUILDCONFIG-036: the Configuration Manager dialog draws its grid, selects a row, toggles Build, sorts by a heading, resizes a
/// column by dragging its line, opens and closes a drop-down list, and closes with Esc.
#[test]
#[expect(clippy::too_many_lines, reason = "the test draws the manager and walks its rows, heading, resize line, list and close in order")]
fn manager_dialog_when_window_is_open_should_draw_change_rows_sort_resize_and_close() {
    // Arrange
    let mut shell = standard_shell();
    let (_main, main_handle) = shell.open_window();
    shell.run("build.configuration-manager");
    let mut first_dialog = shell.dialog_window(main_handle);
    first_dialog.simulate_keystrokes("escape");
    shell.context.run_until_parked();
    let closed_with_escape = manager_field(&shell, "isOpen");
    shell.run("build.configuration-manager");
    let mut dialog = shell.dialog_window(main_handle);
    let lib = shell.path_of("Lib").join("Lib.csproj").to_string_lossy().into_owned();

    // Act — select a row and toggle Build
    let row0 = dialog.debug_bounds("manager-row-0").expect("the first row is drawn");
    let row1 = dialog.debug_bounds("manager-row-1").expect("the second row is drawn");
    dialog.simulate_click(point(row1.left() + px(10.0), row1.center().y), Modifiers::none());
    dialog.run_until_parked();
    let selected = manager_field(&shell, "selectedProject");
    let build_cell = dialog.debug_bounds("manager-build-cell-1").expect("the Build check box is drawn");
    dialog.simulate_click(build_cell.center(), Modifiers::none());
    dialog.run_until_parked();
    let after_toggle = manager(&shell);

    // Act — sort by a heading
    let heading = dialog.debug_bounds("manager-heading-configuration").expect("the Configuration heading is drawn");
    dialog.simulate_click(heading.center(), Modifiers::none());
    dialog.run_until_parked();
    let sorted = manager(&shell).get("sortColumn").cloned().unwrap_or_default();

    // Act — drag a column line
    let line = dialog.debug_bounds("manager-line-project").expect("the line after Project is drawn");
    let start = line.center();
    let width_before = manager(&shell).get("columnWidths").and_then(|widths| widths.get(0)).and_then(Value::as_f64).unwrap_or_default();
    dialog.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    dialog.run_until_parked();
    dialog.simulate_mouse_move(point(start.x + px(30.0), start.y), Some(MouseButton::Left), Modifiers::none());
    dialog.run_until_parked();
    dialog.simulate_mouse_up(point(start.x + px(30.0), start.y), MouseButton::Left, Modifiers::none());
    dialog.run_until_parked();
    let width_after = manager(&shell).get("columnWidths").and_then(|widths| widths.get(0)).and_then(Value::as_f64).unwrap_or_default();

    // Act — open a drop-down box list, choose the other configuration, then close the dialog with Esc
    let box_bounds = dialog.debug_bounds("manager-solution-configuration-box").expect("the configuration box is drawn");
    dialog.simulate_click(box_bounds.center(), Modifiers::none());
    dialog.run_until_parked();
    let list_open = manager_field(&shell, "managerList");
    let choice = dialog.debug_bounds("menu-choice-1").expect("the Release choice is drawn");
    dialog.simulate_click(choice.center(), Modifiers::none());
    dialog.run_until_parked();
    let after_choice = manager(&shell);
    let close = dialog.debug_bounds("dialog-button-Close").expect("Close is drawn");
    dialog.simulate_click(close.center(), Modifiers::none());
    shell.context.run_until_parked();
    let closed = manager_field(&shell, "isOpen");

    // Assert
    assert!(row1.top() > row0.top());
    assert_eq!(selected, json!(lib));
    let lib_row = after_toggle
        .get("rows")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("name") == Some(&json!("Lib"))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(lib_row.get("isBuilt"), Some(&json!(false)));
    assert_eq!(sorted, json!("configuration"));
    assert!(width_after > width_before + 10.0, "the column got wider: {width_before} -> {width_after}");
    assert_eq!(list_open, json!("solutionConfiguration"));
    assert_eq!(after_choice.get("managerList"), Some(&Value::Null));
    assert_eq!(after_choice.get("activeConfiguration"), Some(&json!("Release")));
    assert_eq!(closed_with_escape, json!(false));
    assert_eq!(closed, json!(false));
}

/// Covers BUILDCONFIG-040 to BUILDCONFIG-043: the New Configuration and New Platform dialogs draw their fields and lists, take typing and clicks, and close.
#[test]
fn new_dialogs_when_window_is_open_should_draw_take_input_and_close() {
    // Arrange
    let mut shell = standard_shell();
    let (_main, main_handle) = shell.open_window();
    shell.run("build.configuration-manager");
    let _manager = shell.dialog_window(main_handle);

    // Act — New Solution Configuration
    shell.run_with("build.manager-choose-solution-configuration", &CommandArguments::default().with("name", "<New...>"));
    let mut configuration_dialog = shell.last_dialog_window(main_handle);
    configuration_dialog.simulate_input("beta");
    configuration_dialog.run_until_parked();
    let typed = dialog_field(&shell, "newConfiguration", "name");
    let check = configuration_dialog.debug_bounds("new-configuration-create").expect("the Create check box is drawn");
    configuration_dialog.simulate_click(check.center(), Modifiers::none());
    configuration_dialog.run_until_parked();
    let unchecked = dialog_field(&shell, "newConfiguration", "createInProjects");
    let copy = configuration_dialog.debug_bounds("new-configuration-copy-box").expect("the copy box is drawn");
    configuration_dialog.simulate_click(copy.center(), Modifiers::none());
    configuration_dialog.run_until_parked();
    let release = configuration_dialog.debug_bounds("menu-choice-2").expect("the Release choice is drawn");
    configuration_dialog.simulate_click(release.center(), Modifiers::none());
    configuration_dialog.run_until_parked();
    let copy_from = dialog_field(&shell, "newConfiguration", "copyFrom");
    let ok = configuration_dialog.debug_bounds("dialog-button-OK").expect("OK is drawn");
    configuration_dialog.simulate_click(ok.center(), Modifiers::none());
    shell.context.run_until_parked();
    let after_configuration = configurations(&shell);

    // Act — New Solution Platform
    shell.run_with("build.manager-choose-solution-platform", &CommandArguments::default().with("name", "<New...>"));
    let mut platform_dialog = shell.last_dialog_window(main_handle);
    platform_dialog.simulate_input("risc");
    platform_dialog.run_until_parked();
    let platform_name = dialog_field(&shell, "newPlatform", "name");
    let arrow = platform_dialog.debug_bounds("new-platform-name-arrow").expect("the arrow is drawn");
    platform_dialog.simulate_click(arrow.center(), Modifiers::none());
    platform_dialog.run_until_parked();
    let first_choice = platform_dialog.debug_bounds("menu-choice-0").expect("a platform choice is drawn");
    platform_dialog.simulate_click(first_choice.center(), Modifiers::none());
    platform_dialog.run_until_parked();
    let chosen_name = dialog_field(&shell, "newPlatform", "name");
    let platform_copy = platform_dialog.debug_bounds("new-platform-copy-box").expect("the copy box is drawn");
    platform_dialog.simulate_click(platform_copy.center(), Modifiers::none());
    platform_dialog.run_until_parked();
    let platform_choice = platform_dialog.debug_bounds("menu-choice-1").expect("a copy choice is drawn");
    platform_dialog.simulate_click(platform_choice.center(), Modifiers::none());
    platform_dialog.run_until_parked();
    let platform_copy_from = dialog_field(&shell, "newPlatform", "copyFrom");
    platform_dialog.simulate_keystrokes("escape");
    shell.context.run_until_parked();
    let after_platform = manager(&shell);

    // Assert
    assert_eq!(typed, json!("beta"));
    assert_eq!(unchecked, json!(false));
    assert_eq!(copy_from, json!("Release"));
    assert_eq!(after_configuration.get("configurations"), Some(&json!(["Debug", "Release", "beta"])));
    assert_eq!(platform_name, json!("risc"));
    assert!(matches!(&chosen_name, Value::String(name) if name != "risc" && !name.is_empty()), "{chosen_name:?}");
    assert_eq!(platform_copy_from, json!("Any CPU"));
    assert_eq!(after_platform.get("openDialog"), Some(&Value::Null), "Esc closed the New Platform dialog");
}

/// Covers BUILDCONFIG-044 to BUILDCONFIG-046: the Edit dialog draws its list and buttons, selects a row, renames it inline, toggles the check box and closes.
#[test]
fn edit_dialog_when_window_is_open_should_draw_select_rename_and_close() {
    // Arrange
    let mut shell = standard_shell();
    let (_main, main_handle) = shell.open_window();
    shell.run("build.configuration-manager");
    let _manager = shell.dialog_window(main_handle);
    shell.run_with("build.manager-choose-solution-configuration", &CommandArguments::default().with("name", "<Edit...>"));
    let mut dialog = shell.last_dialog_window(main_handle);

    // Act
    let first = dialog.debug_bounds("edit-row-0").expect("the first name is drawn");
    let second = dialog.debug_bounds("edit-row-1").expect("the second name is drawn");
    dialog.simulate_click(second.center(), Modifiers::none());
    dialog.run_until_parked();
    let selected = dialog_field(&shell, "edit", "selected");
    let rename = dialog.debug_bounds("edit-rename").expect("Rename is drawn");
    dialog.simulate_click(rename.center(), Modifiers::none());
    dialog.run_until_parked();
    let is_renaming = dialog_field(&shell, "edit", "isRenaming");
    dialog.simulate_input("production");
    dialog.run_until_parked();
    dialog.simulate_keystrokes("enter");
    dialog.run_until_parked();
    let names = dialog_field(&shell, "edit", "names");
    let check = dialog.debug_bounds("edit-remove-from-projects").expect("the check box is drawn");
    dialog.simulate_click(check.center(), Modifiers::none());
    dialog.run_until_parked();
    let remove_from_projects = dialog_field(&shell, "edit", "removeFromProjects");
    let close = dialog.debug_bounds("dialog-button-Close").expect("Close is drawn");
    dialog.simulate_click(close.center(), Modifiers::none());
    shell.context.run_until_parked();
    let after_close = manager(&shell);

    // Assert
    assert!(second.top() > first.top());
    assert_eq!(selected, json!("Release"));
    assert_eq!(is_renaming, json!(true));
    assert_eq!(names, json!(["Debug", "production"]));
    assert_eq!(remove_from_projects, json!(true));
    assert_eq!(after_close.get("openDialog"), Some(&Value::Null));
    assert_eq!(after_close.get("edit"), Some(&Value::Null));
}

/// Asserts that `outcome` failed, naming `label` in the panic message.
fn assert_failed(outcome: &CommandOutcome, label: &str) {
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{label}: {outcome:?}");
}

/// Covers BUILDCONFIG-060, BUILDCONFIG-063, STARTBAR-042 and edge cases: without a solution the states show no solution's names and empty rows, and the
/// commands that need one fail.
#[test]
fn states_and_commands_when_no_solution_is_open_should_be_empty_or_fail() {
    // Arrange
    let host = FakeLanguageHost::default();
    let options = BuildOptions::with_connection(host.connector());
    let shell = BuildShell::with_options(host, options, "<Solution />").expect("the shell can be set up");

    // Act
    let configurations = configurations(&shell);
    let manager = manager(&shell);
    let failed: Vec<(&str, CommandOutcome)> =
        ["build.set-configuration", "build.set-platform", "build.configuration-list", "build.platform-list", "debug.start-list", "debug.linked-browsers-list"]
            .into_iter()
            .map(|command| (command, shell.run(command)))
            .collect();
    let closed: Vec<(&str, CommandOutcome)> = [
        "build.close-configuration-list",
        "build.close-platform-list",
        "debug.close-start-list",
        "debug.close-linked-browsers-list",
        "build.edit-close",
        "build.new-configuration-cancel",
        "build.new-platform-cancel",
    ]
    .into_iter()
    .map(|command| (command, shell.run(command)))
    .collect();

    // Assert
    assert_eq!(configurations.get("configurations"), Some(&json!([])));
    assert_eq!(configurations.get("platforms"), Some(&json!([])));
    assert_eq!(configurations.get("activeConfiguration"), Some(&Value::Null));
    assert_eq!(configurations.get("activePlatform"), Some(&Value::Null));
    assert_eq!(configurations.get("hasUnsavedChanges"), Some(&json!(false)));
    assert_eq!(manager.get("isOpen"), Some(&json!(false)));
    assert_eq!(manager.get("rows"), Some(&json!([])));
    assert_eq!(manager.get("rowCount"), Some(&json!(0)));
    assert_eq!(manager.get("selectedProject"), Some(&Value::Null));
    assert_eq!(manager.get("openDialog"), Some(&Value::Null));
    assert_eq!(manager.get("columnWidths").and_then(Value::as_array).map(Vec::len), Some(5));
    for (command, outcome) in failed {
        assert_failed(&outcome, command);
    }
    for (command, outcome) in closed {
        assert!(matches!(outcome, CommandOutcome::Completed), "{command}: {outcome:?}");
    }
}

/// Covers BUILDCONFIG-004, BUILDCONFIG-005, BUILDCONFIG-033, BUILDCONFIG-034, BUILDCONFIG-061, BUILDCONFIG-063, STARTBAR-040 and edge cases: missing
/// arguments are refused, dialogs that are not open refuse their commands, and the boxes' and start controls' lists toggle open and closed.
#[test]
#[expect(clippy::too_many_lines, reason = "the test checks every command with missing arguments and every list toggle in order")]
fn commands_when_arguments_or_dialogs_are_missing_should_fail_and_lists_should_toggle() {
    // Arrange
    let shell = standard_shell();
    let app = shell.path_of("App/App.csproj").to_string_lossy().into_owned();

    // Act — boxes, manager and lists
    let missing_name = (shell.run("build.set-configuration"), shell.run("build.set-platform"));
    let closed_manager = (
        run_with(&shell, "build.manager-select-project", &[("project", &app)]),
        shell.run("build.manager-open-solution-configuration-list"),
        shell.run("build.manager-open-solution-platform-list"),
        run_with(&shell, "build.manager-open-project-configuration-list", &[("project", &app)]),
        run_with(&shell, "build.manager-open-project-platform-list", &[("project", &app)]),
        run_with(&shell, "build.manager-choose-solution-configuration", &[("name", "Release")]),
        run_with(&shell, "build.manager-choose-solution-platform", &[("name", "x64")]),
        run_with(&shell, "build.manager-choose-project-configuration", &[("project", &app), ("name", "Release")]),
        run_with(&shell, "build.manager-choose-project-platform", &[("project", &app), ("name", "x64")]),
        run_with(&shell, "build.manager-sort-column", &[("column", "project")]),
        run_with(&shell, "build.manager-set-column-width", &[("column", "project"), ("width", "200")]),
    );
    let bad_arguments = (
        run_with(&shell, "build.manager-select-project", &[]),
        run_with(&shell, "build.manager-open-project-configuration-list", &[]),
        run_with(&shell, "build.manager-open-project-platform-list", &[]),
        run_with(&shell, "build.manager-choose-solution-configuration", &[]),
        run_with(&shell, "build.manager-choose-solution-platform", &[]),
        run_with(&shell, "build.manager-choose-project-configuration", &[]),
        run_with(&shell, "build.manager-choose-project-configuration", &[("project", &app)]),
        run_with(&shell, "build.manager-choose-project-platform", &[]),
        run_with(&shell, "build.manager-choose-project-platform", &[("project", &app)]),
        run_with(&shell, "build.manager-toggle-build", &[]),
        run_with(&shell, "build.manager-sort-column", &[]),
        run_with(&shell, "build.manager-set-column-width", &[]),
        run_with(&shell, "build.manager-set-column-width", &[("column", "project")]),
        run_with(&shell, "build.manager-set-column-width", &[("column", "project"), ("width", "abc")]),
        run_with(&shell, "build.manager-set-column-width", &[("column", "project"), ("width", "-1")]),
    );
    let toggled = (
        shell.run("build.configuration-list"),
        configurations(&shell).get("configurationListOpen").cloned(),
        shell.run("build.configuration-list"),
        configurations(&shell).get("configurationListOpen").cloned(),
        shell.run("build.close-configuration-list"),
        shell.run("build.platform-list"),
        configurations(&shell).get("platformListOpen").cloned(),
        shell.run("build.platform-list"),
        configurations(&shell).get("platformListOpen").cloned(),
        shell.run("build.close-platform-list"),
        shell.run("debug.start-list"),
        shell.run("debug.start-list"),
        shell.run("debug.close-start-list"),
        shell.run("debug.linked-browsers-list"),
        shell.run("debug.linked-browsers-list"),
        shell.run("debug.close-linked-browsers-list"),
    );

    // Assert
    for (label, outcome) in [("set configuration", &missing_name.0), ("set platform", &missing_name.1)] {
        assert_failed(outcome, label);
    }
    let closed_manager_labels = [
        "select project",
        "open solution configuration list",
        "open solution platform list",
        "open project configuration list",
        "open project platform list",
        "choose solution configuration",
        "choose solution platform",
        "choose project configuration",
        "choose project platform",
        "sort",
        "resize",
    ];
    for (label, outcome) in closed_manager_labels.into_iter().zip([
        &closed_manager.0,
        &closed_manager.1,
        &closed_manager.2,
        &closed_manager.3,
        &closed_manager.4,
        &closed_manager.5,
        &closed_manager.6,
        &closed_manager.7,
        &closed_manager.8,
        &closed_manager.9,
        &closed_manager.10,
    ]) {
        assert_failed(outcome, label);
    }
    let bad_argument_labels = [
        "select without project",
        "open project configuration without project",
        "open project platform without project",
        "choose solution configuration without name",
        "choose solution platform without name",
        "choose project configuration without both",
        "choose project configuration without name",
        "choose project platform without both",
        "choose project platform without name",
        "toggle without project",
        "sort without column",
        "resize without column",
        "resize without width",
        "resize with text width",
        "resize with negative width",
    ];
    for (label, outcome) in bad_argument_labels.into_iter().zip([
        &bad_arguments.0,
        &bad_arguments.1,
        &bad_arguments.2,
        &bad_arguments.3,
        &bad_arguments.4,
        &bad_arguments.5,
        &bad_arguments.6,
        &bad_arguments.7,
        &bad_arguments.8,
        &bad_arguments.9,
        &bad_arguments.10,
        &bad_arguments.11,
        &bad_arguments.12,
        &bad_arguments.13,
        &bad_arguments.14,
    ]) {
        assert_failed(outcome, label);
    }
    assert!(matches!(toggled.0, CommandOutcome::Completed) && toggled.1 == Some(json!(true)), "configuration list opens");
    assert!(matches!(toggled.2, CommandOutcome::Completed) && toggled.3 == Some(json!(false)), "configuration list toggles closed");
    assert!(matches!(toggled.4, CommandOutcome::Completed), "closing a closed list does nothing");
    assert!(matches!(toggled.5, CommandOutcome::Completed) && toggled.6 == Some(json!(true)), "platform list opens");
    assert!(matches!(toggled.7, CommandOutcome::Completed) && toggled.8 == Some(json!(false)), "platform list toggles closed");
    for (label, outcome) in [
        ("close platform list", &toggled.9),
        ("open start list", &toggled.10),
        ("toggle start list", &toggled.11),
        ("close start list", &toggled.12),
        ("open linked list", &toggled.13),
        ("toggle linked list", &toggled.14),
        ("close linked list", &toggled.15),
    ] {
        assert!(matches!(outcome, CommandOutcome::Completed), "{label}: {outcome:?}");
    }
}

/// Covers BUILDCONFIG-033, BUILDCONFIG-034, BUILDCONFIG-035, BUILDCONFIG-041, BUILDCONFIG-043, BUILDCONFIG-045, BUILDCONFIG-046, BUILDCONFIG-060,
/// BUILDCONFIG-061 and BUILDCONFIG-063: validation errors of the model commands, direct project commands, and every open list of the Configuration Manager.
#[test]
#[expect(clippy::too_many_lines, reason = "the test checks the validation errors of the model, dialog and manager list commands in order")]
fn model_and_dialog_commands_when_given_bad_input_should_fail_and_manager_lists_should_open() {
    // Arrange
    let shell = standard_shell();
    let app = shell.path_of("App/App.csproj").to_string_lossy().into_owned();

    // Act — model commands with bad arguments
    let model_errors = (
        run_with(&shell, "build.set-project-context", &[]),
        run_with(&shell, "build.set-project-context", &[("project", &app)]),
        run_with(&shell, "build.set-project-context", &[("project", &app), ("configuration", "Debug")]),
        run_with(&shell, "build.set-project-context", &[("project", &app), ("configuration", "Debug"), ("platform", "AnyCPU"), ("build", "maybe")]),
        run_with(
            &shell,
            "build.set-project-context",
            &[("project", "/missing/Missing.csproj"), ("configuration", "Debug"), ("platform", "AnyCPU"), ("build", "true")],
        ),
        run_with(&shell, "build.create-configuration", &[]),
        run_with(&shell, "build.create-configuration", &[("name", "Staging"), ("createInProjects", "maybe")]),
        run_with(&shell, "build.create-configuration", &[("name", "Debug")]),
        run_with(&shell, "build.create-platform", &[]),
        run_with(&shell, "build.create-platform", &[("name", "ARM64"), ("createInProjects", "maybe")]),
        run_with(&shell, "build.create-platform", &[("name", "x64")]),
        run_with(&shell, "build.rename-configuration", &[]),
        run_with(&shell, "build.rename-configuration", &[("oldName", "Debug")]),
        run_with(&shell, "build.rename-configuration", &[("oldName", "Nope"), ("name", "Dev")]),
        run_with(&shell, "build.rename-platform", &[]),
        run_with(&shell, "build.rename-platform", &[("oldName", "x64")]),
        run_with(&shell, "build.remove-configuration", &[]),
        run_with(&shell, "build.remove-configuration", &[("name", "Debug"), ("removeFromProjects", "maybe")]),
        run_with(&shell, "build.remove-configuration", &[("name", "Nope")]),
        run_with(&shell, "build.remove-platform", &[]),
        run_with(&shell, "build.remove-platform", &[("name", "x64"), ("removeFromProjects", "maybe")]),
        run_with(&shell, "build.remove-platform", &[("name", "Nope")]),
    );
    let direct_project = (
        run_with(&shell, "build.create-configuration", &[("name", "AppProfile"), ("project", &app), ("createInProjects", "false")]),
        run_with(&shell, "build.create-platform", &[("name", "ARM32"), ("project", &app), ("createInProjects", "false")]),
        run_with(&shell, "build.rename-platform", &[("oldName", "x64"), ("name", "AMD64"), ("project", &app)]),
    );

    // Act — dialog commands while no dialog is open
    let closed_dialog_errors = (
        shell.run("build.new-configuration-set-name"),
        run_with(&shell, "build.new-configuration-set-name", &[("value", "Staging")]),
        shell.run("build.new-platform-set-name"),
        run_with(&shell, "build.new-platform-set-name", &[("value", "ARM64")]),
        shell.run("build.new-configuration-set-copy-from"),
        run_with(&shell, "build.new-configuration-set-copy-from", &[("value", "Debug")]),
        shell.run("build.new-platform-set-copy-from"),
        run_with(&shell, "build.new-platform-set-copy-from", &[("value", "Any CPU")]),
        shell.run("build.new-configuration-set-create-project-configurations"),
        run_with(&shell, "build.new-configuration-set-create-project-configurations", &[("value", "maybe")]),
        run_with(&shell, "build.new-configuration-set-create-project-configurations", &[("value", "true")]),
        shell.run("build.new-platform-set-create-project-platforms"),
        run_with(&shell, "build.new-platform-set-create-project-platforms", &[("value", "maybe")]),
        run_with(&shell, "build.new-platform-set-create-project-platforms", &[("value", "true")]),
        shell.run("build.new-configuration-confirm"),
        shell.run("build.new-platform-confirm"),
        shell.run("build.edit-select"),
        run_with(&shell, "build.edit-select", &[("name", "Debug")]),
        shell.run("build.edit-start-rename"),
        shell.run("build.edit-set-name"),
        run_with(&shell, "build.edit-set-name", &[("value", "Dev")]),
        shell.run("build.edit-apply-rename"),
        shell.run("build.edit-cancel-rename"),
        shell.run("build.edit-set-remove-from-projects"),
        run_with(&shell, "build.edit-set-remove-from-projects", &[("value", "maybe")]),
        run_with(&shell, "build.edit-set-remove-from-projects", &[("value", "true")]),
        shell.run("build.edit-remove"),
    );

    // Act — an open Edit dialog and the Configuration Manager's lists
    shell.run("build.configuration-manager");
    run_with(&shell, "build.manager-choose-solution-configuration", &[("name", "<Edit...>")]);
    let edit_errors = (
        run_with(&shell, "build.edit-select", &[("name", "Nope")]),
        shell.run("build.edit-apply-rename"),
        run_with(&shell, "build.edit-set-name", &[("value", "Dev")]),
    );
    let edit_cancel = shell.run("build.edit-cancel-rename");
    let edit_close = shell.run("build.edit-close");
    run_with(&shell, "build.manager-choose-project-platform", &[("project", &app), ("name", "<Edit...>")]);
    let project_platform_edit =
        (dialog_in(&manager(&shell), "edit", "title"), dialog_in(&manager(&shell), "edit", "label"), dialog_in(&manager(&shell), "edit", "names"));
    shell.run("build.edit-close");
    let lists = (
        shell.run("build.manager-open-solution-configuration-list"),
        manager(&shell).get("managerList").cloned(),
        shell.run("build.manager-open-solution-platform-list"),
        manager(&shell).get("managerList").cloned(),
        run_with(&shell, "build.manager-open-project-configuration-list", &[("project", &app)]),
        manager(&shell).get("managerList").cloned(),
        run_with(&shell, "build.manager-open-project-platform-list", &[("project", &app)]),
        manager(&shell).get("managerList").cloned(),
        shell.run("build.manager-close-list"),
        manager(&shell).get("managerList").cloned(),
    );
    let choices = (
        run_with(&shell, "build.manager-choose-solution-platform", &[("name", "x64")]),
        run_with(&shell, "build.manager-choose-project-platform", &[("project", &app), ("name", "AMD64")]),
        run_with(&shell, "build.manager-choose-project-configuration", &[("project", &app), ("name", "Debug")]),
        run_with(&shell, "build.manager-toggle-build", &[]),
    );
    let state = manager(&shell);

    // Assert
    let model_error_labels = [
        "context without project",
        "context without configuration",
        "context without platform",
        "context bad bool",
        "context unknown project",
        "create config without name",
        "create config bad bool",
        "create config duplicate",
        "create platform without name",
        "create platform bad bool",
        "create platform duplicate",
        "rename config without old name",
        "rename config without name",
        "rename config unknown",
        "rename platform without old name",
        "rename platform without name",
        "remove config without name",
        "remove config bad bool",
        "remove config unknown",
        "remove platform without name",
        "remove platform bad bool",
        "remove platform unknown",
    ];
    let model_outcomes = [
        &model_errors.0,
        &model_errors.1,
        &model_errors.2,
        &model_errors.3,
        &model_errors.4,
        &model_errors.5,
        &model_errors.6,
        &model_errors.7,
        &model_errors.8,
        &model_errors.9,
        &model_errors.10,
        &model_errors.11,
        &model_errors.12,
        &model_errors.13,
        &model_errors.14,
        &model_errors.15,
        &model_errors.16,
        &model_errors.17,
        &model_errors.18,
        &model_errors.19,
        &model_errors.20,
        &model_errors.21,
    ];
    for (label, outcome) in model_error_labels.into_iter().zip(model_outcomes) {
        assert_failed(outcome, label);
    }
    for (label, outcome) in
        [("create project configuration", &direct_project.0), ("create project platform", &direct_project.1), ("rename project platform", &direct_project.2)]
    {
        assert!(matches!(outcome, CommandOutcome::Completed), "{label}: {outcome:?}");
    }
    let app_row = state
        .get("rows")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("name") == Some(&json!("App"))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(app_row.get("configurations"), Some(&json!(["Debug", "Release", "AppProfile"])));
    assert_eq!(app_row.get("platforms"), Some(&json!(["AnyCPU", "AMD64", "ARM32"])));
    assert_eq!(app_row.get("platform"), Some(&json!("AMD64")));
    let closed_dialog_labels = [
        "new configuration set name without value",
        "new configuration set name closed",
        "new platform set name without value",
        "new platform set name closed",
        "new configuration copy without value",
        "new configuration copy closed",
        "new platform copy without value",
        "new platform copy closed",
        "new configuration create without value",
        "new configuration create bad bool",
        "new configuration create closed",
        "new platform create without value",
        "new platform create bad bool",
        "new platform create closed",
        "new configuration confirm closed",
        "new platform confirm closed",
        "edit select without value",
        "edit select closed",
        "edit start rename closed",
        "edit set name without value",
        "edit set name closed",
        "edit apply rename closed",
        "edit cancel rename closed",
        "edit set remove without value",
        "edit set remove bad bool",
        "edit set remove closed",
        "edit remove closed",
    ];
    let closed_dialog_outcomes = [
        &closed_dialog_errors.0,
        &closed_dialog_errors.1,
        &closed_dialog_errors.2,
        &closed_dialog_errors.3,
        &closed_dialog_errors.4,
        &closed_dialog_errors.5,
        &closed_dialog_errors.6,
        &closed_dialog_errors.7,
        &closed_dialog_errors.8,
        &closed_dialog_errors.9,
        &closed_dialog_errors.10,
        &closed_dialog_errors.11,
        &closed_dialog_errors.12,
        &closed_dialog_errors.13,
        &closed_dialog_errors.14,
        &closed_dialog_errors.15,
        &closed_dialog_errors.16,
        &closed_dialog_errors.17,
        &closed_dialog_errors.18,
        &closed_dialog_errors.19,
        &closed_dialog_errors.20,
        &closed_dialog_errors.21,
        &closed_dialog_errors.22,
        &closed_dialog_errors.23,
        &closed_dialog_errors.24,
        &closed_dialog_errors.25,
        &closed_dialog_errors.26,
    ];
    for (label, outcome) in closed_dialog_labels.into_iter().zip(closed_dialog_outcomes) {
        assert_failed(outcome, label);
    }
    assert_failed(&edit_errors.0, "edit select unknown");
    assert_failed(&edit_errors.1, "apply rename without rename");
    assert_failed(&edit_errors.2, "set name without rename");
    assert!(matches!(edit_cancel, CommandOutcome::Completed), "{edit_cancel:?}");
    assert!(matches!(edit_close, CommandOutcome::Completed), "{edit_close:?}");
    assert_eq!(project_platform_edit, (json!("Edit Project Platforms"), json!("Platforms:"), json!(["AnyCPU", "AMD64", "ARM32"])));
    for (label, outcome) in [
        ("open solution configuration list", &lists.0),
        ("open solution platform list", &lists.2),
        ("open project configuration list", &lists.4),
        ("open project platform list", &lists.6),
        ("close list", &lists.8),
    ] {
        assert!(matches!(outcome, CommandOutcome::Completed), "{label}: {outcome:?}");
    }
    assert_eq!(lists.1, Some(json!("solutionConfiguration")));
    assert_eq!(lists.3, Some(json!("solutionPlatform")));
    assert_eq!(lists.5, Some(json!({"projectConfiguration": app})));
    assert_eq!(lists.7, Some(json!({"projectPlatform": app})));
    assert_eq!(lists.9, Some(Value::Null));
    for (label, outcome) in [("choose solution platform", &choices.0), ("choose project platform", &choices.1), ("choose project configuration", &choices.2)] {
        assert!(matches!(outcome, CommandOutcome::Completed), "{label}: {outcome:?}");
    }
    assert_failed(&choices.3, "toggle build without project");
    assert_eq!(state.get("activePlatform"), Some(&json!("x64")));
}

/// Covers BUILDCONFIG-031, BUILDCONFIG-035, BUILDCONFIG-040 to BUILDCONFIG-046: the Configuration Manager and the New and Edit dialogs handle their
/// keys, the slow second click, Enter and Esc, and the Remove question from the list.
#[test]
#[expect(clippy::too_many_lines, reason = "the test works the manager, New and Edit dialogs through their keys, slow click and question in order")]
fn dialogs_when_window_is_open_should_handle_keys_slow_clicks_and_the_remove_question() {
    // Arrange
    let mut shell = standard_shell();
    let (_main, main_handle) = shell.open_window();
    shell.run("build.configuration-manager");
    let mut manager_dialog = shell.dialog_window(main_handle);

    // Act — Configuration Manager keys: Down, Down, Up, Space and Tab
    manager_dialog.simulate_keystrokes("down");
    manager_dialog.run_until_parked();
    let first = manager_field(&shell, "selectedProject");
    manager_dialog.simulate_keystrokes("down");
    manager_dialog.run_until_parked();
    let second = manager_field(&shell, "selectedProject");
    manager_dialog.simulate_keystrokes("up");
    manager_dialog.run_until_parked();
    let back = manager_field(&shell, "selectedProject");
    manager_dialog.simulate_keystrokes("space");
    manager_dialog.run_until_parked();
    let app_built =
        manager(&shell).get("rows").and_then(Value::as_array).and_then(|rows| rows.first()).and_then(|row| row.get("isBuilt")).cloned().unwrap_or_default();
    manager_dialog.simulate_keystrokes("tab");
    manager_dialog.run_until_parked();
    manager_dialog.simulate_keystrokes("space");
    manager_dialog.run_until_parked();

    // Act — New Configuration: Tab to the copy box, Enter there does nothing, Shift+Tab back, type and Enter confirms
    shell.run_with("build.manager-choose-solution-configuration", &CommandArguments::default().with("name", "<New...>"));
    let mut configuration_dialog = shell.last_dialog_window(main_handle);
    configuration_dialog.simulate_keystrokes("tab");
    configuration_dialog.run_until_parked();
    configuration_dialog.simulate_keystrokes("enter");
    configuration_dialog.run_until_parked();
    let still_open = dialog_field(&shell, "newConfiguration", "title");
    configuration_dialog.simulate_keystrokes("shift-tab");
    configuration_dialog.run_until_parked();
    configuration_dialog.simulate_input("Staging");
    configuration_dialog.run_until_parked();
    let typed_name = dialog_field(&shell, "newConfiguration", "name");
    configuration_dialog.simulate_keystrokes("enter");
    shell.context.run_until_parked();
    let configurations_after = configurations(&shell);
    let new_configuration_closed = manager_field(&shell, "newConfiguration");

    // Act — New Platform: toggle the check box, Tab and Enter confirms
    shell.run_with("build.manager-choose-solution-platform", &CommandArguments::default().with("name", "<New...>"));
    let mut platform_dialog = shell.last_dialog_window(main_handle);
    platform_dialog.simulate_input("ARM64");
    platform_dialog.run_until_parked();
    let typed_platform = dialog_field(&shell, "newPlatform", "name");
    let create_check = platform_dialog.debug_bounds("new-platform-create").expect("the Create check box is drawn");
    platform_dialog.simulate_click(create_check.center(), Modifiers::none());
    platform_dialog.run_until_parked();
    let create_in_projects = dialog_field(&shell, "newPlatform", "createInProjects");
    platform_dialog.simulate_keystrokes("tab");
    platform_dialog.run_until_parked();
    platform_dialog.simulate_keystrokes("enter");
    shell.context.run_until_parked();
    let platforms_after = configurations(&shell);
    let new_platform_closed = manager_field(&shell, "newPlatform");

    // Act — Edit Solution Configurations: arrows move the selection, Space asks before removing, a slow second click renames
    shell.run_with("build.manager-choose-solution-configuration", &CommandArguments::default().with("name", "<Edit...>"));
    let mut edit_dialog = shell.last_dialog_window(main_handle);
    edit_dialog.simulate_keystrokes("up");
    edit_dialog.run_until_parked();
    let selected_up = dialog_field(&shell, "edit", "selected");
    edit_dialog.simulate_keystrokes("down");
    edit_dialog.run_until_parked();
    let selected_down = dialog_field(&shell, "edit", "selected");
    edit_dialog.simulate_keystrokes("tab");
    edit_dialog.run_until_parked();
    edit_dialog.simulate_keystrokes("shift-tab");
    edit_dialog.run_until_parked();
    edit_dialog.simulate_keystrokes("space");
    shell.context.run_until_parked();
    let question = shell.state("shell.question");
    let cancel = answer_question(&shell, "cancel");
    let edit_after_cancel = manager(&shell).get("edit").cloned().unwrap_or_default();
    let row0 = edit_dialog.debug_bounds("edit-row-0").expect("the first name is drawn");
    edit_dialog.simulate_click(row0.center(), Modifiers::none());
    edit_dialog.simulate_click(row0.center(), Modifiers::none());
    edit_dialog.run_until_parked();
    let slow_click = (dialog_field(&shell, "edit", "isRenaming"), dialog_field(&shell, "edit", "renameOriginal"));
    edit_dialog.simulate_input("Dev");
    edit_dialog.run_until_parked();
    edit_dialog.simulate_keystrokes("enter");
    edit_dialog.run_until_parked();
    let after_rename = dialog_field(&shell, "edit", "names");
    edit_dialog.simulate_keystrokes("f2");
    edit_dialog.run_until_parked();
    let f2_renaming = dialog_field(&shell, "edit", "isRenaming");
    edit_dialog.simulate_keystrokes("escape");
    edit_dialog.run_until_parked();
    let after_escape = (dialog_field(&shell, "edit", "isRenaming"), dialog_field(&shell, "edit", "names"), manager_field(&shell, "openDialog"));
    edit_dialog.simulate_keystrokes("escape");
    shell.context.run_until_parked();
    let edit_closed = manager_field(&shell, "edit");

    // Assert
    let app = shell.path_of("App").join("App.csproj").to_string_lossy().into_owned();
    let lib = shell.path_of("Lib").join("Lib.csproj").to_string_lossy().into_owned();
    assert_eq!((first, second, back), (json!(app), json!(lib), json!(app)));
    assert_eq!(app_built, json!(false), "Space switches the selected row's Build");
    assert_eq!(still_open, json!("New Solution Configuration"), "Enter on another control confirms as OK does, and the empty name is refused");
    assert_eq!(typed_name, json!("Staging"));
    assert!(
        configurations_after.get("configurations").and_then(Value::as_array).is_some_and(|names| names.contains(&json!("Staging"))),
        "{configurations_after}"
    );
    assert_eq!(new_configuration_closed, Value::Null);
    assert_eq!(typed_platform, json!("ARM64"), "the platform name was typed");
    assert_eq!(create_in_projects, json!(false), "the Create check box was switched off");
    assert_eq!(new_platform_closed, Value::Null, "the New Platform dialog closed");
    assert!(platforms_after.get("platforms").and_then(Value::as_array).is_some_and(|names| names.contains(&json!("ARM64"))), "{platforms_after}");
    assert_eq!(new_platform_closed, Value::Null);
    assert_eq!((selected_up, selected_down), (json!("Release"), json!("Staging")));
    assert_eq!(question.get("kind"), Some(&json!("build.remove-active-name")));
    assert!(matches!(cancel, CommandOutcome::Completed), "{cancel:?}");
    assert_eq!(edit_after_cancel.get("names"), Some(&json!(["Debug", "Release", "Staging"])), "Cancel keeps the name and the dialog");
    assert_eq!(slow_click, (json!(true), json!("Debug")));
    assert_eq!(after_rename, json!(["Dev", "Release", "Staging"]));
    assert_eq!(f2_renaming, json!(true));
    assert_eq!(
        after_escape,
        (json!(false), json!(["Dev", "Release", "Staging"]), Value::String("edit".to_owned())),
        "Esc in the rename box puts the name back"
    );
    assert_eq!(edit_closed, Value::Null);
}

/// Runs `id` with the name-and-value argument pairs as an AI agent does for whom Open Solutions is on.
fn run_as_an_agent(shell: &ConfigShell, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [OPEN_SOLUTIONS.name].into(), |agent_app| {
            CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)
        })
    });
    shell.context.run_until_parked();
    outcome
}

/// Returns whether `outcome` is a refusal that names the options window.
fn is_refused_for_the_options_window(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if message.contains("Options"))
}

/// Covers OPTIONS-005: while the options window is open, a command of an agent opens neither the Configuration Manager nor a dialog over it, and changes
/// nothing. The same commands of the user go on opening them.
#[test]
fn manager_commands_when_an_agent_runs_them_while_the_options_window_is_open_should_open_no_dialog() {
    // Arrange
    let shell = standard_shell();
    let dialogs = [
        ("build.manager-choose-solution-configuration", "<New...>"),
        ("build.manager-choose-solution-platform", "<New...>"),
        ("build.manager-choose-solution-configuration", "<Edit...>"),
        ("build.manager-choose-solution-platform", "<Edit...>"),
    ];
    let options = shell.run("tools.options");
    let closed = manager(&shell);

    // Act
    let manager_of_the_agent = run_as_an_agent(&shell, "build.configuration-manager", &[]);
    let after_the_agent = manager(&shell);
    let manager_of_the_user = shell.run("build.configuration-manager");
    let open = manager(&shell);
    let of_the_agent = dialogs.map(|(command, name)| (command, name, run_as_an_agent(&shell, command, &[("name", name)]), manager(&shell)));
    let of_the_user = run_with(&shell, "build.manager-choose-solution-configuration", &[("name", "<New...>")]);

    // Assert
    assert_eq!(options, CommandOutcome::Completed);
    assert!(is_refused_for_the_options_window(&manager_of_the_agent), "{manager_of_the_agent:?}");
    assert_eq!(after_the_agent, closed);
    assert_eq!((manager_of_the_user, open.get("isOpen")), (CommandOutcome::Completed, Some(&json!(true))));
    for (command, name, outcome, state) in of_the_agent {
        assert!(is_refused_for_the_options_window(&outcome), "{command} {name}: {outcome:?}");
        assert_eq!(state, open, "{command} {name}");
    }
    assert_eq!(of_the_user, CommandOutcome::Completed);
    assert_ne!(manager_field(&shell, "newConfiguration"), Value::Null, "the user gets the dialog");
}

/// Builds App in `configuration` in the active pair of `shell` and saves all, and returns whether everything was saved.
fn build_app_in(shell: &ConfigShell, configuration: &str) -> bool {
    let app = shell.path_of("App/App.csproj").to_string_lossy().into_owned();
    let arguments = [("project", app.as_str()), ("configuration", configuration), ("platform", "AnyCPU"), ("build", "true")];
    let changed = run_with(shell, "build.set-project-context", &arguments);
    let saved = shell.run("file.save-all");
    let is_done = shell.wait_until(|shell| configurations(shell).get("hasUnsavedChanges") == Some(&json!(false)));
    is_done && (changed, saved) == (CommandOutcome::Completed, CommandOutcome::Completed)
}

/// Covers BUILDCONFIG-055: when one project is built otherwise in one pair, one rule is written, and nothing else in the solution file changes.
#[test]
fn save_all_when_one_project_is_built_otherwise_should_write_one_rule() {
    // Arrange
    let shell = standard_shell();

    // Act
    let is_saved = build_app_in(&shell, "Release");

    // Assert
    let written = fs::read_to_string(shell.path_of("Shop.slnx")).expect("the solution file can be read");
    let app = "<Project Path=\"App/App.csproj\">\n    <BuildType Solution=\"Debug|Any CPU\" Project=\"Release\" />\n  </Project>";
    assert!(is_saved, "{}", shell.state("shell.status-bar"));
    assert_eq!(written, SOLUTION.replace("<Project Path=\"App/App.csproj\" />", app));
}

/// Covers BUILDCONFIG-053 and BUILDCONFIG-055: a name and a rule that another program has written since the solution was opened stay when something else is
/// changed.
#[test]
fn save_all_when_another_program_added_a_name_and_a_rule_should_keep_both() {
    // Arrange
    let shell = standard_shell();
    let path = shell.path_of("Shop.slnx");
    let lib = "<Project Path=\"Lib/Lib.csproj\">\n    <Build Solution=\"Release|x64\" Project=\"false\" />\n  </Project>";
    let name = "    <BuildType Name=\"Nightly\" />\n";
    let pulled = SOLUTION
        .replace("<Project Path=\"Lib/Lib.csproj\" />", lib)
        .replace("    <Platform Name=\"Any CPU\" />\n", &format!("{name}    <Platform Name=\"Any CPU\" />\n"));
    fs::write(&path, pulled).expect("the solution file can be written");

    // Act
    let is_saved = build_app_in(&shell, "Release");

    // Assert
    let written = fs::read_to_string(&path).expect("the solution file can be read");
    assert!(is_saved, "{}", shell.state("shell.status-bar"));
    assert!(written.contains("<BuildType Solution=\"Debug|Any CPU\" Project=\"Release\" />"), "{written}");
    assert!(written.contains(lib) && written.contains(name), "{written}");
}

/// Covers BUILDCONFIG-055: what counts as changed is what differs from the file as it was saved last, so a change that is taken back after a save is written.
#[test]
fn save_all_when_a_saved_change_is_taken_back_should_write_that() {
    // Arrange
    let shell = standard_shell();
    let was_saved = build_app_in(&shell, "Release");

    // Act
    let is_saved = build_app_in(&shell, "Debug");

    // Assert
    let written = fs::read_to_string(shell.path_of("Shop.slnx")).expect("the solution file can be read");
    assert!(was_saved && is_saved, "{}", shell.state("shell.status-bar"));
    assert!(!written.contains("Project=\"Release\""), "{written}");
}

/// Covers BUILDCONFIG-056: a solution or project file that is no valid one any more is not written, and the status bar names it and says why. The change stays
/// unsaved.
#[test]
fn save_all_when_a_file_is_no_valid_one_any_more_should_leave_it_and_say_why() {
    for (file, broken) in [("Shop.slnx", SOLUTION.replace("</Configurations>", "")), ("App/App.csproj", PROJECT.replacen("</PropertyGroup>", "", 1))] {
        // Arrange
        let shell = standard_shell();
        run_with(&shell, "build.create-configuration", &[("name", "Staging"), ("createInProjects", "true")]);
        let path = shell.path_of(file);
        fs::write(&path, &broken).expect("the file can be written");

        // Act
        shell.run("file.save-all");

        // Assert
        let is_told = |waiting: &ConfigShell| {
            let state = waiting.state("shell.status-bar");
            let text = state.get("text").and_then(Value::as_str).unwrap_or_default();
            text.contains(&format!("{} could not be saved: it is no valid", file.rsplit('/').next().unwrap_or(file)))
        };
        assert!(shell.wait_until(is_told), "case: {file}: {}", shell.state("shell.status-bar"));
        assert_eq!(fs::read_to_string(&path).expect("the file can be read"), broken, "case: {file}");
        assert_eq!(configurations(&shell).get("hasUnsavedChanges"), Some(&json!(true)), "case: {file}");
    }
}

/// Returns the text of a project file with the configurations `names`, a group for each of `groups`, and a condition with the function `contains`.
fn project_with_groups(names: &str, groups: &[(&str, &str)], contains: &str) -> String {
    let group = |(name, constant): &(&str, &str)| {
        format!(
            "  <PropertyGroup Condition=\" '$(Configuration)|$(Platform)'=='{name}|AnyCPU' \">\n    <DefineConstants>{constant}</DefineConstants>\n  </PropertyGroup>\n"
        )
    };
    let groups: String = groups.iter().map(group).collect();
    let item = format!("  <ItemGroup Condition=\"$(Configuration.Contains('{contains}'))\">\n    <None Include=\"a.txt\" />\n  </ItemGroup>\n");
    format!(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <Configurations>{names}</Configurations>\n    <Platforms>AnyCPU</Platforms>\n  </PropertyGroup>\n{groups}{item}</Project>\n"
    )
}

/// Renames the configuration `old` of the project App of `shell` to `new`.
fn rename_in_app(shell: &ConfigShell, old: &str, new: &str) -> CommandOutcome {
    let app = shell.path_of("App/App.csproj").to_string_lossy().into_owned();
    run_with(shell, "build.rename-configuration", &[("project", &app), ("oldName", old), ("name", new)])
}

/// Returns whether `shell` has saved everything within the time of a test.
fn save_everything(shell: &ConfigShell) -> bool {
    let saved = shell.run("file.save-all");
    saved == CommandOutcome::Completed && shell.wait_until(|shell| configurations(shell).get("hasUnsavedChanges") == Some(&json!(false)))
}

/// Covers BUILDCONFIG-055: the settings of a project's configuration go with it when it is renamed, also when it is renamed twice before one save.
#[test]
fn save_all_when_a_project_configuration_was_renamed_twice_should_rename_its_conditions() {
    // Arrange
    let before = project_with_groups("Debug;Release", &[("Debug", "D"), ("Release", "R")], "Bug");
    let shell = ConfigShell::new(SOLUTION, &[("App/App.csproj", &before), ("Lib/Lib.csproj", &before)], None);
    let renamed = [rename_in_app(&shell, "Release", "Test"), rename_in_app(&shell, "Test", "Live")];

    // Act
    let is_saved = save_everything(&shell);

    // Assert
    let read = |file: &str| fs::read_to_string(shell.path_of(file)).expect("the project file can be read");
    assert_eq!(renamed, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(is_saved, "{}", shell.state("shell.status-bar"));
    assert_eq!(read("App/App.csproj"), project_with_groups("Debug;Live", &[("Debug", "D"), ("Live", "R")], "Bug"));
    assert_eq!(read("Lib/Lib.csproj"), before);
}

/// Covers BUILDCONFIG-055: after two configurations of a project have swapped their names, each has the settings of the other, and a second save changes
/// nothing more.
#[test]
fn save_all_when_two_project_configurations_swapped_their_names_should_swap_their_conditions_once() {
    // Arrange
    let before = project_with_groups("Debug;Release", &[("Debug", "D"), ("Release", "R")], "Bug");
    let shell = ConfigShell::new(SOLUTION, &[("App/App.csproj", &before), ("Lib/Lib.csproj", &before)], None);
    for (old, new) in [("Debug", "Other"), ("Release", "Debug"), ("Other", "Release")] {
        rename_in_app(&shell, old, new);
    }
    let expected = project_with_groups("Debug;Release", &[("Release", "D"), ("Debug", "R")], "Bug");

    // Act
    let is_saved = save_everything(&shell);
    let first = fs::read_to_string(shell.path_of("App/App.csproj")).expect("the project file can be read");
    let is_built_otherwise = build_app_in(&shell, "Release");
    let second = fs::read_to_string(shell.path_of("App/App.csproj")).expect("the project file can be read");

    // Assert
    assert!(is_saved && is_built_otherwise, "{}", shell.state("shell.status-bar"));
    assert_eq!((first, second), (expected.clone(), expected));
}

/// Covers BUILDCONFIG-055: when a condition that Rustide does not change may still mean the old name, the file is saved and the status bar names it.
#[test]
fn save_all_when_a_condition_may_still_mean_the_old_name_should_say_so() {
    // Arrange
    let before = project_with_groups("Debug;Release", &[("Release", "R")], "Release");
    let shell = ConfigShell::new(SOLUTION, &[("App/App.csproj", &before), ("Lib/Lib.csproj", &before)], None);
    rename_in_app(&shell, "Release", "Live");

    // Act
    let is_saved = save_everything(&shell);

    // Assert
    let is_told = |waiting: &ConfigShell| {
        let state = waiting.state("shell.status-bar");
        let text = state.get("text").and_then(Value::as_str).unwrap_or_default();
        text.contains("App.csproj") && text.contains("may still mean the old name \"Release\"")
    };
    let written = fs::read_to_string(shell.path_of("App/App.csproj")).expect("the project file can be read");
    assert!(is_saved && shell.wait_until(is_told), "{}", shell.state("shell.status-bar"));
    assert_eq!(written, project_with_groups("Debug;Live", &[("Live", "R")], "Release"));
}

/// Covers BUILDCONFIG-055: whether a project is deployed goes with a renamed name of the solution, and stays with the old name when that was taken away and
/// another one was added.
#[test]
fn save_all_when_a_solution_configuration_was_renamed_should_rename_its_deploy_rules() {
    let deployed = "<Project Path=\"App/App.csproj\">\n    <Deploy Solution=\"Release|*\" />\n  </Project>";
    let solution = SOLUTION.replace("<Project Path=\"App/App.csproj\" />", deployed);
    let renaming: &[(&str, &[(&str, &str)])] = &[("build.rename-configuration", &[("oldName", "Release"), ("name", "Live")])];
    let replacing: &[(&str, &[(&str, &str)])] = &[
        ("build.remove-configuration", &[("name", "Release"), ("removeFromProjects", "false")]),
        ("build.create-configuration", &[("name", "Live"), ("createInProjects", "false")]),
    ];
    for (case, commands, expected) in [("renamed", renaming, "Live|*"), ("replaced", replacing, "Release|*")] {
        // Arrange
        let shell = ConfigShell::new(&solution, &[("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)], None);
        for (command, arguments) in commands {
            run_with(&shell, command, arguments);
            if shell.state("shell.question") != Value::Null {
                answer_question(&shell, "remove");
            }
        }

        // Act
        let is_saved = save_everything(&shell);

        // Assert
        let written = fs::read_to_string(shell.path_of("Shop.slnx")).expect("the solution file can be read");
        assert!(is_saved, "case: {case}: {}", shell.state("shell.status-bar"));
        assert!(written.contains("<BuildType Name=\"Live\" />"), "case: {case}: {written}");
        assert!(written.contains(&format!("<Deploy Solution=\"{expected}\" />")), "case: {case}: {written}");
    }
}
