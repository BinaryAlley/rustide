//! The commands of the pages with the properties of projects (PROJPROP-050).

use std::{
    path::{MAIN_SEPARATOR, Path},
    rc::Rc,
};

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandOutcome, CommandParameter, MenuItem, ParameterKind, PermissionNeed};
use rustide_user_interface::{
    CommandDispatcher, FileAccess, GroupPlace, MenuGroup, OPEN_FILE, PathDialog, RUN_PROGRAMS, RegistrationError, SelectedProject, StatusMessage, WebPages,
    register_menu_group,
};
use rustide_workspace::GlobalUsing;

use crate::{
    properties_page::PropertiesPage,
    properties_service::{ProjectPropertiesService, check_has_page},
    property_row::{BrowsedKind, RowControl, RowSource},
    property_table::find_row,
    using_change::checked_using,
};

/// Opens the page of a project (PROJPROP-001).
pub(crate) const OPEN: CommandId = CommandId::new("project-properties.open");
/// Opens the page of the project that is selected in the Solution Explorer. The explorer has a row and a shortcut for it, which do nothing without this crate.
const OPEN_SELECTED: CommandId = CommandId::new("solution-explorer.properties");
/// Gives a property a value.
pub(crate) const SET: CommandId = CommandId::new("project-properties.set");
/// Takes a property out of the project file.
pub(crate) const RESET: CommandId = CommandId::new("project-properties.reset");
/// Lets a property have a value for each configuration or platform.
pub(crate) const VARY: CommandId = CommandId::new("project-properties.vary");
/// Gives a property one value for all configurations.
pub(crate) const UNIFY: CommandId = CommandId::new("project-properties.unify");
/// Searches the page.
pub(crate) const SEARCH: CommandId = CommandId::new("project-properties.search");
/// Scrolls to a section.
pub(crate) const SHOW_SECTION: CommandId = CommandId::new("project-properties.show-section");
/// Adds a global using.
const ADD_USING: CommandId = CommandId::new("project-properties.add-using");
/// Changes a global using of the project file.
pub(crate) const CHANGE_USING: CommandId = CommandId::new("project-properties.change-using");
/// Takes a global using out of the project file.
pub(crate) const DELETE_USING: CommandId = CommandId::new("project-properties.delete-using");
/// Shows the global usings that the project file does not name, or hides them.
pub(crate) const SHOW_IMPORTED_USINGS: CommandId = CommandId::new("project-properties.show-imported-usings");
/// Asks for the file or folder of a property.
pub(crate) const BROWSE: CommandId = CommandId::new("project-properties.browse");
/// Opens the documentation of a property.
pub(crate) const SHOW_DOCUMENTATION: CommandId = CommandId::new("project-properties.show-documentation");
/// Opens the project file in an editor.
pub(crate) const OPEN_PROJECT_FILE: CommandId = CommandId::new("project-properties.open-project-file");

/// What the need of a command that writes depends on.
const WRITE_NEEDS: &str = "Setting the commands that a build runs needs the permission to run programs; other properties need none.";

/// The input that says which project is meant.
const PROJECT: CommandParameter = CommandParameter {
    name: "project",
    description: "The name of the project or the path of its file; left out for the page that was in front last.",
    kind: ParameterKind::Text,
    is_required: false,
};
/// The input that says of which project the page opens.
const OPENED_PROJECT: CommandParameter =
    CommandParameter { description: "The name of the project or the path of its file; left out for the project that is used now.", ..PROJECT };
/// The input that says which row of the tree is meant.
const NODE: CommandParameter = CommandParameter { name: "node", description: "The key of the project in the tree; left out for the selected one.", ..PROJECT };
/// The input that says which property is meant.
const PROPERTY: CommandParameter = CommandParameter {
    name: "property",
    description: "The identifier of the property as the state has it, its name on the page, or the MSBuild property behind it.",
    kind: ParameterKind::Text,
    is_required: true,
};
/// The input that says for which configuration a value is meant.
const CONFIGURATION: CommandParameter = CommandParameter {
    name: "configuration",
    description: "The configuration for which it holds, such as Debug; left out for all.",
    kind: ParameterKind::Text,
    is_required: false,
};
/// The input that says for which platform a value is meant.
const PLATFORM: CommandParameter =
    CommandParameter { name: "platform", description: "The platform for which it holds, such as AnyCPU; left out for all.", ..CONFIGURATION };

/// The input that says which global using is meant.
const USING: CommandParameter = CommandParameter { name: "using", description: "The namespace or type of the global using.", ..PROPERTY };
/// The input with its alias.
const ALIAS: CommandParameter =
    CommandParameter { name: "alias", description: "The alias of the using; empty for one without. It can be left out.", is_required: false, ..PROPERTY };
/// The input that says whether it is static.
const STATIC: CommandParameter =
    CommandParameter { name: "static", description: "Whether the using is static: true or false. It can be left out.", is_required: false, ..PROPERTY };

/// What a command does to a page. It returns the number of the change that it began, if it began one.
type PageCommandWork = fn(&mut PropertiesPage, &CommandArguments, &mut Context<'_, PropertiesPage>) -> Result<Option<u64>, String>;

/// Every command that acts on an open page, with its label and its inputs.
const PAGE_COMMANDS: [(CommandId, &str, &[CommandParameter], PageCommandWork); 10] = [
    (
        SET,
        "Set Project Property",
        &[
            PROPERTY,
            CommandParameter {
                name: "value",
                description: "The value: an entry of its list, true or false for a check box, or a text. The symbols are those that the project adds, separated by semicolons.",
                ..PROPERTY
            },
            CONFIGURATION,
            PLATFORM,
            PROJECT,
        ],
        |page, arguments, context| page.set(property(arguments), arguments.get("value").unwrap_or_default(), place(arguments), context),
    ),
    (RESET, "Reset Project Property to Default Value", &[PROPERTY, CONFIGURATION, PLATFORM, PROJECT], |page, arguments, context| {
        page.reset(property(arguments), place(arguments), context).map(Some)
    }),
    (
        VARY,
        "Vary Project Property",
        &[PROPERTY, CommandParameter { name: "by", description: "By what it varies: configuration or platform.", ..PROPERTY }, PROJECT],
        |page, arguments, context| {
            let is_by_platform = match arguments.get("by") {
                Some("configuration") => false,
                Some("platform") => true,
                Some(_) | None => return Err("A property can vary by configuration or by platform.".to_owned()),
            };
            page.vary(property(arguments), is_by_platform, context).map(|()| None)
        },
    ),
    (UNIFY, "Use One Project Property Value", &[PROPERTY, PROJECT], |page, arguments, context| page.unify(property(arguments), context)),
    (
        SEARCH,
        "Search Project Properties",
        &[CommandParameter { name: "text", description: "The text to look for; left out to end the search.", is_required: false, ..PROPERTY }, PROJECT],
        |page, arguments, context| {
            page.search(arguments.get("text").unwrap_or_default(), context);
            Ok(None)
        },
    ),
    (
        SHOW_SECTION,
        "Show Project Properties Section",
        &[
            CommandParameter { name: "category", description: "The name of the category.", ..PROPERTY },
            CommandParameter { name: "section", description: "The name of the section; left out for the first one.", is_required: false, ..PROPERTY },
            PROJECT,
        ],
        |page, arguments, context| page.show_section(arguments.get("category").unwrap_or_default(), arguments.get("section"), context).map(|()| None),
    ),
    (ADD_USING, "Add Global Using", &[USING, ALIAS, STATIC, PROJECT], |page, arguments, context| {
        let is_static = truth(arguments, "static")?.unwrap_or(false);
        page.add_using(arguments.get("using").unwrap_or_default(), arguments.get("alias").unwrap_or_default(), is_static, context).map(Some)
    }),
    (
        CHANGE_USING,
        "Change Global Using",
        &[
            USING,
            ALIAS,
            STATIC,
            CommandParameter { name: "new-using", description: "What the namespace or type becomes; left out to keep it.", ..ALIAS },
            CommandParameter { name: "new-alias", description: "What the alias becomes, empty for none; left out to keep it.", ..ALIAS },
            CommandParameter { name: "new-static", description: "Whether it becomes static: true or false; left out to keep it.", ..ALIAS },
            PROJECT,
        ],
        |page, arguments, context| {
            let (is_static, is_new_static) = (truth(arguments, "static")?, truth(arguments, "new-static")?);
            let change = |before: &GlobalUsing| {
                let name = arguments.get("new-using").unwrap_or(&before.name);
                let alias = arguments.get("new-alias").or(before.alias.as_deref()).unwrap_or_default();
                checked_using(name, alias, is_new_static.unwrap_or(before.is_static))
            };
            page.change_using(|using| is_meant(using, arguments, is_static), change, context)
        },
    ),
    (DELETE_USING, "Delete Global Using", &[USING, ALIAS, STATIC, PROJECT], |page, arguments, context| {
        let is_static = truth(arguments, "static")?;
        page.delete_using(|using| is_meant(using, arguments, is_static), context).map(Some)
    }),
    (
        SHOW_IMPORTED_USINGS,
        "Show Imported Global Usings",
        &[CommandParameter { name: "shown", description: "Whether they show: true or false; left out to show them.", ..STATIC }, PROJECT],
        |page, arguments, context| {
            page.show_imported_usings(truth(arguments, "shown")?.unwrap_or(true), context);
            Ok(None)
        },
    ),
];

/// Returns what the input `name` of `arguments` says, or `None` when it is left out.
fn truth(arguments: &CommandArguments, name: &str) -> Result<Option<bool>, String> {
    match arguments.get(name).map(str::to_ascii_lowercase).as_deref() {
        None => Ok(None),
        Some("true") => Ok(Some(true)),
        Some("false") => Ok(Some(false)),
        Some(_) => Err(format!("The input \"{name}\" can only be true or false.")),
    }
}

/// Returns whether `arguments` name `using`, and whether it is as static as `is_static` says, if that says anything.
fn is_meant(using: &GlobalUsing, arguments: &CommandArguments, is_static: Option<bool>) -> bool {
    let has_alias = arguments.get("alias").is_none_or(|alias| using.alias.as_deref().unwrap_or_default() == alias);
    arguments.get("using") == Some(using.name.as_str()) && has_alias && is_static.is_none_or(|wanted| using.is_static == wanted)
}

/// Adds the commands of the pages of `service` to `app`, with the last row of the Project menu.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_commands(app: &mut App, service: &Entity<ProjectPropertiesService>) -> Result<(), RegistrationError> {
    register_opening(app, service)?;
    for (id, label, parameters, work) in PAGE_COMMANDS {
        let is_writing = [SET, RESET, UNIFY].contains(&id);
        let access = if is_writing { AgentAccess::DependsOnState { explanation: WRITE_NEEDS } } else { AgentAccess::Harmless };
        let acting = service.clone();
        CommandDispatcher::register_maybe_starting(
            app,
            Command::new(id, label).with_parameters(parameters).with_agent_access(access),
            Rc::new(move |arguments, handler_app| {
                let page = acting.read(handler_app).page(arguments.get("project"), handler_app)?;
                page.update(handler_app, |this, context| work(this, arguments, context))
            }),
        )?;
        if is_writing {
            CommandDispatcher::set_agent_needs(
                app,
                id,
                Rc::new(|arguments, _| {
                    let is_event = find_row(property(arguments)).is_some_and(|row| matches!(row.source, RowSource::Event(_)));
                    Ok(if is_event { vec![&RUN_PROGRAMS] } else { Vec::new() })
                }),
            );
        }
        enable_with_page(app, service, id);
    }
    register_helpers(app, service)
}

/// Adds the commands that open a page.
fn register_opening(app: &mut App, service: &Entity<ProjectPropertiesService>) -> Result<(), RegistrationError> {
    let opening = service.clone();
    CommandDispatcher::register(
        app,
        Command::new(OPEN, "Properties").with_parameters(&[OPENED_PROJECT]).with_icon("wrench"),
        Some(Rc::new(move |arguments, handler_app| {
            let project = opening.read(handler_app).project(arguments.get("project"), handler_app)?;
            opening.update(handler_app, |this, context| this.open(project, context))
        })),
    )?;
    let asked = service.clone();
    CommandDispatcher::set_enablement(app, OPEN, Rc::new(move |asking_app| asked.read(asking_app).can_open(asking_app)));
    let labelled = service.clone();
    CommandDispatcher::set_label(
        app,
        OPEN,
        Rc::new(move |asking_app| {
            let project = labelled.read(asking_app).current_project(asking_app);
            let named = project.filter(|path| FileAccess::now(asking_app).check(path, None).is_ok());
            named.map_or_else(|| "Properties".into(), |path| format!("{} Properties", path.file_stem().unwrap_or_default().to_string_lossy()).into())
        }),
    );
    let selected = service.clone();
    CommandDispatcher::register(
        app,
        Command::new(OPEN_SELECTED, "Properties").with_shortcut("Alt+Enter").with_icon("wrench").with_parameters(&[NODE]),
        Some(Rc::new(move |arguments, handler_app| {
            let project = selected.read(handler_app).project_of_node(arguments.get("node"), handler_app)?;
            selected.update(handler_app, |this, context| this.open(project, context))
        })),
    )?;
    let has_page = |asking_app: &App| SelectedProject::now(asking_app).is_none_or(|project| check_has_page(project).is_ok());
    CommandDispatcher::set_enablement(app, OPEN_SELECTED, Rc::new(has_page));
    // The last place: the row stands at the end of the menu.
    register_menu_group(app, MenuGroup { id: "project-properties.open", menu: &["Project"], place: GroupPlace::new(900), items: vec![MenuItem::Command(OPEN)] })
}

/// Adds the commands that open something else for a page.
fn register_helpers(app: &mut App, service: &Entity<ProjectPropertiesService>) -> Result<(), RegistrationError> {
    let browsing = service.clone();
    CommandDispatcher::register(
        app,
        Command::new(BROWSE, "Browse for Project Property").with_parameters(&[PROPERTY, CONFIGURATION, PLATFORM, PROJECT]),
        Some(Rc::new(move |arguments, handler_app| {
            let page = browsing.read(handler_app).page(arguments.get("project"), handler_app)?;
            browse(&page, arguments, handler_app)
        })),
    )?;
    let described = service.clone();
    CommandDispatcher::register(
        app,
        Command::new(SHOW_DOCUMENTATION, "Show Project Property Documentation")
            .with_parameters(&[PROPERTY])
            .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)])),
        Some(Rc::new(|arguments, handler_app| show_documentation(property(arguments), handler_app))),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(OPEN_PROJECT_FILE, "Open Project File").with_parameters(&[PROJECT]),
        Some(Rc::new(move |arguments, handler_app| {
            let page = described.read(handler_app).page(arguments.get("project"), handler_app)?;
            let path = page.read(handler_app).place().project.to_string_lossy().into_owned();
            match CommandDispatcher::run(OPEN_FILE, &CommandArguments::default().with("path", path), handler_app) {
                CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
                CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
                CommandOutcome::Unknown => Err("Nothing is installed that opens files.".to_owned()),
            }
        })),
    )?;
    for id in [BROWSE, OPEN_PROJECT_FILE] {
        enable_with_page(app, service, id);
    }
    Ok(())
}

/// Lets the command `id` run only while a page is open.
fn enable_with_page(app: &mut App, service: &Entity<ProjectPropertiesService>, id: CommandId) {
    let asked = service.clone();
    CommandDispatcher::set_enablement(app, id, Rc::new(move |asking_app| asked.read(asking_app).page(None, asking_app).is_ok()));
}

/// Returns the property that `arguments` name.
fn property(arguments: &CommandArguments) -> &str {
    arguments.get("property").unwrap_or_default()
}

/// Returns the configuration and the platform that `arguments` name.
fn place(arguments: &CommandArguments) -> (Option<&str>, Option<&str>) {
    (arguments.get("configuration"), arguments.get("platform"))
}

/// Asks for the file or folder of the property that `arguments` name, and sets it on `page`, relative to the folder of the project.
fn browse(page: &Entity<PropertiesPage>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let shown = page.read(app).row(property(arguments))?;
    let RowControl::Browse(kind) = shown.row.control else { return Err(format!("\"{}\" is no file or folder.", shown.row.name)) };
    let (id, wanted) = (shown.row.id, (arguments.get("configuration").map(str::to_owned), arguments.get("platform").map(str::to_owned)));
    let dialog = match kind {
        BrowsedKind::File | BrowsedKind::Packed(_) => PathDialog::File("Select"),
        BrowsedKind::Folder => PathDialog::Folder("Select Folder"),
    };
    let browsed = page.clone();
    dialog.ask(app, move |path, taking_app| {
        browsed.update(taking_app, |this, context| {
            let folder = this.place().project.parent().unwrap_or(&this.place().project);
            let value = relative_path(folder, &path, kind);
            this.set(id, &value, (wanted.0.as_deref(), wanted.1.as_deref()), context).map(drop)
        })
    });
    Ok(())
}

/// Returns `path` as a project file in `folder` names it: from there on when it is below, else in full. A folder ends with a slash, as MSBuild expects.
fn relative_path(folder: &Path, path: &Path, kind: BrowsedKind) -> String {
    let shown = path.strip_prefix(folder).unwrap_or(path).to_string_lossy().into_owned();
    match kind {
        BrowsedKind::File | BrowsedKind::Packed(_) => shown,
        BrowsedKind::Folder if shown.is_empty() || shown.ends_with(['/', '\\']) => shown,
        BrowsedKind::Folder => format!("{shown}{MAIN_SEPARATOR}"),
    }
}

/// Opens the documentation of the property `name` (PROJPROP-020).
fn show_documentation(name: &str, app: &App) -> Result<(), String> {
    let row = find_row(name).ok_or_else(|| format!("There is no property \"{name}\"."))?;
    let address = row.documentation.ok_or_else(|| format!("\"{}\" has no page in the documentation.", row.name))?;
    let opening = WebPages::open(app, address)?;
    app.spawn(async move |task_app| {
        if let Err(error) = opening.await {
            task_app.update(|update_app| StatusMessage::set(update_app, format!("The page cannot be opened: {error}.")));
        }
    })
    .detach();
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/properties_commands.rs"]
mod tests;
