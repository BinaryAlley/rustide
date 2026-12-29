//! The commands of the debug toolbar, the configuration boxes and the Configuration Manager, and what agents need for them.

use rustide_commands::{Command, CommandId, CommandParameter, ParameterKind};

use crate::build_menu::RUNS_PROGRAMS;

/// The parameter of a command that names a solution or project configuration or platform.
const NAME_PARAMETER: CommandParameter =
    CommandParameter { name: "name", description: "The name of the configuration or platform.", kind: ParameterKind::Text, is_required: true };

/// The optional parameter that names a project.
const PROJECT_PARAMETER: CommandParameter = CommandParameter {
    name: "project",
    description: "The absolute path of the project file; the solution when left out.",
    kind: ParameterKind::Path,
    is_required: false,
};

/// The parameter that says whether removing a name takes it out of projects that no longer use it.
const REMOVE_FROM_PROJECTS_PARAMETER: CommandParameter = CommandParameter {
    name: "removeFromProjects",
    description: "true to take the removed name out of the projects that no longer use it, false or left out to leave them alone.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// Opens the solution configuration list, or closes it when it is open (BUILDCONFIG-004).
pub(crate) const CONFIGURATION_LIST: CommandId = CommandId::new("build.configuration-list");
/// Closes the solution configuration list without a change (BUILDCONFIG-005).
pub(crate) const CLOSE_CONFIGURATION_LIST: CommandId = CommandId::new("build.close-configuration-list");
/// Opens the solution platform list, or closes it when it is open (BUILDCONFIG-004).
pub(crate) const PLATFORM_LIST: CommandId = CommandId::new("build.platform-list");
/// Closes the solution platform list without a change (BUILDCONFIG-005).
pub(crate) const CLOSE_PLATFORM_LIST: CommandId = CommandId::new("build.close-platform-list");
/// Chooses the active solution configuration (BUILDCONFIG-060).
pub(crate) const SET_CONFIGURATION: CommandId = CommandId::new("build.set-configuration");
/// Chooses the active solution platform (BUILDCONFIG-060).
pub(crate) const SET_PLATFORM: CommandId = CommandId::new("build.set-platform");
/// Opens the Configuration Manager dialog (BUILDCONFIG-030).
pub(crate) const CONFIGURATION_MANAGER: CommandId = CommandId::new("build.configuration-manager");
/// Closes the Configuration Manager dialog (BUILDCONFIG-036).
pub(crate) const CLOSE_CONFIGURATION_MANAGER: CommandId = CommandId::new("build.close-configuration-manager");
/// Selects a project row of the Configuration Manager's grid (BUILDCONFIG-031).
pub(crate) const MANAGER_SELECT_PROJECT: CommandId = CommandId::new("build.manager-select-project");
/// Opens the Configuration Manager's solution configuration box list (BUILDCONFIG-033, BUILDCONFIG-061).
pub(crate) const MANAGER_OPEN_SOLUTION_CONFIGURATION_LIST: CommandId = CommandId::new("build.manager-open-solution-configuration-list");
/// Opens the Configuration Manager's solution platform box list (BUILDCONFIG-033, BUILDCONFIG-061).
pub(crate) const MANAGER_OPEN_SOLUTION_PLATFORM_LIST: CommandId = CommandId::new("build.manager-open-solution-platform-list");
/// Opens a project row's configuration box list in the Configuration Manager (BUILDCONFIG-034, BUILDCONFIG-061).
pub(crate) const MANAGER_OPEN_PROJECT_CONFIGURATION_LIST: CommandId = CommandId::new("build.manager-open-project-configuration-list");
/// Opens a project row's platform box list in the Configuration Manager (BUILDCONFIG-034, BUILDCONFIG-061).
pub(crate) const MANAGER_OPEN_PROJECT_PLATFORM_LIST: CommandId = CommandId::new("build.manager-open-project-platform-list");
/// Closes the open list of the Configuration Manager without a choice (BUILDCONFIG-033, BUILDCONFIG-061).
pub(crate) const MANAGER_CLOSE_LIST: CommandId = CommandId::new("build.manager-close-list");
/// Chooses an entry of the Configuration Manager's solution configuration box (BUILDCONFIG-033).
pub(crate) const MANAGER_CHOOSE_SOLUTION_CONFIGURATION: CommandId = CommandId::new("build.manager-choose-solution-configuration");
/// Chooses an entry of the Configuration Manager's solution platform box (BUILDCONFIG-033).
pub(crate) const MANAGER_CHOOSE_SOLUTION_PLATFORM: CommandId = CommandId::new("build.manager-choose-solution-platform");
/// Chooses an entry of a project row's configuration box (BUILDCONFIG-034).
pub(crate) const MANAGER_CHOOSE_PROJECT_CONFIGURATION: CommandId = CommandId::new("build.manager-choose-project-configuration");
/// Chooses an entry of a project row's platform box (BUILDCONFIG-034).
pub(crate) const MANAGER_CHOOSE_PROJECT_PLATFORM: CommandId = CommandId::new("build.manager-choose-project-platform");
/// Switches a project's Build check in the Configuration Manager (BUILDCONFIG-035).
pub(crate) const MANAGER_TOGGLE_BUILD: CommandId = CommandId::new("build.manager-toggle-build");
/// Sorts the Configuration Manager's grid by a heading (BUILDCONFIG-031).
pub(crate) const MANAGER_SORT_COLUMN: CommandId = CommandId::new("build.manager-sort-column");
/// Sets how wide a column of the Configuration Manager's grid is (BUILDCONFIG-031).
pub(crate) const MANAGER_SET_COLUMN_WIDTH: CommandId = CommandId::new("build.manager-set-column-width");
/// Sets a project's configuration, platform and Build check for the active solution pair (BUILDCONFIG-061).
pub(crate) const SET_PROJECT_CONTEXT: CommandId = CommandId::new("build.set-project-context");
/// Adds a solution configuration, or a project's (BUILDCONFIG-041, BUILDCONFIG-043, BUILDCONFIG-061).
pub(crate) const CREATE_CONFIGURATION: CommandId = CommandId::new("build.create-configuration");
/// Renames a solution configuration, or a project's (BUILDCONFIG-045, BUILDCONFIG-061).
pub(crate) const RENAME_CONFIGURATION: CommandId = CommandId::new("build.rename-configuration");
/// Removes a solution configuration, or a project's (BUILDCONFIG-046, BUILDCONFIG-061).
pub(crate) const REMOVE_CONFIGURATION: CommandId = CommandId::new("build.remove-configuration");
/// Adds a solution platform, or a project's (BUILDCONFIG-041, BUILDCONFIG-043, BUILDCONFIG-061).
pub(crate) const CREATE_PLATFORM: CommandId = CommandId::new("build.create-platform");
/// Renames a solution platform, or a project's (BUILDCONFIG-045, BUILDCONFIG-061).
pub(crate) const RENAME_PLATFORM: CommandId = CommandId::new("build.rename-platform");
/// Removes a solution platform, or a project's (BUILDCONFIG-046, BUILDCONFIG-061).
pub(crate) const REMOVE_PLATFORM: CommandId = CommandId::new("build.remove-platform");
/// The New Configuration dialog's name box (BUILDCONFIG-040).
pub(crate) const NEW_CONFIGURATION_SET_NAME: CommandId = CommandId::new("build.new-configuration-set-name");
/// The New Configuration dialog's copy-from box (BUILDCONFIG-040).
pub(crate) const NEW_CONFIGURATION_SET_COPY_FROM: CommandId = CommandId::new("build.new-configuration-set-copy-from");
/// The New Configuration dialog's Create new project configurations check box (BUILDCONFIG-040).
pub(crate) const NEW_CONFIGURATION_SET_CREATE: CommandId = CommandId::new("build.new-configuration-set-create-project-configurations");
/// The New Configuration dialog's OK button (BUILDCONFIG-041).
pub(crate) const NEW_CONFIGURATION_CONFIRM: CommandId = CommandId::new("build.new-configuration-confirm");
/// The New Configuration dialog's Cancel button (BUILDCONFIG-040).
pub(crate) const NEW_CONFIGURATION_CANCEL: CommandId = CommandId::new("build.new-configuration-cancel");
/// The New Platform dialog's name box (BUILDCONFIG-042).
pub(crate) const NEW_PLATFORM_SET_NAME: CommandId = CommandId::new("build.new-platform-set-name");
/// The New Platform dialog's copy-from box (BUILDCONFIG-042).
pub(crate) const NEW_PLATFORM_SET_COPY_FROM: CommandId = CommandId::new("build.new-platform-set-copy-from");
/// The New Platform dialog's Create new project platforms check box (BUILDCONFIG-042).
pub(crate) const NEW_PLATFORM_SET_CREATE: CommandId = CommandId::new("build.new-platform-set-create-project-platforms");
/// The New Platform dialog's OK button (BUILDCONFIG-042).
pub(crate) const NEW_PLATFORM_CONFIRM: CommandId = CommandId::new("build.new-platform-confirm");
/// The New Platform dialog's Cancel button (BUILDCONFIG-042).
pub(crate) const NEW_PLATFORM_CANCEL: CommandId = CommandId::new("build.new-platform-cancel");
/// Selects a name in an Edit Configurations or Edit Platforms dialog (BUILDCONFIG-044).
pub(crate) const EDIT_SELECT: CommandId = CommandId::new("build.edit-select");
/// Renames the selected name: the Rename button, F2 and a slow second click (BUILDCONFIG-045).
pub(crate) const EDIT_START_RENAME: CommandId = CommandId::new("build.edit-start-rename");
/// Puts what was typed into the rename box (BUILDCONFIG-045).
pub(crate) const EDIT_SET_NAME: CommandId = CommandId::new("build.edit-set-name");
/// Applies the rename box: Enter or leaving it (BUILDCONFIG-045).
pub(crate) const EDIT_APPLY_RENAME: CommandId = CommandId::new("build.edit-apply-rename");
/// Puts the old name back: Esc in the rename box (BUILDCONFIG-045).
pub(crate) const EDIT_CANCEL_RENAME: CommandId = CommandId::new("build.edit-cancel-rename");
/// The Edit dialog's Remove button (BUILDCONFIG-046).
pub(crate) const EDIT_REMOVE: CommandId = CommandId::new("build.edit-remove");
/// The Edit dialog's check box about removing the name from projects (BUILDCONFIG-044).
pub(crate) const EDIT_SET_REMOVE_FROM_PROJECTS: CommandId = CommandId::new("build.edit-set-remove-from-projects");
/// The Edit dialog's Close button (BUILDCONFIG-044).
pub(crate) const EDIT_CLOSE: CommandId = CommandId::new("build.edit-close");
/// Opens the Start button's list, or closes it when it is open (STARTBAR-021, STARTBAR-040).
pub(crate) const START_LIST: CommandId = CommandId::new("debug.start-list");
/// Closes the Start button's list without a choice (STARTBAR-040).
pub(crate) const CLOSE_START_LIST: CommandId = CommandId::new("debug.close-start-list");
/// Opens the linked browsers button's list, or closes it when it is open (STARTBAR-031, STARTBAR-040).
pub(crate) const LINKED_BROWSERS_LIST: CommandId = CommandId::new("debug.linked-browsers-list");
/// Closes the linked browsers button's list without a choice (STARTBAR-040).
pub(crate) const CLOSE_LINKED_BROWSERS_LIST: CommandId = CommandId::new("debug.close-linked-browsers-list");
/// The startup item button: opens its list, or chooses the startup project (STARTBAR-001, STARTBAR-044).
pub(crate) const SELECT_STARTUP_ITEM: CommandId = CommandId::new("debug.select-startup-item");
/// Closes the startup item's list without a choice (STARTBAR-044).
pub(crate) const CLOSE_STARTUP_ITEM_LIST: CommandId = CommandId::new("debug.close-startup-item-list");
/// The Start button (STARTBAR-001).
pub(crate) const START: CommandId = CommandId::new("debug.start");
/// Lets the paused program run on (DEBUGRUN-075).
pub(crate) const CONTINUE: CommandId = CommandId::new("debug.continue");
/// Ends the program and the debugging session (DEBUGRUN-075).
pub(crate) const STOP_DEBUGGING: CommandId = CommandId::new("debug.stop-debugging");
/// Pauses the running program (DEBUGRUN-075).
pub(crate) const BREAK_ALL: CommandId = CommandId::new("debug.break-all");
/// Steps into a call, and without a session starts one that pauses at the program's first statement (DEBUGRUN-075).
pub(crate) const STEP_INTO: CommandId = CommandId::new("debug.step-into");
/// Steps over a call (DEBUGRUN-075).
pub(crate) const STEP_OVER: CommandId = CommandId::new("debug.step-over");
/// Steps out of the method (DEBUGRUN-075).
pub(crate) const STEP_OUT: CommandId = CommandId::new("debug.step-out");
/// Ends the session and starts its project again (DEBUGRUN-124).
pub(crate) const RESTART: CommandId = CommandId::new("debug.restart");
/// Brings the statement that the paused program runs next into view (DEBUGRUN-010, DEBUGRUN-046).
pub(crate) const SHOW_NEXT_STATEMENT: CommandId = CommandId::new("debug.show-next-statement");
/// Marks in the editor where the threads of the paused program are; it does nothing yet (DEBUGRUN-010).
pub(crate) const SHOW_THREADS_IN_SOURCE: CommandId = CommandId::new("debug.show-threads-in-source");
/// Opens the debug properties of the startup project; it does nothing yet (DEBUGRUN-012, DEBUGRUN-013).
pub(crate) const DEBUG_PROPERTIES: CommandId = CommandId::new("debug.debug-properties");
/// The Start Without Debugging button (STARTBAR-001).
pub(crate) const START_WITHOUT_DEBUGGING: CommandId = CommandId::new("debug.start-without-debugging");
/// The Hot Reload button (STARTBAR-001).
pub(crate) const HOT_RELOAD: CommandId = CommandId::new("debug.hot-reload");
/// The linked browsers button (STARTBAR-001).
pub(crate) const REFRESH_LINKED_BROWSERS: CommandId = CommandId::new("debug.refresh-linked-browsers");
/// The browser row of Start's list (STARTBAR-021, STARTBAR-040).
pub(crate) const SELECT_WEB_BROWSER: CommandId = CommandId::new("debug.select-web-browser");
/// The script debugging row of Start's list (STARTBAR-021, STARTBAR-040).
pub(crate) const TOGGLE_SCRIPT_DEBUGGING: CommandId = CommandId::new("debug.toggle-script-debugging");
/// The dashboard row of the linked browsers list (STARTBAR-031, STARTBAR-040).
pub(crate) const OPEN_LINKED_BROWSERS_DASHBOARD: CommandId = CommandId::new("debug.open-linked-browsers-dashboard");
/// The Enable Linked Browsers row (STARTBAR-031, STARTBAR-040).
pub(crate) const TOGGLE_LINKED_BROWSERS: CommandId = CommandId::new("debug.toggle-linked-browsers");
/// The Enable CSS Hot Reload row (STARTBAR-031, STARTBAR-040).
pub(crate) const TOGGLE_CSS_HOT_RELOAD: CommandId = CommandId::new("debug.toggle-css-hot-reload");
/// Configure Startup Projects... of the solution's context menu, shown in Start's list (STARTBAR-021).
pub(crate) const CONFIGURE_STARTUP_PROJECTS: CommandId = CommandId::new("solution-explorer.configure-startup-projects");

/// The parameters of the commands that set a solution or project's pair.
pub(crate) const SET_PAIR_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "name", description: "The name of the configuration or platform.", kind: ParameterKind::Text, is_required: true }];

/// The parameters of `build.set-project-context`.
pub(crate) const SET_PROJECT_CONTEXT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "project", description: "The absolute path of the project file.", kind: ParameterKind::Path, is_required: true },
    CommandParameter { name: "configuration", description: "The project's configuration.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "platform", description: "The project's platform.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "build",
        description: "true when the project takes part in a build of the active pair, false when not.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The parameters of the commands that create a configuration or platform.
pub(crate) const CREATE_PARAMETERS: &[CommandParameter] = &[
    NAME_PARAMETER,
    PROJECT_PARAMETER,
    CommandParameter {
        name: "copyFrom",
        description: "The configuration or platform to copy settings from; empty or left out to use the same names of the projects.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "createInProjects",
        description: "true to give each project that lacks the name a configuration or platform of that name, false or left out not to.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The parameters of the commands that rename a configuration or platform.
pub(crate) const RENAME_PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "oldName", description: "The name to change.", kind: ParameterKind::Text, is_required: true },
    NAME_PARAMETER,
    PROJECT_PARAMETER,
];

/// The parameters of the commands that remove a configuration or platform.
pub(crate) const REMOVE_PARAMETERS: &[CommandParameter] = &[NAME_PARAMETER, PROJECT_PARAMETER, REMOVE_FROM_PROJECTS_PARAMETER];

/// The parameters of the commands that choose a row of a manager drop-down box.
pub(crate) const CHOOSE_PROJECT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "project", description: "The absolute path of the project file.", kind: ParameterKind::Path, is_required: true },
    NAME_PARAMETER,
];

/// The parameters of a command with one text value.
pub(crate) const VALUE_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "value", description: "The value to set.", kind: ParameterKind::Text, is_required: true }];

/// The parameter of `build.manager-sort-column`: the column's id (`project`, `configuration`, `platform`, `build` or `deploy`).
pub(crate) const SORT_COLUMN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column to sort by: project, configuration, platform, build or deploy.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The parameters of `build.manager-set-column-width`.
pub(crate) const SET_COLUMN_WIDTH_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "column",
        description: "The column to resize: project, configuration, platform, build or deploy.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter { name: "width", description: "The new width in logical pixels.", kind: ParameterKind::Text, is_required: true },
];

/// The parameter of `debug.select-startup-item`.
const STARTUP_ITEM_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "project",
    description: "The absolute path of the project file to choose as the startup project; left out to open the list, or to close it when it is open.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The parameter of the commands that start a program (SECTX-045).
const START_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "project",
    description: "The absolute path of the project file to start, which does not change what the startup item is; the startup item is started when it is left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// Returns the command for the startup item (STARTBAR-001, STARTBAR-044).
pub(crate) fn startup_item_command() -> Command {
    Command::new(SELECT_STARTUP_ITEM, "Startup Item").with_parameters(STARTUP_ITEM_PARAMETERS)
}

/// Returns the command for Start (STARTBAR-001, DEBUGRUN-075).
pub(crate) fn start_command() -> Command {
    Command::new(START, "Start").with_shortcut("F5").with_icon("start").with_parameters(START_PARAMETERS).with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Continue (DEBUGRUN-075).
pub(crate) fn continue_command() -> Command {
    Command::new(CONTINUE, "Continue").with_icon("start").with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Stop Debugging (DEBUGRUN-075).
pub(crate) fn stop_debugging_command() -> Command {
    Command::new(STOP_DEBUGGING, "Stop Debugging").with_shortcut("Shift+F5").with_icon("stop-debugging").with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Break All (DEBUGRUN-075).
pub(crate) fn break_all_command() -> Command {
    Command::new(BREAK_ALL, "Break All").with_shortcut("Ctrl+Alt+Break").with_icon("break-all").with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Step Into (DEBUGRUN-075).
pub(crate) fn step_into_command() -> Command {
    Command::new(STEP_INTO, "Step Into").with_shortcut("F11").with_icon("step-into").with_parameters(START_PARAMETERS).with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Step Over (DEBUGRUN-075).
pub(crate) fn step_over_command() -> Command {
    Command::new(STEP_OVER, "Step Over").with_shortcut("F10").with_icon("step-over").with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Step Out (DEBUGRUN-075).
pub(crate) fn step_out_command() -> Command {
    Command::new(STEP_OUT, "Step Out").with_shortcut("Shift+F11").with_icon("step-out").with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Restart (DEBUGRUN-124).
pub(crate) fn restart_command() -> Command {
    Command::new(RESTART, "Restart").with_shortcut("Ctrl+Shift+F5").with_icon("restart-debugging").with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Start Without Debugging (STARTBAR-001, STARTBAR-022).
pub(crate) fn start_without_debugging_command() -> Command {
    Command::new(START_WITHOUT_DEBUGGING, "Start Without Debugging")
        .with_shortcut("Ctrl+F5")
        .with_icon("start-without-debugging")
        .with_parameters(START_PARAMETERS)
        .with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Hot Reload, which is not implemented yet (STARTBAR-001).
pub(crate) fn hot_reload_command() -> Command {
    Command::new(HOT_RELOAD, "Hot Reload").with_shortcut("Alt+F10").with_icon("hot-reload").with_agent_access(RUNS_PROGRAMS)
}

/// Returns the command for Linked Browsers, which is not implemented yet (STARTBAR-001).
pub(crate) fn linked_browsers_command() -> Command {
    Command::new(REFRESH_LINKED_BROWSERS, "Linked Browsers").with_shortcut("Ctrl+Alt+Enter").with_icon("refresh").with_agent_access(RUNS_PROGRAMS)
}
