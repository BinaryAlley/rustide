//! The commands of the NuGet windows (NUGET-071). All of them work without a window of the operating system. None of their arguments is declared as required: a
//! command that misses one refuses with its own message.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, Guarded, ParameterKind, PermissionNeed};
use rustide_user_interface::{AgentPermissions, CommandDispatcher, CommandHandler, MANAGE_PACKAGES, MANAGE_SOLUTION_PACKAGES};

use crate::{
    package_change_run::NOT_CHANGING,
    package_page::{DetailsPage, PackagePage},
    package_rows::PackageGroup,
    packages_permission::{ASK_PACKAGE_SOURCES, NEEDS_CHANGES, NEEDS_SOURCES},
    packages_service::{NOT_OPEN, PackagesService},
    packages_view_commands::{INSTALL, UNINSTALL, UPDATE, UPDATE_CHECKED, register_view_commands},
    packages_window::PackagesWindow,
    planned_change::ChangeKind,
};

/// The icon of the commands and of the document.
pub(crate) const PACKAGES_ICON: &str = "packages";

/// Shows a page.
pub(crate) const SHOW_PAGE: CommandId = CommandId::new("packages.show-page");
/// The search box.
pub(crate) const SEARCH: CommandId = CommandId::new("packages.search");
/// The check box Include prerelease.
pub(crate) const INCLUDE_PRERELEASE: CommandId = CommandId::new("packages.include-prerelease");
/// The list of the sources.
pub(crate) const CHOOSE_SOURCE: CommandId = CommandId::new("packages.choose-source");
/// Asks for everything again.
pub(crate) const REFRESH: CommandId = CommandId::new("packages.refresh");
/// Loads more results.
pub(crate) const LOAD_MORE: CommandId = CommandId::new("packages.load-more");
/// Says which rows are in view.
pub(crate) const SHOW_ROWS: CommandId = CommandId::new("packages.show-rows");
/// Folds a group.
pub(crate) const TOGGLE_GROUP: CommandId = CommandId::new("packages.toggle-group");
/// Folds the options.
pub(crate) const TOGGLE_OPTIONS: CommandId = CommandId::new("packages.toggle-options");
/// Selects a package.
pub(crate) const SELECT_PACKAGE: CommandId = CommandId::new("packages.select-package");
/// Chooses a version of the selected package.
pub(crate) const CHOOSE_VERSION: CommandId = CommandId::new("packages.choose-version");
/// Chooses what stands below the versions.
pub(crate) const SHOW_DETAILS: CommandId = CommandId::new("packages.show-details");
/// The check box of an update.
pub(crate) const CHECK_UPDATE: CommandId = CommandId::new("packages.check-update");
/// The check box above the updates.
pub(crate) const CHECK_ALL_UPDATES: CommandId = CommandId::new("packages.check-all-updates");

/// The check box of a project in the table of the solution.
pub(crate) const CHECK_PROJECT: CommandId = CommandId::new("packages.check-project");
/// The check box in the heading of that table.
pub(crate) const CHECK_ALL_PROJECTS: CommandId = CommandId::new("packages.check-all-projects");

/// Cancels the change of the packages.
const CANCEL_CHANGE: CommandId = CommandId::new("packages.cancel-change");

/// The commands that change the packages of the project (NUGET-030).
const CHANGES: [(CommandId, &str, ChangeKind); 4] = [
    (INSTALL, "Install Package", ChangeKind::Install),
    (UPDATE, "Update Package", ChangeKind::Update),
    (UNINSTALL, "Uninstall Package", ChangeKind::Uninstall),
    (UPDATE_CHECKED, "Update Checked Packages", ChangeKind::UpdateChecked),
];

/// Returns an argument of a command.
const fn parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// The input of [`MANAGE_PACKAGES`].
const PROJECT_PARAMETERS: &[CommandParameter] =
    &[parameter("project", "The path of the project file, absolute or relative to the solution's folder. Without it, it is the only project of the solution.")];

/// The input of [`SHOW_PAGE`].
const PAGE_PARAMETERS: &[CommandParameter] =
    &[parameter("page", "browse, installed or updates, and in the window of the solution also consolidate. It has to be given.")];

/// The input of [`CHECK_PROJECT`].
const TABLE_PARAMETERS: &[CommandParameter] =
    &[parameter("project", "The path of the project file, absolute or relative to the solution's folder. It has to be given.")];

/// The input of [`SEARCH`].
const TEXT_PARAMETERS: &[CommandParameter] = &[parameter(
    "text",
    "What to look for. An empty one shows all installed packages, and on browse the most used ones. It has to be given, also when it is empty.",
)];

/// The input of [`INCLUDE_PRERELEASE`].
const VALUE_PARAMETERS: &[CommandParameter] = &[parameter("value", "true or false. Without it, the setting changes to the other one.")];

/// The input of [`CHOOSE_SOURCE`].
const SOURCE_PARAMETERS: &[CommandParameter] =
    &[parameter("source", "The name of the source, as the state packages.window lists it. Without it, all sources are asked.")];

/// The inputs of [`SHOW_ROWS`].
const ROWS_PARAMETERS: &[CommandParameter] = &[
    parameter("first", "The number of the first row in view, counted from 0. It has to be given."),
    parameter("count", "How many rows are in view, at most 200. It has to be given."),
];

/// The input of [`TOGGLE_GROUP`].
const GROUP_PARAMETERS: &[CommandParameter] = &[parameter("group", "top-level or transitive. It has to be given.")];

/// The input of [`SELECT_PACKAGE`] and [`CHECK_UPDATE`].
const PACKAGE_PARAMETERS: &[CommandParameter] = &[parameter("package", "The name of a package on the page. It has to be given.")];

/// The input of [`CHOOSE_VERSION`].
const VERSION_PARAMETERS: &[CommandParameter] =
    &[parameter("version", "One plain version, such as 1.2.3, or the range that the project names. It has to be given.")];

/// The input of the commands that install and update a package.
const CHANGE_PARAMETERS: &[CommandParameter] = &[
    parameter("package", "The name of a package that is installed or that the search has found. Without it, it is the selected package."),
    parameter("version", "One plain version, such as 1.2.3. Without it, it is the version chosen for the selected package."),
];

/// The input of the command that uninstalls a package.
const UNINSTALL_PARAMETERS: &[CommandParameter] = &[parameter("package", "The name of an installed package. Without it, it is the selected package.")];

/// The input of [`SHOW_DETAILS`].
const DETAILS_PARAMETERS: &[CommandParameter] = &[parameter("page", "readme, details or license. It has to be given.")];

/// What the commands that change packages tell an agent about what follows.
const CHANGE_RESULT_NOTE: &str = "\"Completed\" means that the change has begun. It goes on in the background: the state packages.window has isChanging while it runs, and in change how far it is or how it ended.";

/// The most rows that can be in view at once. Each can load a picture.
pub(crate) const MOST_ROWS_IN_VIEW: usize = 200;

/// Registers the commands, which act on `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
pub(crate) fn register_commands(app: &mut App, service: &Entity<PackagesService>) -> Result<(), CommandError> {
    let opened = service.clone();
    let open: CommandHandler = Rc::new(move |arguments, handler_app| {
        let project = arguments.get("project").map(PathBuf::from);
        opened.update(handler_app, |this, context| this.open(project, context))
    });
    let manage = Command::new(MANAGE_PACKAGES, "Manage NuGet Packages of Project").with_icon(PACKAGES_ICON).with_parameters(PROJECT_PARAMETERS);
    CommandDispatcher::register(app, manage, Some(open))?;
    register_solution_commands(app, service)?;
    register_list_commands(app, service)?;
    register_source_commands(app, service)?;
    register_details_commands(app, service)?;
    register_view_commands(app, service)?;
    register_change_commands(app, service)
}

/// Registers the command that opens the window of the solution, and those of its table of projects (NUGET-101).
fn register_solution_commands(app: &mut App, service: &Entity<PackagesService>) -> Result<(), CommandError> {
    let opened = service.clone();
    let open: CommandHandler = Rc::new(move |_, handler_app| opened.update(handler_app, PackagesService::open_solution));
    let manage = Command::new(MANAGE_SOLUTION_PACKAGES, "Manage NuGet Packages for Solution...").with_icon(PACKAGES_ICON);
    CommandDispatcher::register(app, manage, Some(open))?;
    let asked = service.clone();
    CommandDispatcher::set_enablement(app, MANAGE_SOLUTION_PACKAGES, Rc::new(move |enabled_app| asked.read(enabled_app).has_solution(enabled_app)));
    let check = acting(service, |this, arguments, context| this.check_project(Path::new(argument(arguments, "project")?), context));
    register(app, Command::new(CHECK_PROJECT, "Check Project for Package").with_parameters(TABLE_PARAMETERS), check)?;
    let check_all = acting(service, |this, _, context| this.check_all_projects(context));
    register(app, Command::new(CHECK_ALL_PROJECTS, "Check All Projects for Package"), check_all)
}

/// Returns the input of the command that makes a change of `kind`.
const fn kind_parameters(kind: ChangeKind) -> &'static [CommandParameter] {
    match kind {
        ChangeKind::Install | ChangeKind::Update => CHANGE_PARAMETERS,
        ChangeKind::Uninstall => UNINSTALL_PARAMETERS,
        ChangeKind::UpdateChecked => &[],
    }
}

/// Registers the commands that change packages, and the one that cancels a change.
fn register_change_commands(app: &mut App, service: &Entity<PackagesService>) -> Result<(), CommandError> {
    for (id, label, kind) in CHANGES {
        let changed = service.clone();
        let change: CommandHandler = Rc::new(move |arguments, handler_app| {
            let outcome = changed.update(handler_app, |this, context| this.change(kind, arguments, context));
            // The reason can name a package that a person has found (NUGET-043).
            outcome.map_err(|reason| CommandDispatcher::reason_for(handler_app, Guarded::new(reason, Some(&ASK_PACKAGE_SOURCES))))
        });
        let command = Command::new(id, label).with_parameters(kind_parameters(kind)).with_agent_access(NEEDS_CHANGES);
        register(app, command.with_result_note(CHANGE_RESULT_NOTE), change)?;
    }
    let cancel = acting(service, |this, _, context| this.cancel_change(context));
    CommandDispatcher::register(app, Command::new(CANCEL_CHANGE, "Cancel Package Change"), Some(cancel))?;
    let check = |check_app: &App| if PackagesService::check_open(check_app)?.is_changing() { Ok(()) } else { Err(NOT_CHANGING.to_owned()) };
    CommandDispatcher::set_enablement(app, CANCEL_CHANGE, Rc::new(move |enabled_app| check(enabled_app).is_ok()));
    CommandDispatcher::set_run_check(app, CANCEL_CHANGE, Rc::new(check));
    Ok(())
}

/// Registers the commands for the pages and their lists.
fn register_list_commands(app: &mut App, service: &Entity<PackagesService>) -> Result<(), CommandError> {
    let show_page = acting(service, |this, arguments, context| {
        let page = PackagePage::from_name(argument(arguments, "page")?).ok_or("page must be browse, installed, updates or consolidate.")?;
        let origin = CommandDispatcher::origin(context);
        if page == PackagePage::Browse {
            AgentPermissions::check_going_on_for(context, origin, &[&ASK_PACKAGE_SOURCES])?;
        }
        this.show_page(page, origin, context)
    });
    let browse_needs =
        AgentAccess::NeedsPermissions(&[PermissionNeed::ForArgument { permission: &ASK_PACKAGE_SOURCES, parameter: "page", values: &["browse"] }]);
    register(app, Command::new(SHOW_PAGE, "Show NuGet Page").with_parameters(PAGE_PARAMETERS).with_agent_access(browse_needs), show_page)?;
    let show_rows = acting(service, |this, arguments, context| {
        let number = |name| argument(arguments, name)?.parse::<usize>().map_err(|_| format!("{name} must be a number, in digits."));
        let (first, count) = (number("first")?, number("count")?);
        if count > MOST_ROWS_IN_VIEW {
            return Err(format!("count can be at most {MOST_ROWS_IN_VIEW}."));
        }
        this.show_rows(first..first.saturating_add(count), CommandDispatcher::origin(context), context);
        Ok(())
    });
    register(app, Command::new(SHOW_ROWS, "Show Rows of NuGet Window").with_parameters(ROWS_PARAMETERS), show_rows)?;
    // It only tells what is in view, which the window goes on doing while its packages are changed.
    CommandDispatcher::set_enablement(app, SHOW_ROWS, Rc::new(|enabled_app| PackagesService::check_open(enabled_app).is_ok()));
    CommandDispatcher::set_run_check(app, SHOW_ROWS, Rc::new(|run_app| PackagesService::check_open(run_app).map(drop)));
    let toggle_group = acting(service, |this, arguments, context| {
        let group = PackageGroup::from_name(argument(arguments, "group")?).ok_or("group must be top-level or transitive.")?;
        this.toggle_group(group, CommandDispatcher::origin(context), context);
        Ok(())
    });
    register(app, Command::new(TOGGLE_GROUP, "Expand or Collapse NuGet Group").with_parameters(GROUP_PARAMETERS), toggle_group)?;
    let check = acting(service, |this, arguments, context| this.check_update(argument(arguments, "package")?, context));
    register_with_sources(app, Command::new(CHECK_UPDATE, "Check Package Update").with_parameters(PACKAGE_PARAMETERS), check)?;
    let check_all = acting(service, |this, _, context| this.check_all_updates(context));
    register_with_sources(app, Command::new(CHECK_ALL_UPDATES, "Check All Package Updates"), check_all)
}

/// Registers the commands of the line with the search box.
fn register_source_commands(app: &mut App, service: &Entity<PackagesService>) -> Result<(), CommandError> {
    let search = acting(service, |this, arguments, context| this.search(argument(arguments, "text")?, CommandDispatcher::origin(context), context));
    register_with_sources(app, Command::new(SEARCH, "Search NuGet Packages").with_parameters(TEXT_PARAMETERS), search)?;
    let include = acting(service, |this, arguments, context| {
        let value = match arguments.get("value") {
            None => None,
            Some("true") => Some(true),
            Some("false") => Some(false),
            Some(_) => return Err("value must be true or false.".to_owned()),
        };
        this.include_prerelease(value, CommandDispatcher::origin(context), context);
        Ok(())
    });
    register_with_sources(app, Command::new(INCLUDE_PRERELEASE, "Include Prerelease Packages").with_parameters(VALUE_PARAMETERS), include)?;
    let choose = acting(service, |this, arguments, context| this.choose_source(arguments.get("source"), CommandDispatcher::origin(context), context));
    register_with_sources(app, Command::new(CHOOSE_SOURCE, "Choose Package Source").with_parameters(SOURCE_PARAMETERS), choose)?;
    let refresh = acting(service, |this, _, context| {
        this.refresh(CommandDispatcher::origin(context), context);
        Ok(())
    });
    register_with_sources(app, Command::new(REFRESH, "Refresh NuGet Window").with_icon("refresh"), refresh)?;
    let load_more = acting(service, |this, _, context| this.load_more(CommandDispatcher::origin(context), context));
    register_with_sources(app, Command::new(LOAD_MORE, "Load More Packages"), load_more)
}

/// Registers the commands for the selected package.
fn register_details_commands(app: &mut App, service: &Entity<PackagesService>) -> Result<(), CommandError> {
    let select = acting(service, |this, arguments, context| this.select(argument(arguments, "package")?, CommandDispatcher::origin(context), context));
    let explanation =
        "Selecting an installed package on the pages Installed and Consolidate needs no permission; on the other pages it needs Ask Package Sources.";
    let command = Command::new(SELECT_PACKAGE, "Select NuGet Package").with_parameters(PACKAGE_PARAMETERS);
    register(app, command.with_agent_access(AgentAccess::DependsOnState { explanation }), select)?;
    let selected = service.clone();
    let needs = move |_: &CommandArguments, needs_app: &App| {
        let page = selected.read(needs_app).current().map(|window| window.read(needs_app).page());
        Ok(if page.is_none_or(PackagePage::is_local) { Vec::new() } else { vec![&ASK_PACKAGE_SOURCES] })
    };
    CommandDispatcher::set_agent_needs(app, SELECT_PACKAGE, Rc::new(needs));
    let choose = acting(service, |this, arguments, context| this.choose_version(argument(arguments, "version")?, CommandDispatcher::origin(context), context));
    register_with_sources(app, Command::new(CHOOSE_VERSION, "Choose Package Version").with_parameters(VERSION_PARAMETERS), choose)?;
    let show = acting(service, |this, arguments, context| {
        let page = DetailsPage::from_name(argument(arguments, "page")?).ok_or("page must be readme, details or license.")?;
        this.show_details_page(page, CommandDispatcher::origin(context), context);
        Ok(())
    });
    register(app, Command::new(SHOW_DETAILS, "Show Package Details").with_parameters(DETAILS_PARAMETERS), show)?;
    let toggle_options = acting(service, |this, _, context| {
        this.toggle_options(context);
        Ok(())
    });
    register(app, Command::new(TOGGLE_OPTIONS, "Expand or Collapse Package Options"), toggle_options)
}

/// Registers `command`, whose controls are dimmed while no window is open, or while its packages are being changed.
pub(crate) fn register(app: &mut App, command: Command, handler: CommandHandler) -> Result<(), CommandError> {
    let id = command.id;
    CommandDispatcher::register(app, command, Some(handler))?;
    CommandDispatcher::set_enablement(app, id, Rc::new(|enabled_app| PackagesService::check_usable(enabled_app).is_ok()));
    CommandDispatcher::set_run_check(app, id, Rc::new(PackagesService::check_usable));
    Ok(())
}

/// Registers `command`, for which an agent needs Ask Package Sources. Why `handler` could not do it can tell what a person has searched for, so another agent
/// does not find it in the status bar (NUGET-043).
fn register_with_sources(app: &mut App, command: Command, handler: CommandHandler) -> Result<(), CommandError> {
    let guarded: CommandHandler = Rc::new(move |arguments, handler_app| {
        let outcome = handler(arguments, handler_app);
        outcome.map_err(|reason| CommandDispatcher::reason_for(handler_app, Guarded::new(reason, Some(&ASK_PACKAGE_SOURCES))))
    });
    register(app, command.with_agent_access(NEEDS_SOURCES), guarded)
}

/// Returns a handler that does `work` on the window that was in front last, with the arguments.
pub(crate) fn acting(
    service: &Entity<PackagesService>,
    work: impl Fn(&mut PackagesWindow, &CommandArguments, &mut Context<'_, PackagesWindow>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments, handler_app| {
        let window = acted_on.read(handler_app).current().cloned().ok_or(NOT_OPEN)?;
        window.update(handler_app, |this, context| {
            this.used_by(CommandDispatcher::origin(context), context);
            work(this, arguments, context)
        })
    })
}

/// Returns the value of the argument `name`.
///
/// # Errors
///
/// Returns that it is missing.
pub(crate) fn argument<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))
}
