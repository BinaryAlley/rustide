//! The commands that compare two commits or two branches and act on their tab (COMPARE-073 to COMPARE-077, COMPARE-100, GITLINK-016).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, MenuItem, ParameterKind};
use rustide_editor_view::AGENT_OPERATION_NOTE;
use rustide_user_interface::{CommandDispatcher, DocumentEntry, SettingsRegistry, active_document};

use crate::{
    ComparedNames, ComparedWay, GitService,
    agent_paths::path_argument,
    changes_commands::TOGGLE_CHANGES_LIST_VIEW,
    commit_details_files::active_files,
    compared_commits_read::SAME_BRANCH,
    compared_commits_tab::ComparedCommitsTab,
    files_section::filter_row_label,
    git_commands::COMPARE_WITH_CURRENT_BRANCH,
    git_settings::BRANCHES_FROM_MERGE_BASE,
    history_commands::{COMPARE_BRANCHES, COMPARE_COMMITS},
    history_details_tab::open_commit_details_tab,
    tab_repository::{TabRepository, tab_identifier},
};

/// Shows the comparison of one of the files that differ.
pub(crate) const CHOOSE_COMPARED_FILE: CommandId = CommandId::new("git.choose-compared-file");

/// Collapses or expands a folder of the files that differ.
pub(crate) const TOGGLE_COMPARED_FOLDER: CommandId = CommandId::new("git.toggle-compared-folder");

/// Shows or hides the filter box of the files that differ.
pub(crate) const TOGGLE_COMPARED_FILTER: CommandId = CommandId::new("git.toggle-compared-filter");

/// Replaces the text of the filter box.
pub(crate) const SET_COMPARED_FILTER: CommandId = CommandId::new("git.set-compared-filter");

/// Sorts the list of the files that differ.
pub(crate) const SORT_COMPARED_FILES: CommandId = CommandId::new("git.sort-compared-files");

/// Exchanges the two branches.
pub(crate) const SWITCH_COMPARED_BRANCHES: CommandId = CommandId::new("git.switch-compared-branches");

/// Chooses which text two branches are compared with.
pub(crate) const SET_COMPARED_WAY: CommandId = CommandId::new("git.set-compared-way");

/// Compares the newest commits of branches that have moved, or tries once more what could not be read.
pub(crate) const COMPARE_NEWEST_COMMITS: CommandId = CommandId::new("git.compare-newest-commits");

/// Shows the details of one of the two commits.
pub(crate) const SHOW_COMPARED_COMMIT: CommandId = CommandId::new("git.show-compared-commit");

/// What the `way` argument says.
const WAY_DESCRIPTION: &str =
    "What the branches are compared with: sinceParted for the commit that both have in common, or direct for the base branch itself. It changes no setting.";

/// The input of [`COMPARE_COMMITS`].
const COMMITS: &[CommandParameter] = &[
    CommandParameter { name: "commit", description: "The id of one commit, whole or at least four digits.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "other-commit",
        description: "The id of the other commit. The older one is always the base.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// What the base branch is for the commands that compare branches.
const BASE_BRANCH: CommandParameter = CommandParameter {
    name: "branch",
    description: "The base branch, at the left. One of the server that is called like one of this repository is named whole, such as refs/remotes/origin/main.",
    kind: ParameterKind::Text,
    is_required: true,
};

/// The input of [`COMPARE_BRANCHES`].
const BRANCHES: &[CommandParameter] = &[
    BASE_BRANCH,
    CommandParameter {
        name: "with",
        description: "The branch that is compared with it, at the right; the current branch when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "way", description: WAY_DESCRIPTION, kind: ParameterKind::Text, is_required: false },
];

/// The input of [`COMPARE_WITH_CURRENT_BRANCH`].
const BRANCH: &[CommandParameter] =
    &[BASE_BRANCH, CommandParameter { name: "way", description: WAY_DESCRIPTION, kind: ParameterKind::Text, is_required: false }];

/// The input of [`SET_COMPARED_WAY`].
const WAY: &[CommandParameter] = &[CommandParameter { name: "way", description: WAY_DESCRIPTION, kind: ParameterKind::Text, is_required: true }];

/// The input of [`CHOOSE_COMPARED_FILE`].
const PATH: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path below the repository's top folder, as comparison.files gives it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`TOGGLE_COMPARED_FOLDER`] and of the command that does the same in the details of a commit.
pub(crate) const FOLDER: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path of the folder below the repository's top folder, as the tree shows it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SET_COMPARED_FILTER`].
const FILTER_TEXT: &[CommandParameter] =
    &[CommandParameter { name: "text", description: "The whole text of the filter box; empty shows all files.", kind: ParameterKind::Text, is_required: true }];

/// The input of [`SORT_COMPARED_FILES`].
const COLUMN: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "name or path. When the list is sorted by it already, its order turns around.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SHOW_COMPARED_COMMIT`].
const SIDE: &[CommandParameter] = &[CommandParameter { name: "side", description: "base or compare.", kind: ParameterKind::Text, is_required: true }];

/// Registers the commands, which open their tabs with `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_compared_commits(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    register_opening(app, service)?;
    register_layout(app)?;
    register_looking_in_tab(app, (CHOOSE_COMPARED_FILE, "Compare File"), PATH, |tab, arguments, context| tab.choose(&path_argument(arguments)?, context))?;
    register_looking_in_tab(app, (TOGGLE_COMPARED_FOLDER, "Expand or Collapse Folder"), FOLDER, |tab, arguments, context| {
        tab.toggle_folder(needed(arguments, "path")?, context)
    })?;
    register_in_tab(app, (SWITCH_COMPARED_BRANCHES, "Switch Branches"), &[], |tab, _, context| tab.switch_branches(context))?;
    register_in_tab(app, (COMPARE_NEWEST_COMMITS, "Compare the Newest"), &[], |tab, _, context| tab.compare_newest(context))?;
    register_in_tab(app, (SET_COMPARED_WAY, "Choose What Branches Are Compared With"), WAY, |tab, arguments, context| {
        let way = way_argument(arguments)?.ok_or_else(|| "The argument way is missing.".to_owned())?;
        tab.set_way(way, context)?;
        // What an agent chooses is for what it reads now, and not for the person (COMPARE-074).
        if !matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
            SettingsRegistry::set(context, &BRANCHES_FROM_MERGE_BASE, way == ComparedWay::SinceParted);
        }
        Ok(())
    })?;
    let show = Command::new(SHOW_COMPARED_COMMIT, "Show Compared Commit").with_parameters(SIDE).with_agent_access(AgentAccess::Harmless);
    CommandDispatcher::register(app, show, Some(Rc::new(show_commit)))?;
    enable_for(app, CHOOSE_COMPARED_FILE, |tab| tab.compared.is_some());
    enable_for(app, TOGGLE_COMPARED_FOLDER, |tab| tab.compared.is_some());
    enable_for(app, SHOW_COMPARED_COMMIT, |tab| tab.compared.is_some());
    enable_for(app, SWITCH_COMPARED_BRANCHES, ComparedCommitsTab::is_of_branches);
    enable_for(app, SET_COMPARED_WAY, ComparedCommitsTab::can_choose_way);
    enable_for(app, COMPARE_NEWEST_COMMITS, ComparedCommitsTab::can_read_anew);
    Ok(())
}

/// Returns the rows of the "..." menu of the files (COMPARE-078).
pub(crate) fn compared_files_menu() -> Vec<MenuItem> {
    vec![MenuItem::Command(TOGGLE_CHANGES_LIST_VIEW), MenuItem::Separator, MenuItem::Command(TOGGLE_COMPARED_FILTER)]
}

/// Registers the commands that change how the files are shown (COMPARE-078). The one that switches between tree and list is that of the Git Changes window.
fn register_layout(app: &mut App) -> Result<(), CommandError> {
    register_in_tab(app, (TOGGLE_COMPARED_FILTER, "Show Filter"), &[], |tab, _, context| {
        tab.toggle_filter(context);
        Ok(())
    })?;
    CommandDispatcher::set_label(app, TOGGLE_COMPARED_FILTER, Rc::new(filter_row_label));
    register_in_tab(app, (SET_COMPARED_FILTER, "Filter Compared Files"), FILTER_TEXT, |tab, arguments, context| {
        tab.set_filter(arguments.get("text").ok_or_else(|| "The argument text is missing.".to_owned())?, context);
        Ok(())
    })?;
    register_sorting(app)?;
    enable_for(app, TOGGLE_COMPARED_FILTER, |tab| tab.compared.is_some());
    enable_for(app, SET_COMPARED_FILTER, |tab| tab.compared.is_some());
    Ok(())
}

/// Registers the command that sorts the list of the files of two commits, or of the commit whose details the active tab shows (GITCHANGES-081).
fn register_sorting(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(SORT_COMPARED_FILES, "Sort Compared Files").with_parameters(COLUMN).with_agent_access(AgentAccess::Harmless);
    let run = Rc::new(|arguments: &CommandArguments, run_app: &mut App| {
        let column = needed(arguments, "column")?;
        if let Some(files) = active_files(run_app) {
            return files.update(run_app, |shown, context| shown.sort_by(column, context));
        }
        let tab = active_tab(run_app).ok_or_else(|| "The active tab shows no files of commits.".to_owned())?;
        tab.update(run_app, |shown, context| shown.sort_by(column, context))
    });
    CommandDispatcher::register(app, command, Some(run))?;
    let can_sort = |enabled_app: &App| {
        let is_list_compared = active_tab(enabled_app).is_some_and(|tab| tab.read(enabled_app).compared.is_some() && tab.read(enabled_app).layout.is_list);
        is_list_compared || active_files(enabled_app).is_some_and(|files| files.read(enabled_app).is_list())
    };
    CommandDispatcher::set_enablement(app, SORT_COMPARED_FILES, Rc::new(can_sort));
    Ok(())
}

/// Returns the tab that compares two commits or branches, when it is the active one.
pub(crate) fn active_tab(app: &App) -> Option<Entity<ComparedCommitsTab>> {
    active_document(app)?.view().clone().downcast().ok()
}

/// Registers the commands that open a tab with `service`.
fn register_opening(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let harmless = |id: CommandId, label: &'static str, parameters: &'static [CommandParameter]| {
        Command::new(id, label).with_icon("compare").with_parameters(parameters).with_agent_access(AgentAccess::Harmless)
    };
    let known = service.downgrade();
    let compare_commits = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let git = known.upgrade().ok_or_else(ended)?;
        let ids = [commit_argument(arguments, "commit")?, commit_argument(arguments, "other-commit")?];
        open_compared_commits(&git, ComparedNames::Commits(ids), run_app)
    });
    CommandDispatcher::register(app, harmless(COMPARE_COMMITS, "Compare Commits...", COMMITS), Some(compare_commits))?;
    for (id, label, parameters) in
        [(COMPARE_BRANCHES, "Compare Branches...", BRANCHES), (COMPARE_WITH_CURRENT_BRANCH, "Compare with Current Branch...", BRANCH)]
    {
        let compared = service.downgrade();
        let compare_branches = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
            let git = compared.upgrade().ok_or_else(ended)?;
            let names = branch_names(arguments, &git, run_app)?;
            open_compared_commits(&git, names, run_app)
        });
        CommandDispatcher::register(app, harmless(id, label, parameters), Some(compare_branches))?;
    }
    Ok(())
}

/// Registers the command `id` with `label` and `parameters`, which runs `run` with the active tab.
fn register_in_tab(
    app: &mut App,
    (id, label): (CommandId, &'static str),
    parameters: &'static [CommandParameter],
    run: impl Fn(&mut ComparedCommitsTab, &CommandArguments, &mut Context<'_, ComparedCommitsTab>) -> Result<(), String> + 'static,
) -> Result<(), CommandError> {
    let command = Command::new(id, label).with_parameters(parameters).with_agent_access(AgentAccess::Harmless);
    let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let tab = active_tab(run_app).ok_or_else(|| "The active tab compares no commits.".to_owned())?;
        tab.update(run_app, |shown, context| run(shown, arguments, context))
    });
    CommandDispatcher::register(app, command, Some(handler))
}

/// Registers the command `id` with `label` and `parameters`, which runs `run` with the active tab. For an agent it first looks where the path leads that it
/// names, and answers with the operation that `run` returns then (COMPARE-105).
fn register_looking_in_tab(
    app: &mut App,
    (id, label): (CommandId, &'static str),
    parameters: &'static [CommandParameter],
    run: impl Fn(&mut ComparedCommitsTab, &CommandArguments, &mut Context<'_, ComparedCommitsTab>) -> Result<Option<u64>, String> + 'static,
) -> Result<(), CommandError> {
    let command = Command::new(id, label).with_parameters(parameters).with_agent_access(AgentAccess::Harmless).with_result_note(AGENT_OPERATION_NOTE);
    let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let tab = active_tab(run_app).ok_or_else(|| "The active tab compares no commits.".to_owned())?;
        tab.update(run_app, |shown, context| run(shown, arguments, context))
    });
    CommandDispatcher::register_maybe_starting(app, command, handler)
}

/// Lets the command `id` run while `can_run` says so of the active tab.
fn enable_for(app: &mut App, id: CommandId, can_run: impl Fn(&ComparedCommitsTab) -> bool + 'static) {
    CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| active_tab(enabled_app).is_some_and(|tab| can_run(tab.read(enabled_app)))));
}

/// Shows what `names` names in its tab: a new one, or the one that compares the same two already, which reads them anew (COMPARE-073).
///
/// # Errors
///
/// Returns that there is no repository that can be used.
pub(crate) fn open_compared_commits(service: &Entity<GitService>, names: ComparedNames, app: &mut App) -> Result<(), String> {
    let git = service.read(app);
    let (top_folder, documents) = (git.state().usable_snapshot()?.top_folder.clone(), git.documents_well());
    let same = documents.read(app).documents().into_iter().find_map(|entry| {
        let tab = entry.view().clone().downcast::<ComparedCommitsTab>().ok()?;
        tab.read(app).is_of(&top_folder, &names).then(|| (entry.path().to_path_buf(), tab))
    });
    if let Some((path, tab)) = same {
        tab.update(app, |shown, context| shown.compare(names, context));
        return documents.update(app, |well, context| well.activate(&path, context)).map_err(|error| error.to_string());
    }
    let path = compared_commits_identifier(&top_folder, &names, app);
    let view = app.new(|context| ComparedCommitsTab::new(service, top_folder, names, path, context));
    let entry = DocumentEntry::new(&view, app);
    documents.update(app, |well, context| well.open(entry, context));
    Ok(())
}

/// Returns what a new tab that compares `names` in the repository at `top_folder` is kept as.
pub(crate) fn compared_commits_identifier(top_folder: &Path, names: &ComparedNames, app: &mut App) -> PathBuf {
    let (ComparedNames::Branches { base: first, compare: second, .. } | ComparedNames::Commits([first, second])) = names;
    tab_identifier("compared-commits", top_folder, &format!("{first}...{second}"), app)
}

/// Opens the details of the commit at the side that `arguments` name (COMPARE-073).
fn show_commit(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let tab = active_tab(app).ok_or_else(|| "The active tab compares no commits.".to_owned())?;
    let shown = tab.read(app);
    let (git, compared) = shown.git().zip(shown.compared.clone()).ok_or_else(|| "Nothing is compared yet.".to_owned())?;
    let end = match needed(arguments, "side")? {
        "base" => &compared.base,
        "compare" => &compared.compare,
        other => return Err(format!("The side is base or compare, not \"{other}\".")),
    };
    let documents = git.read(app).documents_well();
    // The commit is one of the repository of the tab, whichever is shown by now (GITBASE-104).
    let repository = TabRepository::at(shown.top_folder(), git.read(app));
    open_commit_details_tab(&git, &documents, repository, end.commit.clone(), None, app)
}

/// Returns the branches that `arguments` name, the current one of `service` when only one is named, and the way that they or else the setting say.
///
/// # Errors
///
/// Returns what is missing, or that both are the same.
fn branch_names(arguments: &CommandArguments, service: &Entity<GitService>, app: &App) -> Result<ComparedNames, String> {
    let base = checked_name(needed(arguments, "branch")?)?;
    let compare = if let Some(named) = arguments.get("with") {
        checked_name(named)?
    } else {
        let current = service.read(app).state().usable_snapshot()?.branch.clone();
        current.ok_or_else(|| "No branch is checked out that could be compared.".to_owned())?
    };
    if base == compare {
        return Err(SAME_BRANCH.to_owned());
    }
    let remembered = if SettingsRegistry::get(app, &BRANCHES_FROM_MERGE_BASE) { ComparedWay::SinceParted } else { ComparedWay::Direct };
    Ok(ComparedNames::Branches { base, compare, way: way_argument(arguments)?.unwrap_or(remembered) })
}

/// Returns the way that `arguments` name, if they do.
///
/// # Errors
///
/// Returns that there is no such way.
fn way_argument(arguments: &CommandArguments) -> Result<Option<ComparedWay>, String> {
    let Some(name) = arguments.get("way") else { return Ok(None) };
    ComparedWay::from_name(name).map(Some).ok_or_else(|| format!("The way is sinceParted or direct, not \"{name}\"."))
}

/// Returns the commit that `arguments` have under `name`.
///
/// # Errors
///
/// Returns that there is none, or that Git could take it for an option.
fn commit_argument(arguments: &CommandArguments, name: &str) -> Result<String, String> {
    checked_name(needed(arguments, name)?)
}

/// Returns the name `name` of a branch or a commit without the white space around it. Whether there is one is looked up in the background.
///
/// # Errors
///
/// Returns that Git could take it for an option, or that it has characters that no name has, so that it is the name of nothing (COMPARE-106).
pub(crate) fn checked_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.contains(char::is_control) {
        // It is not repeated: a line break cannot be shown in a message.
        return Err("A name of a branch or a commit has no line breaks or other control characters.".to_owned());
    }
    if trimmed.starts_with('-') { Err(format!("\"{trimmed}\" is no branch or commit.")) } else { Ok(trimmed.to_owned()) }
}

/// Returns what `arguments` have under `name`.
///
/// # Errors
///
/// Returns that there is nothing.
fn needed<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).filter(|text| !text.trim().is_empty()).ok_or_else(|| format!("The argument {name} is missing."))
}

/// Returns why a command of a feature that is gone does nothing.
pub(crate) fn ended() -> String {
    "The Git feature has ended.".to_owned()
}
