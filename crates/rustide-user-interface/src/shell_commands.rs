//! The shell's own commands and the main menus (MENUBAR-001, MENUBAR-020, MENUBAR-022).

use std::{path::PathBuf, rc::Rc};

use gpui::{App, Entity, SharedString};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, CommandParameter, MenuItem, ParameterKind, PermissionNeed};

use crate::{
    CommandDispatcher, CommandHandler, DocumentWell, EXIT_RUSTIDE, FileAccess, NAVIGATE_BACKWARD, NAVIGATE_FORWARD, NAVIGATION_HISTORY_LIST, NEW_PROJECT,
    NEW_PROJECT_LIST, NavigationService, OPEN_FILE, OPEN_SOLUTIONS, PathDialog, RUN_PROGRAMS, SAVE, SAVE_ALL, SelectedKind, SolutionService, StatusMessage,
    ToolbarButton, ToolbarItem, TopLevelMenu, active_document,
    agent_permissions::register_agent_permissions,
    document_commands::register_document_commands,
    document_well_settings::register_document_well_settings,
    edit_menu::{edit_menu, register_edit_menu_commands},
    environment_settings::register_environment_settings,
    menu_group::{has_submenu_rows, set_submenu_visibility},
    message_place::register_message_commands,
    navigation_commands::register_navigation_commands,
    new_project_commands::{NewProjectList, register_new_project_commands},
    options_commands::register_options_commands,
    options_window::OptionsWindow,
    question_commands::register_question_commands,
    recent_solutions::{RECENT_SOLUTIONS_MENU, register_recent_solutions},
    recovery_commands::{RECOVER_UNSAVED_WORK, register_recovery_commands},
    recovery_settings::register_recovery_settings,
    solution_documents::register_solution_documents,
    solution_during_session::{check_no_program_is_debugged, keep_solution_from_shell_commands},
    stopping_before_closing::{close_solution_or_ask_to_stop, exit_or_ask_to_stop, register_stopping_questions},
    toolbars_menu::register_toolbars_menu,
    tools_menu::{register_tools_menu_commands, tools_menu},
    undo_commands::{register_undo_commands, undo_toolbar_group},
};

/// File > Open > Project/Solution...
pub const OPEN_PROJECT_SOLUTION: CommandId = CommandId::new("file.open-project-solution");

/// File > Close Solution.
const CLOSE_SOLUTION: CommandId = CommandId::new("file.close-solution");

/// File > Exit: quits, asking first whether to save documents with unsaved changes (EDITOR-121).
pub(crate) const EXIT: CommandId = CommandId::new("file.exit");

/// The inputs of File > Open > Project/Solution...: without a path it asks for one with the platform's dialog.
const OPEN_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "path", description: "The absolute path of the .sln or .slnx file to open.", kind: ParameterKind::Path, is_required: false }];

/// What agents need to open a solution, a folder or anything else that can run commands when it is opened, and to close it.
const OPEN_ACCESS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)]);

/// What agents need to close the program.
const EXIT_ACCESS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&EXIT_RUSTIDE)]);

/// The shell's commands that do nothing yet: identifier, label, shortcut text and icon.
const NOT_IMPLEMENTED: [(&str, &str, Option<&str>, Option<&str>); 12] = [
    ("file.open-folder", "Folder...", Some("Ctrl+Shift+Alt+O"), Some("folder-open")),
    ("file.open-workspace", "Workspace...", None, Some("folder-open")),
    ("file.open-web-site", "Web Site...", Some("Shift+Alt+O"), Some("web-root-folder")),
    ("file.clone-repository", "Clone Repository...", None, Some("clone-repository")),
    ("file.start-window", "Start Window", None, None),
    ("file.close", "Close", None, None),
    ("file.save-as", "Save As...", None, None),
    ("file.page-setup", "Page Setup...", None, None),
    ("file.print", "Print...", Some("Ctrl+P"), None),
    ("file.account-settings", "Account Settings...", None, None),
    ("window.search", "Search", None, Some("search")),
    ("window.tab-well-options", "Tab Well Options", None, Some("gear")),
];

/// File > Add, which is there only while a solution is open (MENUBAR-021).
const ADD_MENU: &str = "Add";

/// View > Find Results, whose rows the feature that has windows with results gives. It is there only while there are such windows (MENUBAR-055).
const FIND_RESULTS_MENU: &str = "Find Results";

/// The commands of the File menu that do something with the active document, and are disabled while there is none (MENUBAR-021).
const NEEDS_DOCUMENT: [&str; 4] = ["file.close", "file.save-as", "file.page-setup", "file.print"];

/// The View menu's commands that do nothing without the feature that brings them (MENUBAR-024): identifier, label, shortcut
/// text and icon. Each is a placeholder, which the command that a feature registers, such as with its tool window, replaces.
const VIEW_NOT_IMPLEMENTED: [(&str, &str, Option<&str>, Option<&str>); 26] = [
    (VIEW_SOLUTION_EXPLORER.as_str(), "Solution Explorer", Some("Ctrl+W, S"), Some("solution")),
    ("view.open", "Open", None, None),
    ("view.open-with", "Open With...", None, None),
    ("view.git-changes", "Git Changes", Some("Ctrl+0, Ctrl+G"), None),
    ("view.git-repository", "Git Repository", Some("Ctrl+0, Ctrl+R"), Some("view-history")),
    ("view.server-explorer", "Server Explorer", Some("Ctrl+W, L"), None),
    ("view.test-explorer", "Test Explorer", Some("Ctrl+E, T"), None),
    ("view.bookmark-window", "Bookmark Window", Some("Ctrl+W, B"), None),
    ("view.call-hierarchy", "Call Hierarchy", Some("Ctrl+W, K"), None),
    ("view.class-view", "Class View", Some("Ctrl+W, C"), None),
    ("view.code-definition-window", "Code Definition Window", Some("Ctrl+W, D"), None),
    ("view.object-browser", "Object Browser", Some("Ctrl+W, J"), None),
    ("view.error-list", "Error List", Some("Ctrl+W, E"), None),
    ("view.output", "Output", Some("Ctrl+W, O"), None),
    ("view.task-list", "Task List", Some("Ctrl+W, T"), None),
    ("view.toolbox", "Toolbox", Some("Ctrl+W, X"), None),
    ("view.notifications", "Notifications", Some("Ctrl+\\, Ctrl+N"), None),
    ("view.terminal", "Terminal", Some("Ctrl+`"), None),
    ("view.containers", "Containers", Some("Ctrl+K, Ctrl+O"), Some("containers")),
    ("view.code-coverage", "Code Coverage", None, None),
    ("view.full-screen", "Full Screen", Some("Shift+Alt+Enter"), None),
    ("view.all-windows", "All Windows", Some("Shift+Alt+M"), None),
    ("view.next-task", "Next Task", None, None),
    ("view.previous-task", "Previous Task", None, None),
    ("view.properties-window", "Properties Window", Some("Ctrl+W, P"), Some("wrench")),
    ("view.property-pages", "Property Pages", Some("Shift+F4"), None),
];

/// View > Solution Explorer: registered by the Solution Explorer with its tool window (MENUBAR-027).
const VIEW_SOLUTION_EXPLORER: CommandId = CommandId::new("view.solution-explorer");

/// Registers the shell's commands, whose handlers act on `solution` and on the open `documents`, the permissions that agents need for
/// dangerous commands, the settings of the document well, whose tabs take their colors from now on as the settings say, and the settings of the menu strip
/// and the tooltips.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or settings is already registered, and [`CommandError::DuplicatePermission`] when one of the
/// permissions is.
pub fn register_shell_commands(app: &mut App, solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    SolutionService::set_main(app, solution);
    register_question_commands(app)?;
    register_new_project_commands(app)?;
    register_document_commands(app, documents)?;
    register_document_well_settings(app)?;
    register_environment_settings(app)?;
    register_solution_documents(app)?;
    register_recovery_settings(app)?;
    register_recovery_commands(app)?;
    documents.update(app, |well, context| well.color_tabs(solution, context));
    register_navigation_commands(app, documents)?;
    register_message_commands(app, documents)?;
    register_agent_permissions(app)?;
    register_undo_commands(app, documents)?;
    register_edit_menu_commands(app)?;
    register_options_commands(app)?;
    register_tools_menu_commands(app)?;
    register_toolbars_menu(app)?;
    register_recent_solutions(app, solution, OPEN_ACCESS)?;
    let open_solution = solution.clone();
    let open: CommandHandler = Rc::new(move |arguments, handler_app| {
        if let Some(path) = arguments.get("path") {
            return open_solution_at(&open_solution, PathBuf::from(path), handler_app);
        }
        prompt_and_open(&open_solution, handler_app)
    });
    register_stopping_questions(app)?;
    let close_solution = solution.clone();
    let close: CommandHandler = Rc::new(move |_, handler_app| close_solution_or_ask_to_stop(&close_solution, handler_app));
    let exit_documents = documents.clone();
    let exit: CommandHandler = Rc::new(move |_, handler_app| exit_or_ask_to_stop(&exit_documents, handler_app));
    CommandDispatcher::register(
        app,
        Command::new(OPEN_PROJECT_SOLUTION, "Project/Solution...")
            .with_shortcut("Ctrl+Shift+O")
            .with_icon("solution")
            .with_parameters(OPEN_PARAMETERS)
            .with_agent_access(OPEN_ACCESS),
        Some(open),
    )?;
    CommandDispatcher::register(app, Command::new(CLOSE_SOLUTION, "Close Solution").with_agent_access(OPEN_ACCESS), Some(close))?;
    CommandDispatcher::register(app, Command::new(EXIT, "Exit").with_shortcut("Alt+F4").with_agent_access(EXIT_ACCESS), Some(exit))?;
    for (id, label, shortcut, icon) in NOT_IMPLEMENTED.into_iter().chain(VIEW_NOT_IMPLEMENTED) {
        let mut command = Command::new(CommandId::new(id), label).with_agent_access(placeholder_access(id));
        if let Some(shortcut) = shortcut {
            command = command.with_shortcut(shortcut);
        }
        if let Some(icon) = icon {
            command = command.with_icon(icon);
        }
        CommandDispatcher::register_placeholder(app, command)?;
    }
    keep_solution_from_shell_commands(app);
    follow_what_is_open(app, solution);
    StatusMessage::set(app, StatusMessage::READY);
    Ok(())
}

/// Makes the rows of the File and View menus go by what is open and by what is selected in the tool window in use (MENUBAR-021, MENUBAR-024).
fn follow_what_is_open(app: &mut App, solution: &Entity<SolutionService>) {
    for id in NEEDS_DOCUMENT {
        CommandDispatcher::set_enablement(app, CommandId::new(id), Rc::new(|enabled_app| active_document(enabled_app).is_some()));
    }
    let open_solution = solution.clone();
    // Closing a solution that is still being opened stops that.
    let can_close = move |enabled_app: &App| {
        let service = open_solution.read(enabled_app);
        service.session().is_some() || service.is_loading()
    };
    CommandDispatcher::set_enablement(app, CLOSE_SOLUTION, Rc::new(can_close));
    set_submenu_visibility(app, FIND_RESULTS_MENU, Rc::new(|listed_app| has_submenu_rows(FIND_RESULTS_MENU, listed_app)));
    for id in ["view.open", "view.open-with"] {
        CommandDispatcher::set_visibility(app, CommandId::new(id), Rc::new(SelectedKind::is_about_file));
    }
    CommandDispatcher::set_enablement(
        app,
        CommandId::new("view.property-pages"),
        Rc::new(|enabled_app| SelectedKind::current(enabled_app) == Some(SelectedKind::Project)),
    );
    let with_solution = solution.clone();
    set_submenu_visibility(app, ADD_MENU, Rc::new(move |listed_app| with_solution.read(listed_app).session().is_some()));
}

/// Opens the solution at `path`, unless it is closed to the agent that wants it (GITBASE-098, MCPOPTIONS-054). [`SolutionService::open`] also follows links,
/// and says in the status bar when one leads to a closed folder. A dialog or a look at the disk can come before this, so a debugging session that began
/// meanwhile is noticed here (DEBUGRUN-080).
///
/// # Errors
///
/// Returns why an agent may not open it, or that a program is being debugged.
pub(crate) fn open_solution_at(solution: &Entity<SolutionService>, path: PathBuf, app: &mut App) -> Result<(), String> {
    check_no_program_is_debugged(app)?;
    FileAccess::now(app).check(&path, None)?;
    solution.update(app, |service, context| service.open(path, context));
    Ok(())
}

/// Asks for a solution with the platform's open dialog and opens the one chosen, for whoever wanted the dialog.
///
/// # Errors
///
/// Returns that an agent wants the dialog while the options window is open (OPTIONS-005).
fn prompt_and_open(solution: &Entity<SolutionService>, app: &mut App) -> Result<(), String> {
    OptionsWindow::check_may_open_dialog(CommandDispatcher::origin(app), app)?;
    let chosen_solution = solution.clone();
    PathDialog::File("Open").ask(app, move |path, open_app| open_solution_at(&chosen_solution, path, open_app));
    Ok(())
}

/// Returns what agents need for the shell's placeholder `id` (ADR 0006).
fn placeholder_access(id: &str) -> AgentAccess {
    match id {
        "file.open-folder" | "file.open-workspace" | "file.open-web-site" => OPEN_ACCESS,
        "view.terminal" => AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]),
        _ => AgentAccess::Harmless,
    }
}

/// Returns the menu strip's menus with the shell's own rows. A menu with no rows here is filled by features ([`crate::MenuGroup`]).
pub fn main_menus() -> Vec<TopLevelMenu> {
    let command = |id: &'static str| MenuItem::Command(CommandId::new(id));
    let submenu = |label: &'static str, items: Vec<MenuItem>| MenuItem::Submenu { label, items };
    let file = vec![
        submenu("New", vec![MenuItem::Command(NEW_PROJECT)]),
        submenu(
            "Open",
            vec![
                MenuItem::Command(OPEN_PROJECT_SOLUTION),
                command("file.open-folder"),
                command("file.open-workspace"),
                command("file.open-web-site"),
                MenuItem::Separator,
                MenuItem::Command(OPEN_FILE),
            ],
        ),
        command("file.clone-repository"),
        command("file.start-window"),
        MenuItem::Separator,
        submenu(ADD_MENU, Vec::new()),
        MenuItem::Separator,
        command("file.close"),
        MenuItem::Command(CLOSE_SOLUTION),
        MenuItem::Separator,
        MenuItem::Command(SAVE),
        command("file.save-as"),
        MenuItem::Command(SAVE_ALL),
        MenuItem::Command(RECOVER_UNSAVED_WORK),
        MenuItem::Separator,
        command("file.page-setup"),
        command("file.print"),
        MenuItem::Separator,
        command("file.account-settings"),
        MenuItem::Separator,
        submenu("Recent Files", Vec::new()),
        submenu(RECENT_SOLUTIONS_MENU, Vec::new()),
        MenuItem::Separator,
        submenu("Move into", Vec::new()),
        MenuItem::Separator,
        MenuItem::Command(EXIT),
    ];
    let mut menus = vec![
        TopLevelMenu { label: "File", items: file },
        TopLevelMenu { label: "Edit", items: edit_menu() },
        TopLevelMenu { label: "View", items: view_menu() },
    ];
    for label in ["Git", "Project", "Build", "Debug", "Test", "Analyze", "Tools", "Extensions", "Window", "Help"] {
        menus.push(TopLevelMenu { label, items: if label == "Tools" { tools_menu() } else { Vec::new() } });
    }
    menus
}

/// Returns the shell's own groups of the main window's toolbar row as they are now, left to right (MAINWIN-013), without the
/// groups that features add ([`crate::ToolbarGroup`]): Navigate Backward with its history list and Navigate Forward
/// (NAVHIST-001, NAVHIST-006), then the file commands (FILECMD-001 to FILECMD-004), then Undo
/// and Redo (MAINWIN-045).
pub fn main_toolbar(app: &App) -> Vec<ToolbarItem> {
    let is_history_list_open = NavigationService::global(app).is_some_and(|navigation| navigation.read(app).is_list_open());
    let mut items = vec![
        ToolbarItem::Button(
            ToolbarButton::new(NAVIGATE_BACKWARD, "navigate-backward", "Navigate Backward (Ctrl+-)")
                .with_disabled_icon("navigate-backward-disabled")
                .with_drop_down_command(NAVIGATION_HISTORY_LIST)
                .drop_down_open(is_history_list_open)
                .with_row_height(),
        ),
        ToolbarItem::Button(
            ToolbarButton::new(NAVIGATE_FORWARD, "navigate-forward", "Navigate Forward (Ctrl+Shift+-)")
                .with_disabled_icon("navigate-forward-disabled")
                .with_row_height(),
        ),
        ToolbarItem::Separator,
        ToolbarItem::Button(
            ToolbarButton::new(NEW_PROJECT, "new-project", "New Project (Ctrl+Shift+N)")
                .with_drop_down_menu(NEW_PROJECT_LIST, NewProjectList::rows())
                .drop_down_open(NewProjectList::is_open(app))
                .with_row_height(),
        ),
        ToolbarItem::Button(ToolbarButton::new(OPEN_FILE, "open-file", "Open File (Ctrl+O)").with_row_height()),
        ToolbarItem::Button(ToolbarButton::new(SAVE, "save", command_tooltip(SAVE, app)).with_disabled_icon("save-disabled").with_row_height()),
        ToolbarItem::Button(ToolbarButton::new(SAVE_ALL, "save-all", command_tooltip(SAVE_ALL, app)).with_disabled_icon("save-all-disabled").with_row_height()),
        ToolbarItem::Separator,
    ];
    items.extend(undo_toolbar_group(app));
    items
}

/// Returns the tooltip of a toolbar button named like its menu row: the label the command `id` has now, and its shortcut in
/// parentheses when it has one (MAINWIN-042, FILECMD-004).
pub fn command_tooltip(id: CommandId, app: &App) -> SharedString {
    let label = CommandDispatcher::label(app, id);
    match CommandDispatcher::command(app, id).and_then(|command| command.shortcut) {
        Some(shortcut) => format!("{label} ({shortcut})").into(),
        None => label,
    }
}

/// Returns the View menu (MENUBAR-024).
fn view_menu() -> Vec<MenuItem> {
    let command = |id: &'static str| MenuItem::Command(CommandId::new(id));
    let submenu = |label: &'static str| MenuItem::Submenu { label, items: Vec::new() };
    vec![
        command("view.open"),
        command("view.open-with"),
        MenuItem::Separator,
        MenuItem::Command(VIEW_SOLUTION_EXPLORER),
        command("view.git-changes"),
        command("view.git-repository"),
        command("view.server-explorer"),
        command("view.test-explorer"),
        MenuItem::Separator,
        command("view.bookmark-window"),
        command("view.call-hierarchy"),
        command("view.class-view"),
        command("view.code-definition-window"),
        command("view.object-browser"),
        MenuItem::Separator,
        command("view.error-list"),
        command("view.output"),
        command("view.task-list"),
        command("view.toolbox"),
        command("view.notifications"),
        command("view.terminal"),
        submenu(FIND_RESULTS_MENU),
        MenuItem::Submenu { label: "Other Windows", items: vec![command("view.containers"), command("view.code-coverage")] },
        MenuItem::Separator,
        submenu("Toolbars"),
        command("view.full-screen"),
        MenuItem::DisabledCommand(CommandId::new("view.all-windows")),
        MenuItem::Separator,
        MenuItem::Command(NAVIGATE_BACKWARD),
        MenuItem::Command(NAVIGATE_FORWARD),
        command("view.next-task"),
        command("view.previous-task"),
        MenuItem::Separator,
        command("view.properties-window"),
        command("view.property-pages"),
    ]
}

#[cfg(test)]
#[path = "../tests/unit/shell_commands.rs"]
mod tests;
