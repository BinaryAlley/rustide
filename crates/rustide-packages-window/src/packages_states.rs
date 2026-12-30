//! The states of the NuGet windows (NUGET-042), and what of them is kept from an agent without Ask Package Sources (NUGET-072).

use std::{collections::BTreeSet, path::Path, rc::Rc};

use gpui::{App, Entity};
use rustide_host_protocol::{InstalledPackageLevel, PackageIconFormat, PackageObstacle, PackageSource, PackageSourcePlace};
use rustide_user_interface::{AgentPermissions, FileAccess, RegistrationError, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{
    installed_packages::{InstalledEntry, InstalledPackages},
    package_change_run::{ChangeStep, PackageChangeRun},
    package_news::PackageNews,
    package_page::PackagePage,
    package_pictures::Picture,
    package_rows::PackageRow,
    package_search::{MergedPackage, PackageSearch},
    package_selection::PackageSelection,
    package_trouble::PackageTrouble,
    packages_permission::ASK_PACKAGE_SOURCES,
    packages_service::PackagesService,
    packages_view_commands::register_view_settings,
    packages_window::PackagesWindow,
    solution_change::use_in,
    solution_listing::ProjectTrouble,
    solution_packages::{ProjectPackages, SolutionPackages, version_count},
};

/// The state of the window that was in front last.
const WINDOW_STATE: &str = "packages.window";
/// The state with the rows of its page.
const ROWS_STATE: &str = "packages.rows";
/// The state with all packages of its project.
const INSTALLED_STATE: &str = "packages.installed";
/// The state with the versions of the selected package.
const VERSIONS_STATE: &str = "packages.versions";
/// The state with the table of the projects in the window of the solution.
const PROJECTS_STATE: &str = "packages.projects";
/// The state with the lines of its README or its license.
const TEXT_STATE: &str = "packages.text";

/// Returns a part of a long state of a window for whoever reads it.
type LongReader = fn(&PackagesWindow, StatePart, &App) -> Value;

/// Registers the states, which show the window of `service` that was in front last.
///
/// # Errors
///
/// Returns that one of them is registered already.
pub(crate) fn register_states(app: &mut App, service: &Entity<PackagesService>) -> Result<(), RegistrationError> {
    register_view_settings(app)?;
    let shown = service.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The NuGet window that was in front last, or null when none is open: its project, or null with isSolution for the window of the whole solution; the page, which is browse, installed, updates or, for the solution, consolidate; whether its list is still being loaded, and the message in place of the list; the package sources, the chosen one or null for all, and those that have failed with the reasons; whether versions before a release count; the search text and the earlier ones; how many installed packages and updates there are, how many updates are checked, how many packages have different versions in the projects of the solution, how many projects are checked for the selected package, and whether an installed package is deprecated or vulnerable; and the selected package with the installed and the chosen version, the latest ones, the details and which page of them is in view. isChanging says whether its packages are being changed, and change has the step of that, or else the result and the message of the last change. Without Ask Package Sources, withheld says what is missing.",
        Rc::new(move |reader_app| read_window(&shown, reader_app, window_state)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let long: [(&'static str, &'static str, LongReader); 5] = [
        (
            PROJECTS_STATE,
            "The projects of the solution with the package that is selected in the NuGet window of the solution, when that was in front last: for each whether it is checked, the version that it names, which can be a range, the version in use, and the level, which is top-level or transitive; null where the project does not have the package.",
            projects_state,
        ),
        (
            ROWS_STATE,
            "The rows of the page of the NuGet window that was in front last: groups that can be folded, and packages with their versions, descriptions and marks. updateVersion is there when a package can be updated.",
            rows_state,
        ),
        (
            INSTALLED_STATE,
            "All packages of the project of the NuGet window that was in front last, whatever page and search it shows: first the top-level ones, which the project file names, then the transitive ones, which come with others.",
            installed_state,
        ),
        (VERSIONS_STATE, "The versions of the package that is selected in the NuGet window that was in front last, the newest first.", versions_state),
        (
            TEXT_STATE,
            "The lines of the README or of the license of the package that is selected in the NuGet window that was in front last, by the page of the details in view. The author of the package has written them.",
            text_state,
        ),
    ];
    for (id, description, read) in long {
        let listed = service.clone();
        StateRegistry::register_long(
            app,
            id,
            description,
            Rc::new(move |reader_app, part| read_window(&listed, reader_app, |window, window_app| read(window, part, window_app))),
        )
        .map_err(|duplicate| RegistrationError::DuplicateState { id: duplicate })?;
    }
    Ok(())
}

/// Returns what `read` says about the window of `service` that was in front last, or null without one. An agent learns nothing about a project outside its
/// folders.
fn read_window(service: &Entity<PackagesService>, app: &App, read: impl Fn(&PackagesWindow, &App) -> Value) -> Value {
    let Some(window) = service.read(app).current() else { return Value::Null };
    let window = window.read(app);
    match FileAccess::now(app).check(window.subject().file(), None) {
        Ok(()) => read(window, app),
        Err(withheld) => json!({ "withheld": withheld }),
    }
}

/// Returns why whoever reads now may not read what comes from the sources or was searched for, if that is so.
fn withheld(app: &App) -> Option<String> {
    AgentPermissions::check_reading(app, &ASK_PACKAGE_SOURCES).err()
}

/// Returns the state of `window` without its lists.
fn window_state(window: &PackagesWindow, app: &App) -> Value {
    let withheld = withheld(app);
    let is_open = withheld.is_none();
    let installed = window.installed();
    let list = installed.and_then(|known| known.as_ref().ok());
    let known_sources = window.host().read(app).sources();
    let sources = known_sources.and_then(|known| known.as_ref().ok()).map(|sources| {
        let source_state = |source: &PackageSource| {
            let (kind, place) = match &source.place {
                PackageSourcePlace::Server { address } => ("server", address),
                PackageSourcePlace::Folder { path } => ("folder", path),
            };
            json!({ "name": source.name, "kind": kind, "place": place, "isEnabled": source.is_enabled })
        };
        sources.iter().map(source_state).collect::<Vec<_>>()
    });
    let host_trouble = known_sources.and_then(|known| known.as_ref().err());
    let list_trouble = installed.and_then(|known| known.as_ref().err());
    // On Browse nothing of the project is shown, so its trouble does not matter there.
    let list_message = list_trouble.filter(|_| window.page() != PackagePage::Browse).map(|trouble| trouble_text(window, trouble, app));
    let message = host_trouble.map(ToString::to_string).or(list_message);
    json!({
        "document": window.path().to_string_lossy(),
        "project": window.project_name(),
        "projectPath": window.project().map(Path::to_string_lossy),
        "isSolution": window.is_solution(),
        "page": window.page().name(),
        "isLoading": window.is_loading_list(app),
        "message": message,
        "sources": sources,
        "source": window.chosen_source(),
        "includesPrerelease": window.includes_prerelease(),
        "sourceTroubles": is_open.then(|| troubles_state(window)),
        "search": is_open.then(|| window.search_text()),
        "earlierSearches": is_open.then(|| window.earlier_searches()),
        "mayHaveMore": is_open.then(|| window.page() == PackagePage::Browse && window.search_results().is_some_and(PackageSearch::may_have_more)),
        "topLevelCount": list.map(|known| known.top_level_count()),
        "transitiveCount": list.map(|known| known.transitive_count()),
        "leftOutCount": list.map(|known| known.left_out_count()),
        "consolidateCount": window.is_solution().then(|| window.divided().len()),
        "checkedProjectCount": window.is_solution().then(|| window.checked_projects().len()),
        "projectTroubles": project_troubles_state(window, app),
        "isRestored": list.map(|known| known.is_restored()),
        "isLoadingUpdates": window.is_loading_news(),
        "updateCount": is_open.then(|| window.update_count()),
        "checkedCount": is_open.then(|| window.checked().len()),
        "hasWarnings": is_open.then(|| window.news().values().any(PackageNews::has_warning)),
        "isOptionsOpen": window.is_options_open(),
        "isChanging": window.is_changing(),
        "change": window.change().filter(|_| is_open).map(|change| change_state(change.read(app), app)),
        "detailsPage": window.details_page().name(),
        "selected": window.selection().map(|selection| {
            withheld_selection(window, selection, app).unwrap_or_else(|| {
                let is_told = reach_of(window, &selection.name, &outside_projects(window, app)) == PackageReach::Usable;
                selection_state(window, selection, is_open, selection.installed_version.as_deref().filter(|_| is_told))
            })
        }),
        "withheld": withheld,
    })
}

/// Returns how far `change` is, or how it ended (NUGET-091).
fn change_state(change: &PackageChangeRun, app: &App) -> Value {
    let end = change.end();
    json!({
        "step": change.step().map(ChangeStep::name),
        "result": end.map(|(result, _)| result.name()),
        "message": end.map(|(_, message)| AgentPermissions::read(app, message).cloned().unwrap_or_else(|withheld| withheld)),
    })
}

/// What an agent reads in the place of what a project outside its folders has (NUGET-100).
const OUTSIDE_PACKAGE: &str = "A project outside the folders AI agents may use has this package, so more is not told.";

/// What an agent reads in the place of why the packages of such a project are not known.
const OUTSIDE_TROUBLE: &str = "The packages of a project outside the folders AI agents may use are not known, so more is not told.";

/// Which projects use a package, for an agent that may not use every project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PackageReach {
    /// Only projects that the reader may use, or none.
    Usable,
    /// Also a project outside the folders of the reader.
    Shared,
    /// Only projects outside the folders of the reader.
    Outside,
}

/// Returns whether whoever is behind this now may be told that the solution of `window` has the package `name`: not when only projects that they may not use
/// have it (NUGET-100).
pub(crate) fn is_told_package(window: &PackagesWindow, name: &str, app: &App) -> bool {
    reach_of(window, name, &outside_projects(window, app)) != PackageReach::Outside
}

/// Returns the places of the projects of the solution of `window` that whoever reads now may not use.
fn outside_projects(window: &PackagesWindow, app: &App) -> BTreeSet<usize> {
    let access = FileAccess::now(app);
    if access.is_unrestricted() {
        return BTreeSet::new();
    }
    let projects = window.solution_packages().map_or_default(SolutionPackages::projects);
    projects.iter().enumerate().filter(|(_, project)| access.check(&project.path, None).is_err()).map(|(place, _)| place).collect()
}

/// Returns which projects use the package `name`, when the reader may not use those at the places `outside`.
fn reach_of(window: &PackagesWindow, name: &str, outside: &BTreeSet<usize>) -> PackageReach {
    if outside.is_empty() {
        return PackageReach::Usable;
    }
    let uses = window.solution_packages().map_or_default(|packages| packages.uses_of(name));
    let outside_count = uses.iter().filter(|used| outside.contains(&used.project)).count();
    match outside_count {
        0 => PackageReach::Usable,
        count if count == uses.len() => PackageReach::Outside,
        _ => PackageReach::Shared,
    }
}

/// Returns the state of a package of which not everything may be told, or `None` when it may.
fn withheld_package(window: &PackagesWindow, name: &str, outside: &BTreeSet<usize>) -> Option<Value> {
    match reach_of(window, name, outside) {
        PackageReach::Usable => None,
        PackageReach::Shared => Some(json!({ "kind": "package", "name": name, "withheld": OUTSIDE_PACKAGE })),
        PackageReach::Outside => Some(json!({ "kind": "package", "withheld": OUTSIDE_PACKAGE })),
    }
}

/// Returns what the reader gets in the place of what is known about the package that was selected among those of the projects, if it may not be told. A package
/// that was found on Browse is known from its source.
fn withheld_selection(window: &PackagesWindow, selection: &PackageSelection, app: &App) -> Option<Value> {
    if selection.page == PackagePage::Browse { None } else { withheld_package(window, &selection.name, &outside_projects(window, app)) }
}

/// Returns the projects whose packages are not known, with the reasons (NUGET-094). Of a project that the reader may not use there is the name alone
/// (NUGET-100).
fn project_troubles_state(window: &PackagesWindow, app: &App) -> Vec<Value> {
    let access = FileAccess::now(app);
    let state = |found: &ProjectTrouble| {
        let message = access.check(&found.path, None).is_ok().then(|| found.trouble.to_string());
        let withheld = message.is_none().then_some(OUTSIDE_TROUBLE);
        json!({ "project": found.name, "message": message, "withheld": withheld })
    };
    window.project_troubles().iter().take(StatePart::DEFAULT_COUNT).map(state).collect()
}

/// Returns why the list of `window` is not there because of `trouble`. In the window of the solution that is the reason of its first project without packages.
fn trouble_text(window: &PackagesWindow, trouble: &PackageTrouble, app: &App) -> String {
    let access = FileAccess::now(app);
    let is_told = window.first_trouble().is_none_or(|first| access.check(&first.path, None).is_ok());
    if is_told { trouble.to_string() } else { OUTSIDE_TROUBLE.to_owned() }
}

/// Returns the sources that have failed with the reasons, for the page of `window`.
fn troubles_state(window: &PackagesWindow) -> Vec<Value> {
    let state = |(source, trouble): (&str, &PackageTrouble)| json!({ "source": source, "message": trouble.to_string() });
    match window.page() {
        PackagePage::Browse => window.search_results().map_or_default(|search| search.troubles().map(state).collect()),
        PackagePage::Installed | PackagePage::Updates | PackagePage::Consolidate => window.news_troubles().map(state).collect(),
    }
}

/// Returns what is known about the selected package. Unless `is_open`, only what this computer knows, and only when it was selected on Installed; otherwise
/// a person may have found it. `installed_version` is the one in use, as far as the reader may know it.
fn selection_state(window: &PackagesWindow, selection: &PackageSelection, is_open: bool, installed_version: Option<&str>) -> Value {
    if !is_open && !selection.page.is_local() {
        return Value::Null;
    }
    let is_told = is_open || (selection.place.is_none() && selection.chosen_version == selection.installed_version);
    let words = selection.words(window.details_page());
    let picture = selection.chosen_version.as_ref().and_then(|version| window.pictures().get(&selection.name, version));
    json!({
        "name": selection.name,
        "installedVersion": installed_version,
        "chosenVersion": is_told.then_some(selection.chosen_version.as_ref()),
        "range": selection.range,
        "isRangeChosen": is_told.then_some(selection.is_range_chosen),
        "isOtherVersionChosen": is_told.then(|| selection.is_other_version_chosen()),
        "latestStableVersion": is_open.then(|| selection.latest_stable_version()),
        "latestPrereleaseVersion": is_open.then(|| selection.latest_prerelease_version()),
        "versionCount": is_open.then_some(selection.versions.len()),
        "leftOutVersionCount": is_open.then_some(selection.left_out_version_count),
        "versionsMessage": is_open.then(|| selection.versions_trouble.as_ref().map(ToString::to_string)),
        "isLoading": selection.is_loading(),
        "details": is_told.then(|| selection.details.known()),
        "detailsMessage": selection.details.trouble().filter(|_| is_told).map(ToString::to_string),
        "source": is_told.then_some(selection.place.as_ref()),
        "hasText": is_told.then(|| words.and_then(|words| words.known()).map(Option::is_some)),
        "textMessage": words.and_then(|words| words.trouble()).filter(|_| is_told).map(ToString::to_string),
        "picture": picture.filter(|_| is_told).map(picture_state),
    })
}

/// Returns the rows of the page. An agent that may not know what a person has searched for gets only those of Installed without a search.
fn rows_state(window: &PackagesWindow, part: StatePart, app: &App) -> Value {
    let withheld = withheld(app);
    if withheld.is_some() && (!window.page().is_local() || !window.search_text().is_empty()) {
        return json!({ "withheld": withheld });
    }
    let is_open = withheld.is_none();
    let outside = outside_projects(window, app);
    let rows = window.rows().iter().skip(part.start()).take(part.count());
    let shown = part.read_items(rows.filter_map(|row| row_state(window, *row, is_open, &outside)));
    json!({ "page": window.page().name(), "rows": shown, "firstRow": part.start(), "rowCount": window.rows().len(), "withheld": withheld })
}

/// Returns one row, with what the sources know if `is_open`, for a reader who may not use the projects at the places `outside`.
fn row_state(window: &PackagesWindow, row: PackageRow, is_open: bool, outside: &BTreeSet<usize>) -> Option<Value> {
    let list = window.installed().and_then(|known| known.as_ref().ok());
    match row {
        PackageRow::Group(group, count) => Some(json!({ "kind": "group", "group": group.name(), "count": count, "isOpen": window.is_open(group) })),
        PackageRow::Installed(place) => list?
            .entries()
            .get(place)
            .map(|entry| withheld_package(window, &entry.package.name, outside).unwrap_or_else(|| installed_entry_state(window, entry, is_open))),
        PackageRow::Found(place) => {
            let found = window.search_results()?.found().get(place)?;
            let is_told = reach_of(window, &found.package.name, outside) == PackageReach::Usable;
            let installed = list.filter(|_| is_told).and_then(|known| known.find(&found.package.name));
            Some(found_state(window, found, installed))
        }
    }
}

/// Returns a result of the search, with its version in the project if it is `installed`.
fn found_state(window: &PackagesWindow, found: &MergedPackage, installed: Option<&InstalledEntry>) -> Value {
    let package = &found.package;
    let owners: Vec<&str> = package.owners.iter().map(|owner| owner.name.as_str()).collect();
    json!({
        "kind": "package",
        "name": package.name,
        "version": package.version,
        "installedVersion": installed.and_then(|entry| entry.package.version.as_ref()),
        "description": package.description,
        "authors": package.authors,
        "owners": owners,
        "downloadCount": package.download_count,
        "isNameReserved": package.is_name_reserved,
        "source": found.source,
        "picture": window.pictures().get(&package.name, &package.version).map(picture_state),
    })
}

/// Returns an installed package, with what the sources know if `is_open`.
fn installed_entry_state(window: &PackagesWindow, entry: &InstalledEntry, is_open: bool) -> Value {
    let package = &entry.package;
    let version_range = match &package.level {
        InstalledPackageLevel::TopLevel { version_range, .. } => version_range.as_ref(),
        InstalledPackageLevel::Transitive => None,
    };
    let news = window.news().get(&entry.key).filter(|_| is_open);
    let update = InstalledPackages::update_of(entry, window.news(), window.includes_prerelease()).filter(|_| is_open);
    let picture = package.version.as_ref().and_then(|version| window.pictures().get(&package.name, version));
    json!({
        "kind": "package",
        "name": package.name,
        "version": package.version,
        "level": if entry.is_top_level() { "top-level" } else { "transitive" },
        "versionRange": version_range,
        "obstacle": entry.obstacle().map(obstacle_name),
        "frameworks": package.frameworks,
        "description": package.description,
        "authors": package.authors,
        "updateVersion": update,
        "isChecked": is_open.then(|| window.checked().contains(&entry.key)),
        "deprecation": news.and_then(|known| known.deprecation.as_ref()),
        "vulnerabilities": news.map(|known| &known.vulnerabilities),
        "picture": picture.map(picture_state),
    })
}

/// Returns all packages of the project, which every agent may read (NUGET-043).
fn installed_state(window: &PackagesWindow, part: StatePart, app: &App) -> Value {
    let withheld = withheld(app);
    let entries = window.installed().and_then(|known| known.as_ref().ok()).map_or_default(|known| known.entries());
    let outside = outside_projects(window, app);
    let shown = entries
        .iter()
        .skip(part.start())
        .take(part.count())
        .map(|entry| withheld_package(window, &entry.package.name, &outside).unwrap_or_else(|| installed_entry_state(window, entry, withheld.is_none())));
    json!({ "packages": part.read_items(shown), "firstPackage": part.start(), "packageCount": entries.len(), "withheld": withheld })
}

/// Returns the table of the projects. Of one outside its folders an agent gets the name alone (NUGET-100).
fn projects_state(window: &PackagesWindow, part: StatePart, app: &App) -> Value {
    let Some((packages, selection)) = window.solution_packages().zip(window.selection()) else { return Value::Null };
    let withheld = withheld(app);
    if withheld.is_some() && !selection.page.is_local() {
        return json!({ "withheld": withheld });
    }
    let (access, uses, reach) = (FileAccess::now(app), packages.uses_of(&selection.name), reach_of(window, &selection.name, &outside_projects(window, app)));
    let is_named = reach != PackageReach::Outside || selection.page == PackagePage::Browse;
    let row = |(place, project): (usize, &ProjectPackages)| {
        let is_checked = window.checked_projects().contains(&place);
        if let Err(reason) = access.check(&project.path, None) {
            return json!({ "name": project.name, "isChecked": is_checked, "withheld": reason });
        }
        let here = use_in(uses, place);
        json!({
            "name": project.name,
            "path": project.path.to_string_lossy(),
            "isChecked": is_checked,
            "version": here.and_then(|found| found.named_version.as_ref()),
            "installed": here.and_then(|found| found.installed_version.as_ref()),
            "level": here.map(|found| if found.is_top_level { "top-level" } else { "transitive" }),
        })
    };
    let shown = part.read_items(packages.projects().iter().enumerate().skip(part.start()).take(part.count()).map(row));
    json!({
        "package": is_named.then_some(&selection.name),
        "versionCount": (reach == PackageReach::Usable).then(|| version_count(uses)),
        "projects": shown,
        "firstProject": part.start(),
        "projectCount": packages.projects().len(),
    })
}

/// Returns the versions of the selected package.
fn versions_state(window: &PackagesWindow, part: StatePart, app: &App) -> Value {
    if let Some(withheld) = withheld(app) {
        return json!({ "withheld": withheld });
    }
    let Some(selection) = window.selection() else { return Value::Null };
    if let Some(withheld) = withheld_selection(window, selection, app) {
        return withheld;
    }
    let versions = selection.versions.iter().skip(part.start()).take(part.count());
    let shown = part.read_items(versions.map(|version| json!({ "version": version.version, "isPrerelease": version.is_prerelease })));
    json!({ "package": selection.name, "versions": shown, "firstVersion": part.start(), "versionCount": selection.versions.len() })
}

/// Returns the lines of the README or the license in view.
fn text_state(window: &PackagesWindow, part: StatePart, app: &App) -> Value {
    let Some(selection) = window.selection() else { return Value::Null };
    if let Some(withheld) = withheld(app)
        && (!selection.page.is_local() || selection.place.is_some() || selection.chosen_version != selection.installed_version)
    {
        return json!({ "withheld": withheld });
    }
    if let Some(withheld) = withheld_selection(window, selection, app) {
        return withheld;
    }
    let page = window.details_page();
    let Some(Some(words)) = selection.words(page).and_then(|words| words.known()) else { return Value::Null };
    let lines = words.text.lines().enumerate().skip(part.start()).take(part.count());
    let shown = part.read_items(lines.map(|(place, line)| json!({ "line": place.saturating_add(1), "text": line })));
    let line_count = words.text.lines().count();
    json!({ "package": selection.name, "page": page.name(), "lines": shown, "firstLine": part.start(), "lineCount": line_count, "isCut": words.is_cut })
}

/// Returns what the state calls `obstacle`.
const fn obstacle_name(obstacle: PackageObstacle) -> &'static str {
    match obstacle {
        PackageObstacle::FromSdk => "from-sdk",
        PackageObstacle::SomeFrameworks => "some-frameworks",
    }
}

/// Returns what the state says about `picture`.
fn picture_state(picture: &Picture) -> Value {
    let format = match picture.format {
        PackageIconFormat::Png => "png",
        PackageIconFormat::Jpeg => "jpeg",
    };
    json!({ "format": format, "size": picture.bytes.len() })
}
