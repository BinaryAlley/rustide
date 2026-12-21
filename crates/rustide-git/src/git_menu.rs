//! The Git menu (GITMENU-001 to GITMENU-005), with the commands of its rows that do nothing yet.

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, MenuCommandRow, MenuItem, PermissionNeed};
use rustide_user_interface::{
    CommandDispatcher, CommandEnablement, GroupPlace, MenuGroup, PUSH as PUSH_PERMISSION, RUN_PROGRAMS, SubmenuRowsReader, register_menu_group,
    register_submenu_rows,
};

use crate::{
    COMMIT, GitService,
    git_commands::{LOCAL_REPOSITORIES_LABEL, NEEDS_COMMIT, SWITCH_REPOSITORY, VIEW_GIT_REPOSITORY},
    git_service::handler,
};

/// Where the rows go.
const GIT_MENU: &[&str] = &["Git"];

/// File > Clone Repository... (MENUBAR-020), which row 1 of the Git menu repeats (GITMENU-001).
const CLONE_REPOSITORY: CommandId = CommandId::new("file.clone-repository");

/// Row 2: Create Git Repository... (GITMENU-001, GITMENU-004).
const CREATE_REPOSITORY: CommandId = CommandId::new("git.create-repository");

/// Row 4: Commit or Stash... (GITMENU-001).
const COMMIT_OR_STASH: CommandId = CommandId::new("git.commit-or-stash");

/// Row 5: Fetch (GITREMOTE-030).
const FETCH: CommandId = CommandId::new("git.fetch");

/// Row 6: Pull (GITREMOTE-032).
const PULL: CommandId = CommandId::new("git.pull");

/// Row 7: Push (GITREMOTE-040).
const PUSH: CommandId = CommandId::new("git.push");

/// Row 8: Sync (GITREMOTE-050).
const SYNC: CommandId = CommandId::new("git.sync");

/// Row 9: New Branch... (GITBRANCH-040).
const NEW_BRANCH: CommandId = CommandId::new("git.new-branch");

/// Row 11: Manage Branches (GITMENU-001).
const MANAGE_BRANCHES: CommandId = CommandId::new("git.manage-branches");

/// Row 12: Open in File Explorer (GITREMOTE-022).
const OPEN_IN_FILE_MANAGER: CommandId = CommandId::new("git.open-in-file-manager");

/// Row 13: Open in Command Prompt (GITREMOTE-022).
const OPEN_IN_TERMINAL: CommandId = CommandId::new("git.open-in-terminal");

/// Row 14: Manage Remotes... (GITREMOTE-060).
const MANAGE_REMOTES: CommandId = CommandId::new("git.manage-remotes");

/// Row 15: Settings (GITMENU-001).
const SHOW_SETTINGS: CommandId = CommandId::new("git.show-settings");

/// The label of [`OPEN_IN_FILE_MANAGER`] on this system (GITMENU-001, GITREMOTE-022).
const OPEN_IN_FILE_MANAGER_LABEL: &str = if cfg!(windows) { "Open in File Explorer" } else { "Open in File Manager" };

/// The label of [`OPEN_IN_TERMINAL`] on this system (GITMENU-001, GITREMOTE-022).
const OPEN_IN_TERMINAL_LABEL: &str = if cfg!(windows) { "Open in Command Prompt" } else { "Open in Terminal" };

/// What agents need for a command that pushes to a server (GITBASE-087).
const NEEDS_PUSH: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&PUSH_PERMISSION)]);

/// What agents need for Sync, which pulls and then pushes (GITBASE-087).
const NEEDS_COMMIT_AND_PUSH: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT), PermissionNeed::Always(&PUSH_PERMISSION)]);

/// What agents need for a command that starts a program (ADR 0006).
const NEEDS_RUN_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// Why agents cannot run a command that opens the Options window (OPTIONS-080).
const OPTIONS_WINDOW_ONLY: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can use the Options window." };

/// The commands of the menu's rows that do nothing yet, with their labels, icons and what agents need (GITMENU-002, GITMENU-005).
const NOT_IMPLEMENTED_COMMANDS: [Command; 10] = [
    Command::new(CREATE_REPOSITORY, "Create Git Repository...").with_icon("create-repository"),
    Command::new(COMMIT_OR_STASH, "Commit or Stash..."),
    Command::new(FETCH, "Fetch").with_icon("fetch"),
    Command::new(PULL, "Pull").with_icon("pull").with_agent_access(NEEDS_COMMIT),
    Command::new(PUSH, "Push").with_icon("push").with_agent_access(NEEDS_PUSH),
    Command::new(SYNC, "Sync (Pull then Push)").with_icon("sync").with_agent_access(NEEDS_COMMIT_AND_PUSH),
    Command::new(NEW_BRANCH, "New Branch...").with_icon("new-branch"),
    Command::new(MANAGE_BRANCHES, "Manage Branches").with_icon("manage-branches"),
    Command::new(MANAGE_REMOTES, "Manage Remotes...").with_icon("gear").with_agent_access(OPTIONS_WINDOW_ONLY),
    Command::new(SHOW_SETTINGS, "Settings").with_icon("gear").with_agent_access(OPTIONS_WINDOW_ONLY),
];

/// The commands that can run only while there is a usable repository (GITMENU-002).
const ENABLED_WITH_REPOSITORY: [CommandId; 10] =
    [COMMIT_OR_STASH, FETCH, PULL, PUSH, SYNC, NEW_BRANCH, VIEW_GIT_REPOSITORY, OPEN_IN_FILE_MANAGER, OPEN_IN_TERMINAL, MANAGE_REMOTES];

/// The commands that change the repository or talk to a server, which are disabled while a merge or the like is in progress
/// (GITCONFLICT-004, GITREMOTE-010).
const CHANGES_REPOSITORY: [CommandId; 5] = [FETCH, PULL, PUSH, SYNC, NEW_BRANCH];

/// Adds the Git feature's rows to the Git menu of the menu strip, with their commands, their red marks and when they show and can run. It does not keep
/// `service` alive.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is registered already.
pub(crate) fn register_git_menu(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    register_menu_commands(app, service)?;
    register_local_repositories_rows(app, service);
    set_row_states(app, service);
    for (place, (id, items)) in (1_u32..).zip(menu_groups()) {
        let group = MenuGroup { id, menu: GIT_MENU, place: GroupPlace::new(place.saturating_mul(100)), items };
        if let Err(error) = register_menu_group(app, group) {
            tracing::warn!(%error, "a group of the Git menu is already registered");
        }
    }
    Ok(())
}

/// Registers the commands of the rows that do nothing yet and the two rows that open the folder or a terminal (GITREMOTE-022). Row 10 names the
/// placeholder of View > Git Repository that the shell registers with its label, shortcut and icon (GITMENU-005, GITHISTORY-001).
fn register_menu_commands(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    for command in NOT_IMPLEMENTED_COMMANDS {
        CommandDispatcher::register_placeholder(app, command)?;
    }
    let file_manager = Command::new(OPEN_IN_FILE_MANAGER, OPEN_IN_FILE_MANAGER_LABEL).with_icon("open-file").with_agent_access(NEEDS_RUN_PROGRAMS);
    let open_folder = handler(service, |this, _, context| this.open_in_file_manager(context));
    CommandDispatcher::register(app, file_manager, Some(open_folder))?;
    let terminal = Command::new(OPEN_IN_TERMINAL, OPEN_IN_TERMINAL_LABEL).with_icon("terminal").with_agent_access(NEEDS_RUN_PROGRAMS);
    let open_terminal = handler(service, |this, _, context| this.open_in_terminal(context));
    CommandDispatcher::register(app, terminal, Some(open_terminal))
}

/// Makes the Local Repositories submenu list the repositories Rustide knows about, each a row that runs [`SWITCH_REPOSITORY`] with the repository's top folder
/// (GITBAR-013, GITMENU-005). It does not keep `service` alive.
fn register_local_repositories_rows(app: &mut App, service: &Entity<GitService>) {
    let shown = service.downgrade();
    let rows: SubmenuRowsReader = Rc::new(move |rows_app: &App| {
        let Some(upgraded) = shown.upgrade() else { return Vec::new() };
        let git = upgraded.read(rows_app);
        git.known_repositories()
            .iter()
            .map(|known| {
                let row = MenuCommandRow::new(SWITCH_REPOSITORY).with_argument("path", &known.top_folder.to_string_lossy()).with_own_label(known.name.clone());
                MenuItem::CommandRow(row)
            })
            .collect()
    });
    if let Err(error) = register_submenu_rows(app, LOCAL_REPOSITORIES_LABEL, rows) {
        tracing::warn!(%error, "the Local Repositories submenu lists no repositories");
    }
}

/// Makes row 2 visible while the solution is in no repository, and the rows that need a repository enabled while there is a usable one (GITMENU-002).
fn set_row_states(app: &mut App, service: &Entity<GitService>) {
    let shown = service.downgrade();
    CommandDispatcher::set_visibility(
        app,
        CREATE_REPOSITORY,
        Rc::new(move |visible_app| shown.upgrade().is_some_and(|upgraded| upgraded.read(visible_app).state().is_in_no_repository())),
    );
    let enabled = service.downgrade();
    let has_usable_repository: CommandEnablement =
        Rc::new(move |enabled_app| enabled.upgrade().is_some_and(|upgraded| upgraded.read(enabled_app).state().has_usable_repository()));
    let changing = service.downgrade();
    let can_change_repository: CommandEnablement = Rc::new(move |enabled_app| {
        changing.upgrade().is_some_and(|upgraded| {
            let state = upgraded.read(enabled_app).state();
            state.has_usable_repository() && state.snapshot().is_some_and(|snapshot| snapshot.ongoing_operation.is_none())
        })
    });
    for id in ENABLED_WITH_REPOSITORY {
        let enablement = if CHANGES_REPOSITORY.contains(&id) { Rc::clone(&can_change_repository) } else { Rc::clone(&has_usable_repository) };
        CommandDispatcher::set_enablement(app, id, enablement);
    }
    let branches = service.downgrade();
    CommandDispatcher::set_enablement(
        app,
        MANAGE_BRANCHES,
        Rc::new(move |enabled_app| {
            branches.upgrade().is_some_and(|upgraded| {
                let state = upgraded.read(enabled_app).state();
                state.has_usable_repository() || state.is_in_no_repository()
            })
        }),
    );
}

/// Returns the groups of rows of the menu, between its separators, top to bottom, each with its identifier (GITMENU-001).
fn menu_groups() -> [(&'static str, Vec<MenuItem>); 6] {
    [
        (
            "git.menu.repositories",
            vec![
                MenuItem::Command(CLONE_REPOSITORY),
                MenuItem::Command(CREATE_REPOSITORY),
                MenuItem::Submenu { label: LOCAL_REPOSITORIES_LABEL, items: Vec::new() },
            ],
        ),
        ("git.menu.commit", vec![MenuItem::Command(COMMIT_OR_STASH)]),
        ("git.menu.remote", vec![MenuItem::Command(FETCH), MenuItem::Command(PULL), MenuItem::Command(PUSH), MenuItem::Command(SYNC)]),
        (
            "git.menu.branches",
            vec![
                MenuItem::Command(NEW_BRANCH),
                MenuItem::CommandRow(MenuCommandRow::new(VIEW_GIT_REPOSITORY).with_label("View Branch History")),
                MenuItem::Command(MANAGE_BRANCHES),
            ],
        ),
        ("git.menu.references", vec![MenuItem::Command(OPEN_IN_FILE_MANAGER), MenuItem::Command(OPEN_IN_TERMINAL)]),
        ("git.menu.settings", vec![MenuItem::Command(MANAGE_REMOTES), MenuItem::Command(SHOW_SETTINGS)]),
    ]
}
